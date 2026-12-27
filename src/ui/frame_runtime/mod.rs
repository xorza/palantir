//! Retained clock and scheduling state for the `Ui` frame lifecycle, and the plan the frame's
//! entry decision produces. A frame's output lives in [`frame_report`](crate::ui::frame_report).

pub(crate) mod frame_cause;
mod wakes;

use crate::animation::pass_stamp::PassStamp;
use crate::damage::DamageBase;
use crate::display::Display;
use crate::display::frame_pacing;
use crate::display::frame_stamp::FrameStamp;
use crate::primitives::input::input_policy::{InputPolicy, InputSignal};
use crate::primitives::math::domain::EPS;
use crate::primitives::reduction::Reductions;
use crate::text::shaper::TextShaper;
use crate::ui::app::RecordPass;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::frame_runtime::frame_cause::FrameCause;
use crate::ui::frame_runtime::wakes::Wakes;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::resources::app_settings::ResolvedPreferences;
use std::cmp::Ordering;
use std::mem;
use std::panic::Location;
use std::time::Duration;

/// Per-frame animation delta clamp: stalled frames freeze motion instead of teleporting.
pub(crate) const MAX_ANIMATION_DT: f32 = 0.1;

/// The frames in a row that may each ask for the next, with nothing else driving them, before that
/// counts as a loop. A real ask settles in one; the room past it is for a few such edits on
/// consecutive frames.
pub(crate) const MAX_CARRIED_FRAMES: u8 = 8;

/// What `WindowFrames::frame` does this frame, decided at entry from the wakes that fired, input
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
    },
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

#[derive(Clone, Copy, Debug)]
pub(super) struct FrameClassifyInput {
    pub(super) display: Display,
    pub(super) record_baseline: RecordBaseline,
    pub(super) damage_base: DamageBase,
    pub(super) input_policy: InputPolicy,
    pub(super) input_signal: InputSignal,
    pub(super) close_requested: bool,
}

/// Frames in a row that asked for the next with nothing else driving them.
#[derive(Debug, Default)]
struct CarriedRun {
    frames: u8,
}

/// Whether a frame's ask brings the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carry {
    No,
    Yes,
    /// The run just passed [`MAX_CARRIED_FRAMES`]: a loop, which carries no more frames.
    LoopFound,
}

impl CarriedRun {
    /// Count a frame that `asked` for the next or not. One whose next frame `comes_anyway` starts
    /// the count again, as frames do not come of the ask then.
    fn step(&mut self, asked: bool, comes_anyway: bool) -> Carry {
        if !asked || comes_anyway {
            self.frames = 0;
            return if asked { Carry::Yes } else { Carry::No };
        }
        self.frames = self.frames.saturating_add(1);
        match self.frames.cmp(&(MAX_CARRIED_FRAMES + 1)) {
            Ordering::Less => Carry::Yes,
            Ordering::Equal => Carry::LoopFound,
            Ordering::Greater => Carry::No,
        }
    }
}

