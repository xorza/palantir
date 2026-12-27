//! [`Wakes`]: when a window next frames with nobody asking.

use std::time::Duration;

use crate::ui::frame_asks::RecordWake;
use crate::ui::frame_cause::FrameCause;

/// The two times that wake a window: `src/ui/AGENTS.md`, "What wakes a window is two times, not a
/// queue".
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wakes {
    /// The soonest [`Recorder::request_repaint_after`](crate::widget::Recorder::request_repaint_after) of the last
    /// record, which wakes a full record for its cause; each record sets it again.
    record: Option<RecordWake>,
    /// The next step of a paint animation, which alone needs only damage and paint. Set as each
    /// frame closes.
    step: Option<Duration>,
}

/// Which of [`Wakes`] a frame came for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FiredWakes {
    pub(super) record: Option<FrameCause>,
    pub(super) step: bool,
}

impl Wakes {
    /// Hold the record a frame's record asked for, `None` for none, in place of the one held.
    pub(super) const fn set_record(&mut self, wake: Option<RecordWake>) {
        self.record = wake;
    }

    /// Hold `wake` too, unless a sooner one is held.
    pub(super) fn ask_record(&mut self, wake: RecordWake) {
        if self.record.is_none_or(|held| wake.at < held.at) {
            self.record = Some(wake);
        }
    }

    /// The cause of the record held.
    pub(super) fn record_cause(&self) -> Option<FrameCause> {
        self.record.map(|held| held.cause)
    }

    pub(super) const fn set_step(&mut self, at: Option<Duration>) {
        self.step = at;
    }

    /// The time to wake at: the sooner of the two, or the later where they stand less than one
    /// `refresh` apart, so one frame serves both.
    pub(super) fn next(&self, refresh: Duration) -> Option<Duration> {
        match (self.record.map(|held| held.at), self.step) {
            (Some(record), Some(step)) if record.abs_diff(step) < refresh => Some(record.max(step)),
            (record, step) => record.into_iter().chain(step).min(),
        }
    }

    /// Take what is due by `now`.
    pub(super) fn take(&mut self, now: Duration) -> FiredWakes {
        FiredWakes {
            record: self
                .record
                .take_if(|held| held.at <= now)
                .map(|held| held.cause),
            step: self.step.take_if(|at| *at <= now).is_some(),
        }
    }
}
