//! [`FrameSchedule`]: why a window's next frame runs, and when, with the plan a frame's entry
//! decides. A frame's output lives in [`frame_report`](crate::ui::frame_report).

pub(crate) mod carried_run;
mod wakes;

use std::fmt;
use std::mem;
use std::panic::Location;
use std::time::Duration;

use crate::damage::DamageBase;
use crate::display::frame_pacing;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::ui::frame_asks::FrameAsks;
use crate::ui::frame_cause::FrameCause;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window_frames::schedule::carried_run::{CarriedRun, Carry, MAX_CARRIED_FRAMES};
use crate::ui::window_frames::schedule::wakes::Wakes;

/// What `WindowFrames::record` does this frame, decided at entry from the wakes that fired, input
/// state and prior-frame validity. A paint-only frame with a discarded damage base is
/// unrepresentable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FramePlan {
    /// Skip pre_record, record, finalize, layout and cascade; reuse the prior frame's tree and
    /// cascade. Fired only by the anim-only fast path.
    PaintOnly,
    /// Run record, optional double-layout and finalize, diffing damage against `base`. The other
    /// windows follow the frame for the cause it `leads` with; `None` where a follow of another
    /// window's frame is its one cause.
    FullRecord {
        base: DamageBase,
        leads: Option<FrameCause>,
        /// Input alone brought it, which may meet no more than rows whose actions change nothing the
        /// window shows.
        may_skip: bool,
    },
}

impl FramePlan {
    /// The plan of a frame whose own record moved what its retained pixels were painted under, so it
    /// paints whole.
    pub(super) fn restarted(self) -> Self {
        match self {
            Self::PaintOnly => unreachable!("a frame that records nothing moves neither"),
            Self::FullRecord {
                leads, may_skip, ..
            } => Self::FullRecord {
                base: DamageBase::Discarded,
                leads,
                may_skip,
            },
        }
    }
}

/// What a recorded tree was built under besides its authoring: the theme, fonts, effects, icon
/// sets, images and device. None moves a key a paint-only frame checks, so a move forces a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecordBaseline {
    /// Bumped by every write to the shown theme and every change of the shown scheme.
    pub(super) theme_epoch: u32,
    /// `TextShaper::font_epoch`, moved by a font load in any window sharing the shaper.
    pub(super) font_epoch: u32,
    /// `EffectRegistry::epoch`: retained records name effects by id, and a paint-only frame
    /// repaints only what animates.
    pub(super) effect_epoch: u32,
    /// `IconRegistry::epoch`, moved by a set freed. Not in the damage baseline, as the pixels on
    /// screen stay right.
    pub(super) icon_epoch: u32,
    /// `ImageRegistry::epoch`, moved by an image rewritten or freed.
    pub(super) image_epoch: u32,
    /// `SharedDevice::epoch`: a new device makes the app upload its images again in the record,
    /// as `ImageHandle::is_resident` reads false.
    pub(super) device_epoch: u32,
    /// What the system asks to reduce: materials paint their fallback, animations snap, and the
    /// app and effects pick their paint by motion and power.
    pub(super) reductions: Reductions,
}

/// What a frame's plan is decided from, past what the schedule holds.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlanInput<'a> {
    /// Opened for the frame.
    pub(super) clock: &'a WindowClock,
    pub(super) baseline: RecordBaseline,
    pub(super) base: DamageBase,
    /// Input came that a frame has to take.
    pub(super) input_asks: bool,
    pub(super) close_asked: bool,
    /// A screenshot came back, which this frame hands the app.
    pub(super) image_landed: bool,
}

/// What a frame's record left behind.
#[derive(Clone, Copy, Debug)]
pub(super) struct RecordEnd {
    pub(super) asks: FrameAsks,
    /// The record's own layout moved the hover, or a pointer's place.
    pub(super) hover_moved: bool,
    /// What the record's own settings may have moved past the plan's.
    pub(super) theme_epoch: u32,
    pub(super) reductions: Reductions,
}

/// What a frame ends with, which the next one comes of.
#[derive(Clone, Copy, Debug)]
pub(super) struct FrameEnd<'a> {
    pub(super) clock: &'a WindowClock,
    /// `None` for a frame that recorded nothing.
    pub(super) record: Option<RecordEnd>,
    /// `update` left actions past its rounds.
    pub(super) actions_left: bool,
    /// Something brings the next frame past what this one settles: held input, an image that
    /// streams, a theme on its way, an overlay cancelled in the last pass, or what the widgets the
    /// record ended gave.
    pub(super) drives: bool,
    /// The next step of a paint animation, `None` where nothing animates.
    pub(super) step: Option<Duration>,
    pub(super) image_epoch: u32,
    pub(super) frame_rate: Reduction,
    pub(super) policy: LoopPolicy,
}