/// Retained clock and scheduling state owned by [`Ui`](crate::Ui).
#[derive(Debug, Default)]
pub(crate) struct FrameRuntime {
    /// The record pass that runs, or that ran last.
    pub(super) record_pass: RecordPass,
    /// The per-frame dt fed to the animation integrators: the wall delta since the last frame,
    /// clamped at [`MAX_ANIMATION_DT`] so a stall freezes motion instead of jumping it. Not
    /// gathered into steps: rows step in offset space, where a small delta keeps its precision.
    pub(super) dt: f32,
    /// Bumped once per [`WindowFrames::frame`](crate::ui::window_frames::WindowFrames::frame),
    /// before either record pass, so a settling pass cannot double-advance animation. Counts
    /// `PaintOnly` frames too, unlike [`Self::record_frame_idx`].
    pub(super) render_frame_idx: u64,
    /// This frame's display and host-supplied monotonic time, set by [`Self::begin_frame`].
    pub(super) stamp: FrameStamp,
    /// Time and display from the previous frame, `None` before the first; drives surface-change
    /// classification and the paint-animation damage gate.
    pub(super) prev_stamp: Option<FrameStamp>,
    /// EMA of `1/raw_dt`; zero before a second timestamp. Uses unclamped wall time.
    pub(super) fps_ema: f32,
    /// Full-record frames so far, published as [`crate::Ui::record_frame_idx`]. Bumped in
    /// [`Self::note_processing`], so both passes of one frame see the same value.
    pub(super) record_frame_idx: u64,
    /// How many of [`Self::record_frame_idx`]'s frames needed a settling second pass; cumulative,
    /// so a caller reads the delta across a gesture. `PaintOnly` frames count in neither.
    settle_frames: u32,
    /// What asked for the next frame, the strongest of it.
    asked: Option<FrameCause>,
    /// Another window's frame, by its cause, or a change made outside every frame, that may have
    /// changed the app since this window last recorded. Not part of what a frame reports as owed.
    followed: Option<FrameCause>,
    /// The shared text clock's reading when this window last framed; see
    /// [`Self::tick_text_clock`].
    text_frame: Option<u64>,
    wakes: Wakes,
    /// Whether the current frame needs one settling record pass; at most one per frame.
    relayout_requested: bool,
    /// The frames a last pass's relayout asked for; see [`Self::carry_relayout`].
    relayouts: CarriedRun,
    /// The frames a moved hover asked for; see [`Self::carry_hover`].
    hovers: CarriedRun,
    /// Whether this frame's cause [drives](FrameCause::drives) it: what such a frame carries is no
    /// loop.
    driven: bool,
    /// Whether the last record's ask alone brought this frame to the window; a follow beside it
    /// changes nothing, as the window would have run without it.
    asked_alone: bool,
    /// Whether a step of a paint animation was due by this frame.
    stepped: bool,
    /// The baseline the retained tree was last recorded under, `None` before the first record.
    recorded: Option<RecordBaseline>,
    /// The preferences this frame runs under, resolved once at its start
    /// ([`AppSettings::resolve`](crate::ui::resources::app_settings::AppSettings::resolve)): a
    /// preference written during a frame holds from the next.
    pub(super) preferences: ResolvedPreferences,
    /// The Ui time of the next frame's slot on the reduced frame-rate grid, handed to the host;
    /// `None` while the frame rate is full.
    pub(super) earliest_repaint_at: Option<Duration>,
}

impl FrameRuntime {
    /// The runtime of a window no frame ran in, under `preferences`, so what the `Ui` answers
    /// before its first frame holds in it.
    pub(super) fn new(preferences: ResolvedPreferences) -> Self {
        Self {
            preferences,
            ..Self::default()
        }
    }

    /// Advance the shared text clock when this window frames again on the reading it last framed
    /// at. A window frames at most once per host frame, so framing again on the same reading
    /// proves a host frame passed; no host can forget the tick (see [`TextShaper::tick_frame`]).
    /// Every frame reaches here, `PaintOnly` included.
    pub(super) fn tick_text_clock(&mut self, text: &TextShaper) {
        if self.text_frame == Some(text.frame()) {
            text.tick_frame();
        }
        self.text_frame = Some(text.frame());
    }

    /// Fold this frame's outcome into [`Self::record_frame_idx`] and the settle tally. Called once
    /// per [`WindowFrames::frame`](crate::ui::window_frames::WindowFrames::frame) after the pass
    /// count is known, so the overlay reads both through the previous frame.
    pub(super) const fn note_processing(&mut self, processing: FrameProcessing) {
        match processing {
            FrameProcessing::PaintOnly => {}
            FrameProcessing::SingleLayout => self.record_frame_idx += 1,
            FrameProcessing::DoubleLayout => {
                self.record_frame_idx += 1;
                self.settle_frames += 1;
            }
        }
    }

    /// Open the frame `stamp` describes: the clock advances to its time.
    pub(super) fn begin_frame(&mut self, stamp: FrameStamp) {
        self.advance_clock(stamp.time);
        self.stamp.display = stamp.display;
    }

    /// Close the frame: its stamp becomes the previous one.
    pub(super) const fn end_frame(&mut self) {
        self.prev_stamp = Some(self.stamp);
    }

    pub(crate) const fn stamp(&self) -> FrameStamp {
        self.stamp
    }

    pub(crate) const fn settle_frames(&self) -> u32 {
        self.settle_frames
    }

    /// Ask for a record `after` this frame's time, unless this record asked for one sooner. One
    /// less than a refresh away is the next frame's, as [`Self::ask_next`]'s.
    pub(super) fn ask_record_after(&mut self, after: Duration, from: &'static Location<'static>) {
        let refresh = frame_pacing::refresh_interval(self.stamp.display.refresh_millihertz);
        let cause = if after < refresh {
            FrameCause::Asked(from)
        } else {
            FrameCause::Driven
        };
        self.wakes
            .ask_record(self.stamp.time.saturating_add(after), cause);
    }

