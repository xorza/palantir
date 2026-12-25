//! Retained clock and scheduling state for the `Ui` frame lifecycle, and the plan the frame's
//! entry decision produces. A frame's output lives in [`frame_report`](crate::ui::frame_report).

pub(crate) mod wake;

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
use crate::ui::frame_runtime::wake::{Wake, WakeReasons};
use crate::ui::resources::app_settings::ResolvedPreferences;
use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

/// Per-frame animation delta clamp: stalled frames freeze motion instead of teleporting.
pub(crate) const MAX_ANIMATION_DT: f32 = 0.1;

/// The frames in a row a last pass may ask for a relayout before it counts as a loop. A real ask
/// settles in one; the room past it is for a few such edits on consecutive frames.
pub(crate) const MAX_CARRIED_RELAYOUTS: u8 = 8;

/// [`MAX_CARRIED_RELAYOUTS`] of the frames a moved hover asks for, as a widget that hides while
/// hovered moves it in each.
pub(crate) const MAX_CARRIED_HOVERS: u8 = 8;

/// What `WindowFrames::frame` does this frame, decided at entry from fired wake reasons, input
/// state and prior-frame validity. A paint-only frame with a discarded damage base is
/// unrepresentable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FramePlan {
    /// Skip pre_record, record, finalize, layout and cascade; reuse the prior frame's tree and
    /// cascade. Fired only by the anim-only fast path.
    PaintOnly,
    /// Run record, optional double-layout and finalize, diffing damage against `base`. The other
    /// windows follow the frame when it `leads`: unless a follow of another window's frame is its
    /// one cause.
    FullRecord { base: DamageBase, leads: bool },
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