/// What a closed frame owes its host.
#[derive(Clone, Copy, Debug)]
pub(super) struct FrameOwed {
    /// What asked for the next frame, the strongest of it.
    pub(super) asked: Option<FrameCause>,
    pub(super) repaint_at: Option<Duration>,
    /// The Ui time of the next frame's slot on the reduced frame-rate grid; `None` while the frame
    /// rate is full.
    pub(super) earliest_repaint_at: Option<Duration>,
    /// The images left the state the last record was planned under, as the app updated or freed one
    /// in it.
    pub(super) images_moved: bool,
    /// A step of a paint animation was due by this frame.
    pub(super) stepped: bool,
    /// Where this frame's record asked for the next one, in a frame that came of such an ask itself
    /// and where nothing else brings the next.
    pub(super) asks_itself: Option<&'static Location<'static>>,
}

/// What the running frame came of, set whole by [`FrameSchedule::plan`] and read by
/// [`FrameSchedule::close`].
#[derive(Clone, Copy, Debug, Default)]
struct FrameOrigin {
    /// Its cause [drives](FrameCause::drives) it: what such a frame carries is no loop.
    driven: bool,
    /// The last record's ask alone brought it to the window; a follow beside it changes nothing, as
    /// the window would have run without it.
    asked_alone: bool,
    /// A step of a paint animation was due by it.
    stepped: bool,
}

/// Why the window's next frame runs, and when. The host decides only when it can.
#[derive(Debug, Default)]
pub(super) struct FrameSchedule {
    /// What asked for the next frame, the strongest of it.
    asked: Option<FrameCause>,
    /// Another window's frame, by its cause, or a change made outside every frame, that may have
    /// changed the app since this window last recorded. Not part of what a frame reports as owed.
    followed: Option<FrameCause>,
    wakes: Wakes,
    /// The frames a last pass's relayout asked for.
    relayouts: CarriedRun,
    /// The frames a hover that a record's own layout moved asked for.
    hovers: CarriedRun,
    /// The frames actions left over asked for.
    rounds: CarriedRun,
    origin: FrameOrigin,
    /// The baseline the retained tree was last recorded under, `None` before the first record.
    recorded: Option<RecordBaseline>,
    /// The next frame's slot on the reduced frame-rate grid; see [`Self::take_slot`].
    slot: Option<Duration>,
}

impl FrameSchedule {
    /// Ask for a frame from outside one.
    pub(super) const fn ask(&mut self) {
        self.asked = Some(FrameCause::Driven);
    }

    /// Ask for a frame that shows what [`Self::followed`] says, which leads no other window.
    pub(super) fn follow(&mut self, cause: FrameCause) {
        self.followed = self.followed.max(Some(cause));
    }

    /// Take what was asked outside a record, as a host's caller may of its `Ui`.
    pub(super) fn adopt(&mut self, asks: FrameAsks) {
        self.asked = self.asked.max(asks.next);
        if let Some(wake) = asks.after {
            self.wakes.ask_record(wake);
        }
    }

    /// Decide what this frame does, spending on it what asked for a frame before it and the wakes
    /// due by now.
    pub(super) fn plan(&mut self, input: PlanInput<'_>) -> FramePlan {
        let PlanInput {
            clock,
            baseline,
            base,
            input_asks,
            close_asked,
            image_landed,
        } = input;
        let fired = self.wakes.take(clock.time());
        let raster_moved = clock.raster_moved();
        let force_full = clock.is_first_frame() || raster_moved || base == DamageBase::Discarded;
        let asked = mem::take(&mut self.asked);
        let followed = mem::take(&mut self.followed);
        // A moved baseline is no cause of its own: a settings write or a load moves every
        // window's, and the host has each follow it.
        let own = if input_asks || close_asked || image_landed || raster_moved {
            Some(FrameCause::Driven)
        } else {
            asked.max(fired.record)
        };
        self.origin = FrameOrigin {
            driven: own.max(followed).is_some_and(FrameCause::drives),
            asked_alone: matches!(own, Some(FrameCause::Asked(_))),
            stepped: fired.step,
        };
        let baseline_moved = self.recorded != Some(baseline);
        if !force_full && !baseline_moved && own.is_none() && followed.is_none() && fired.step {
            return FramePlan::PaintOnly;
        }
        self.recorded = Some(baseline);
        FramePlan::FullRecord {
            may_skip: input_asks
                && !force_full
                && !baseline_moved
                && !close_asked
                && !image_landed
                && asked.is_none()
                && fired.record.is_none()
                && followed.is_none(),
            base: if force_full {
                DamageBase::Discarded
            } else {
                DamageBase::Prev
            },
            leads: match (own, followed) {
                // Neither, as a redraw the platform asks for: the app runs all the same.
                (None, None) => Some(FrameCause::Driven),
                (own, _) => own.map(FrameCause::followed),
            },
        }
    }