    /// Hold the next step of a paint animation, `None` where nothing animates.
    pub(super) const fn set_animation_step(&mut self, at: Option<Duration>) {
        self.wakes.set_step(at);
    }

    pub(super) fn next_wake(&self) -> Option<Duration> {
        self.wakes.next(frame_pacing::refresh_interval(
            self.stamp.display.refresh_millihertz,
        ))
    }

    pub(super) const fn request_repaint(&mut self) {
        self.asked = Some(FrameCause::Driven);
    }

    /// Have the next frame run, as a record asks through
    /// [`Ui::request_repaint`](crate::Ui::request_repaint) `from` there.
    pub(super) const fn ask_next(&mut self, from: &'static Location<'static>) {
        if !matches!(self.asked, Some(FrameCause::Driven)) {
            self.asked = Some(FrameCause::Asked(from));
        }
    }

    /// Where this frame's record asked for the next one, in a frame that came of such an ask itself
    /// and where nothing else brings the next.
    pub(super) fn asks_itself(&self) -> Option<&'static Location<'static>> {
        let next = match self.asked {
            None | Some(FrameCause::Carried) => self.wakes.record_cause(),
            asked => asked,
        };
        match next {
            Some(FrameCause::Asked(from)) if self.asked_alone => Some(from),
            _ => None,
        }
    }

    pub(super) const fn stepped(&self) -> bool {
        self.stepped
    }

    /// Have the next frame settle what this one could not.
    fn carry(&mut self) {
        self.asked = self.asked.max(Some(FrameCause::Carried));
    }

    #[cfg(any(test, feature = "winit"))]
    pub(super) fn request_follow(&mut self, cause: FrameCause) {
        self.followed = self.followed.max(Some(cause));
    }

    pub(super) const fn asked(&self) -> Option<FrameCause> {
        self.asked
    }

    pub(super) const fn request_relayout(&mut self) {
        self.relayout_requested = true;
    }

    pub(super) const fn relayout_requested(&self) -> bool {
        self.relayout_requested
    }

    /// Have the next frame run the relayout this frame's last pass asked for. Past
    /// [`MAX_CARRIED_FRAMES`] in a row it is a loop, the app's own logic error, which goes to
    /// `policy` once and asks no more frames, so the window keeps what its last pass recorded.
    pub(super) fn carry_relayout(&mut self, policy: LoopPolicy) {
        let comes_anyway = self.comes_anyway();
        match self.relayouts.step(self.relayout_requested, comes_anyway) {
            Carry::Yes => self.carry(),
            Carry::No => {}
            Carry::LoopFound => policy.found(format_args!(
                "a relayout loop: the last pass of each of {} frames asked for another, by \
                 Ui::request_relayout or by a layout that moved what the pass read",
                MAX_CARRIED_FRAMES + 1,
            )),
        }
    }

    /// Have the next frame show a hover, or a pointer's place, this frame's own layout moved, where
    /// it `moved`. Bounded as [`Self::carry_relayout`] is, since a widget that hides while hovered
    /// moves it in each frame. Refused: a second pass, inside which such a widget would swing.
    pub(super) fn carry_hover(&mut self, moved: bool, policy: LoopPolicy) {
        let comes_anyway = self.comes_anyway();
        match self.hovers.step(moved, comes_anyway) {
            Carry::Yes => self.carry(),
            Carry::No => {}
            Carry::LoopFound => policy.found(format_args!(
                "a hover loop: what each of {} frames recorded moved another widget under the \
                 pointer",
                MAX_CARRIED_FRAMES + 1,
            )),
        }
    }

    /// Whether frames come one after another without what this one carries: something drove it, or
    /// drives the next. A carried ask is not one, so two loops do not excuse each other.
    fn comes_anyway(&self) -> bool {
        self.driven || self.asked.is_some_and(FrameCause::drives)
    }

    pub(super) const fn pass_stamp(&self) -> PassStamp {
        PassStamp::new(self.render_frame_idx, self.record_pass as u8)
    }

    pub(super) const fn begin_pass(&mut self, pass: RecordPass) {
        self.record_pass = pass;
        self.relayout_requested = false;
    }

    /// Drop what a discarded pass asked for: a settling pass and another frame, now or later.
    pub(super) const fn withdraw_requests(&mut self) {
        self.relayout_requested = false;
        self.asked = None;
        self.wakes.clear_record();
    }