/// The distinct wake deadlines a frame runtime holds, one per deadline no nearby one covers. Past
/// it, a wake folds into one that fires no later.
const MAX_WAKES: usize = 64;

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
    repaint_requested: bool,
    /// Whether another window's frame, or a change made outside every frame, may have changed the
    /// app since this window last recorded. Not part of what a frame reports as owed.
    follow_requested: bool,
    /// The shared text clock's reading when this window last framed; see
    /// [`Self::tick_text_clock`].
    text_frame: Option<u64>,
    /// Pending absolute wake deadlines, sorted ascending and coalesced, with merged
    /// [`WakeReasons`]. At most [`MAX_WAKES`]; see [`Self::schedule_wake`].
    repaint_wakes: Vec<Wake>,
    /// Whether the current frame needs one settling record pass; at most one per frame.
    relayout_requested: bool,
    /// How many frames in a row a last pass asked for a relayout; see [`Self::carry_relayout`].
    relayouts_carried: u8,
    /// How many frames in a row a moved hover asked for; see [`Self::carry_hover`].
    hovers_carried: u8,
    /// Whether this frame has a cause besides an ask of the one before it: input, a due wake, a
    /// follow. What such a frame carries is no loop.
    driven: bool,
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

    pub(super) fn next_wake(&self) -> Option<Duration> {
        self.repaint_wakes.first().map(|wake| wake.deadline)
    }

    pub(super) const fn request_repaint(&mut self) {
        self.repaint_requested = true;
    }

    #[cfg(any(test, feature = "winit"))]
    pub(super) const fn request_follow(&mut self) {
        self.follow_requested = true;
    }

    pub(super) const fn repaint_requested(&self) -> bool {
        self.repaint_requested
    }

    pub(super) const fn request_relayout(&mut self) {
        self.relayout_requested = true;
    }

    pub(super) const fn relayout_requested(&self) -> bool {
        self.relayout_requested
    }

    /// Whether the relayout this frame's last pass asked for takes the next frame. Past
    /// [`MAX_CARRIED_RELAYOUTS`] frames in a row it is a loop, the app's own logic error: the build
    /// logs one error and asks no more frames, so the window keeps what its last pass recorded.
    /// Refused: an `assert!`, as in an app with `panic = "abort"` a false alarm costs unsaved work;
    /// a `debug_assert!`, which makes a build differ.
    pub(super) fn carry_relayout(&mut self) -> bool {
        if !self.relayout_requested || self.comes_anyway() {
            self.relayouts_carried = 0;
            return self.relayout_requested;
        }
        self.relayouts_carried = self.relayouts_carried.saturating_add(1);
        if self.relayouts_carried == MAX_CARRIED_RELAYOUTS + 1 {
            log::error!(
                "a relayout loop: the last pass of each of {} frames asked for another, by \
                 Ui::request_relayout or by a layout that moved what the pass read",
                self.relayouts_carried,
            );
        }
        self.relayouts_carried <= MAX_CARRIED_RELAYOUTS
    }

    /// Whether a hover this frame's own layout moved, where `moved`, takes the next frame. Bounded
    /// by [`MAX_CARRIED_HOVERS`] as [`Self::carry_relayout`] is. Refused: a second pass, inside
    /// which a widget that hides while hovered would swing.
    pub(super) fn carry_hover(&mut self, moved: bool) -> bool {
        if !moved || self.comes_anyway() {
            self.hovers_carried = 0;
            return moved;
        }
        self.hovers_carried = self.hovers_carried.saturating_add(1);
        if self.hovers_carried == MAX_CARRIED_HOVERS + 1 {
            log::error!(
                "a hover loop: what each of {} frames recorded moved another widget under the \
                 pointer",
                self.hovers_carried,
            );
        }
        self.hovers_carried <= MAX_CARRIED_HOVERS
    }

    /// Whether frames come one after another without what this one carries: it had a cause of its
    /// own, or the next was asked for.
    const fn comes_anyway(&self) -> bool {
        self.driven || self.repaint_requested
    }

    pub(super) const fn begin_pass(&mut self, pass: RecordPass) {
        self.record_pass = pass;
        self.relayout_requested = false;
    }

    /// Drop what a discarded pass asked for: a settling pass and another frame.
    pub(super) const fn withdraw_requests(&mut self) {
        self.relayout_requested = false;
        self.repaint_requested = false;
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

    /// Decide what this frame does, consuming the wakes that fired by now. Named `take_` because a
    /// reader may assume `classify_*` is pure.
    pub(super) fn take_frame_plan(&mut self, input: FrameClassifyInput) -> FramePlan {
        let fired_count = self
            .repaint_wakes
            .partition_point(|wake| wake.deadline <= self.stamp.time);
        let fired_reasons = self
            .repaint_wakes
            .drain(..fired_count)
            .fold(WakeReasons::default(), |acc, wake| acc.merge(wake.reasons));

        let first_frame = self.is_first_frame();
        let display_changed = self
            .prev_stamp
            .is_some_and(|prev| !prev.display.raster_eq(&input.display));
        let force_full =
            first_frame || display_changed || input.damage_base == DamageBase::Discarded;
        // The policy names a cut on `InputSignal`'s ordered scale; the gate is the comparison.
        let input_forces_record = input.input_signal >= input.input_policy.record_threshold();
        // Consumed like the wakes: a request drives exactly one frame.
        let repaint_requested = mem::take(&mut self.repaint_requested);
        let followed = mem::take(&mut self.follow_requested);
        // A moved baseline is no cause of its own: a settings write or a load moves every
        // window's, and the host has each follow it.
        let own = repaint_requested
            || input_forces_record
            || input.close_requested
            || fired_reasons.has_real();
        self.driven =
            input_forces_record || input.close_requested || fired_reasons.has_real() || followed;
        let baseline_moved = self.recorded != Some(input.record_baseline);
        let paint_only = !force_full
            && !baseline_moved
            && !own
            && !followed
            && fired_reasons.is_animation_only();
        if paint_only {
            FramePlan::PaintOnly
        } else {
            self.recorded = Some(input.record_baseline);
            FramePlan::FullRecord {
                base: if force_full {
                    DamageBase::Discarded
                } else {
                    DamageBase::Prev
                },
                leads: own || !followed,
            }
        }
    }

    /// Whether the images left the state the last record was planned under, as the app updated or
    /// freed one in it.
    pub(super) fn images_moved(&self, image_epoch: u32) -> bool {
        self.recorded
            .is_some_and(|recorded| recorded.image_epoch != image_epoch)
    }

    /// Hold a wake at `deadline`, merged with one near it. A merge moves an ask later by less than
    /// one coalesce period, never sooner; only the fold at [`MAX_WAKES`] fires one early.
    pub(super) fn schedule_wake(
        &mut self,
        deadline: Duration,
        reasons: WakeReasons,
        refresh_millihertz: Option<NonZeroU32>,
    ) {
        let coalesce = frame_pacing::coalesce_dt_for_refresh(refresh_millihertz);
        let pos = self
            .repaint_wakes
            .partition_point(|wake| wake.deadline < deadline);
        if let Some(after) = self.repaint_wakes.get_mut(pos)
            && after.deadline - deadline < coalesce
        {
            after.first = after.first.min(deadline);
            after.reasons = after.reasons.merge(reasons);
            return;
        }
        if let Some(before) = self.repaint_wakes[..pos].last_mut()
            && deadline - before.first < coalesce
        {
            before.deadline = deadline;
            before.reasons = before.reasons.merge(reasons);
            return;
        }
        if self.repaint_wakes.len() == MAX_WAKES {
            // Full: fold into a neighbour that fires no later than asked, so no wake is late. One
            // that fires early records a frame, whose widgets ask again.
            let at = pos.min(MAX_WAKES - 1);
            let wake = &mut self.repaint_wakes[at];
            wake.first = wake.first.min(deadline);
            wake.deadline = wake.deadline.min(deadline);
            wake.reasons = wake.reasons.merge(reasons);
            return;
        }
        self.repaint_wakes.insert(
            pos,
            Wake {
                first: deadline,
                deadline,
                reasons,
            },
        );
    }
}

impl FrameRuntime {
    /// Set the last frame's stamp. `Some` makes the next frame warm (skips warmup); `None` is a
    /// cold start.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: Option<FrameStamp>) {
        self.prev_stamp = stamp;
    }

    /// Replace the display the next frame lays out at, as the window driver does.
    pub(crate) const fn set_display(&mut self, display: Display) {
        self.stamp.display = display;
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::ui::frame_runtime::FrameRuntime;
    use crate::ui::frame_runtime::wake::Wake;

    impl FrameRuntime {
        pub(crate) fn repaint_wakes(&self) -> &[Wake] {
            &self.repaint_wakes
        }
    }
}

#[cfg(test)]
mod tests;