    /// Settle what brings the next frame: the frame's asks, its three loop counts and its slot. The
    /// counts come last, as each starts again where something else brings that frame.
    ///
    /// Past [`MAX_CARRIED_FRAMES`] in a row a run is a loop, the app's own logic error, which goes
    /// to the policy once and asks no more frames, so the window keeps what its last pass recorded.
    pub(super) fn close(&mut self, end: FrameEnd<'_>) -> FrameOwed {
        let FrameEnd {
            clock,
            record,
            actions_left,
            drives,
            step,
            image_epoch,
            frame_rate,
            policy,
        } = end;
        if drives {
            self.ask();
        }
        // On every path, as a paint-only frame spent the step it came for.
        self.wakes.set_step(step);
        if let Some(record) = &record {
            self.asked = self.asked.max(record.asks.next);
            // The app asks again for the wake it still needs.
            self.wakes.set_record(record.asks.after);
            // The settings the record said are what it recorded under, not a change of the next frame.
            let recorded = self.recorded.as_mut().expect("a record was planned");
            recorded.theme_epoch = record.theme_epoch;
            recorded.reductions = record.reductions;
        }
        // Read ahead of what the runs carry, so two loops do not excuse each other.
        let comes_anyway = self.origin.driven || self.asked.is_some_and(FrameCause::drives);
        let mut carry = |run: &mut CarriedRun, asked: bool, looped: fmt::Arguments<'_>| match run
            .step(asked, comes_anyway)
        {
            Carry::Yes => self.asked = self.asked.max(Some(FrameCause::Carried)),
            Carry::No => {}
            Carry::LoopFound => policy.found(looped),
        };
        let frames = MAX_CARRIED_FRAMES + 1;
        carry(
            &mut self.rounds,
            actions_left,
            format_args!(
                "an action loop: `App::update` answered its own actions with others in each of \
                 {frames} frames",
            ),
        );
        if let Some(record) = &record {
            carry(
                &mut self.relayouts,
                record.asks.relayout,
                format_args!(
                    "a relayout loop: the last pass of each of {frames} frames asked for another, \
                     by Recorder::request_relayout or by a layout that moved what the pass read",
                ),
            );
            // Refused: a second pass, inside which a widget that hides while hovered would swing.
            carry(
                &mut self.hovers,
                record.hover_moved,
                format_args!(
                    "a hover loop: what each of {frames} frames recorded moved another widget \
                     under the pointer",
                ),
            );
        }
        self.take_slot(clock, frame_rate);
        let refresh = frame_pacing::refresh_interval(clock.display().refresh_millihertz);
        FrameOwed {
            asked: self.asked,
            repaint_at: self.wakes.next(refresh),
            earliest_repaint_at: self.slot,
            images_moved: self
                .recorded
                .is_some_and(|recorded| recorded.image_epoch != image_epoch),
            stepped: self.origin.stepped,
            asks_itself: self.asks_itself(),
        }
    }

    fn asks_itself(&self) -> Option<&'static Location<'static>> {
        let next = match self.asked {
            None | Some(FrameCause::Carried) => self.wakes.record_cause(),
            asked => asked,
        };
        match next {
            Some(FrameCause::Asked(from)) if self.origin.asked_alone => Some(from),
            _ => None,
        }
    }

    /// Take this frame's slot on the reduced frame-rate grid, and hold the next a
    /// [`frame_pacing::reduced_frame_interval`] after it, as a game loop's frame limiter schedules each
    /// frame from the last one's target. A frame at most a [`frame_pacing::reduced_frame_slack`] before
    /// the held slot takes it, so the grid keeps whole refresh periods through a timer's jitter.
    /// A later or sooner frame starts the grid again at its own time, so it never runs ahead of the
    /// clock. Refused: spacing each frame from the last one's start, which a frame woken a slack
    /// early shortens: 1.5 periods at 60 Hz, 40 Hz where the swapchain does not block.
    fn take_slot(&mut self, clock: &WindowClock, frame_rate: Reduction) {
        let now = clock.time();
        let refresh = clock.display().refresh_millihertz;
        let slack = frame_pacing::reduced_frame_slack(refresh);
        self.slot = frame_rate.is_reduced().then(|| {
            let slot = self
                .slot
                .filter(|&held| (held.saturating_sub(slack)..=held).contains(&now))
                .unwrap_or(now);
            slot + frame_pacing::reduced_frame_interval(refresh)
        });
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::ui::window_frames::schedule::FrameSchedule;
    use std::time::Duration;

    impl FrameSchedule {
        pub(crate) const fn set_step(&mut self, at: Option<Duration>) {
            self.wakes.set_step(at);
        }
    }
}

#[cfg(test)]
mod tests;