    fn advance_clock(&mut self, now: Duration) {
        let true_dt = now.saturating_sub(self.stamp.time).as_secs_f32();
        let raw_dt = true_dt.min(MAX_ANIMATION_DT);
        if self.render_frame_idx > 0 && true_dt > EPS {
            let instant_fps = 1.0 / true_dt;
            self.fps_ema = if self.fps_ema == 0.0 {
                instant_fps
            } else {
                self.fps_ema * 0.9 + instant_fps * 0.1
            };
        }
        self.dt = raw_dt;
        self.stamp.time = now;
        self.render_frame_idx += 1;
    }

    /// Take this frame's slot on the reduced frame-rate grid, and hold the next a
    /// [`frame_pacing::reduced_frame_interval`] after it, as a game loop's frame limiter schedules each
    /// frame from the last one's target. A frame at most a [`frame_pacing::reduced_frame_slack`] before
    /// the held slot takes it, so the grid keeps whole refresh periods through a timer's jitter.
    /// A later or sooner frame starts the grid again at its own time, so it never runs ahead of the
    /// clock. Refused: spacing each frame from the last one's start, which a frame woken a slack
    /// early shortens: 1.5 periods at 60 Hz, 40 Hz where the swapchain does not block.
    pub(super) fn take_frame_slot(&mut self) {
        let now = self.stamp.time;
        let refresh = self.stamp.display.refresh_millihertz;
        let slack = frame_pacing::reduced_frame_slack(refresh);
        self.earliest_repaint_at = self.preferences.frame_rate.is_reduced().then(|| {
            let slot = self
                .earliest_repaint_at
                .filter(|&held| (held.saturating_sub(slack)..=held).contains(&now))
                .unwrap_or(now);
            slot + frame_pacing::reduced_frame_interval(refresh)
        });
    }

    /// No frame has been stamped yet: no previous display and no retained pixels.
    pub(crate) const fn is_first_frame(&self) -> bool {
        self.prev_stamp.is_none()
    }

    /// Decide what this frame does, consuming the wakes that fired by now; one that runs the app
    /// drops the rest, as the app asks again. Named `take_` because a reader may assume
    /// `classify_*` is pure.
    pub(super) fn take_frame_plan(&mut self, input: FrameClassifyInput) -> FramePlan {
        let fired = self.wakes.take(self.stamp.time);
        let first_frame = self.is_first_frame();
        let display_changed = self
            .prev_stamp
            .is_some_and(|prev| !prev.display.raster_eq(&input.display));
        let force_full =
            first_frame || display_changed || input.damage_base == DamageBase::Discarded;
        // The policy names a cut on `InputSignal`'s ordered scale; the gate is the comparison.
        let input_forces_record = input.input_signal >= input.input_policy.record_threshold();
        // Consumed like the wakes: an ask brings exactly one frame.
        let asked = mem::take(&mut self.asked);
        let followed = mem::take(&mut self.followed);
        // A moved baseline is no cause of its own: a settings write or a load moves every
        // window's, and the host has each follow it.
        let own = if input_forces_record || input.close_requested || display_changed {
            Some(FrameCause::Driven)
        } else {
            asked.max(fired.record)
        };
        self.driven = own.max(followed).is_some_and(FrameCause::drives);
        self.asked_alone = matches!(own, Some(FrameCause::Asked(_)));
        self.stepped = fired.step;
        let baseline_moved = self.recorded != Some(input.record_baseline);
        let paint_only =
            !force_full && !baseline_moved && own.is_none() && followed.is_none() && fired.step;
        if paint_only {
            FramePlan::PaintOnly
        } else {
            self.recorded = Some(input.record_baseline);
            self.wakes.clear();
            FramePlan::FullRecord {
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
    }

    /// Whether the images left the state the last record was planned under, as the app updated or
    /// freed one in it.
    pub(super) fn images_moved(&self, image_epoch: u32) -> bool {
        self.recorded
            .is_some_and(|recorded| recorded.image_epoch != image_epoch)
    }
}

impl FrameRuntime {
    /// Set the last frame's stamp, so the next frame starts warm, with no warmup pass.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: FrameStamp) {
        self.prev_stamp = Some(stamp);
    }

    /// Replace the display the next frame lays out at, as the window driver does.
    pub(crate) const fn set_display(&mut self, display: Display) {
        self.stamp.display = display;
    }
}

#[cfg(test)]
mod tests;
