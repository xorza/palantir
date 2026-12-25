//! [`Wakes`]: when a window next frames with nobody asking.

use std::time::Duration;

/// The two times that wake a window: `src/ui/AGENTS.md`, "What wakes a window is two times, not a
/// queue".
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wakes {
    /// The soonest [`Ui::request_repaint_after`](crate::Ui::request_repaint_after) of the last
    /// record, which wakes a full record; that one clears it.
    record: Option<Duration>,
    /// The next step of a paint animation, which alone needs only damage and paint. Set as each
    /// frame closes.
    step: Option<Duration>,
}

/// Which of [`Wakes`] a frame came for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FiredWakes {
    pub(super) record: bool,
    pub(super) step: bool,
}

impl Wakes {
    /// Hold a record at `at`; one held already at a sooner time stays, as that record asks again.
    pub(super) fn ask_record(&mut self, at: Duration) {
        self.record = Some(self.record.map_or(at, |held| held.min(at)));
    }

    pub(super) const fn set_step(&mut self, at: Option<Duration>) {
        self.step = at;
    }

    /// The time to wake at: the sooner of the two, or the later where they stand less than one
    /// `refresh` apart, so one frame serves both.
    pub(super) fn next(&self, refresh: Duration) -> Option<Duration> {
        match (self.record, self.step) {
            (Some(record), Some(step)) if record.abs_diff(step) < refresh => Some(record.max(step)),
            (record, step) => record.into_iter().chain(step).min(),
        }
    }

    /// Take what is due by `now`.
    pub(super) fn take(&mut self, now: Duration) -> FiredWakes {
        let due = |held: &mut Option<Duration>| held.take_if(|at| *at <= now).is_some();
        FiredWakes {
            record: due(&mut self.record),
            step: due(&mut self.step),
        }
    }

    pub(super) const fn clear_record(&mut self) {
        self.record = None;
    }

    pub(super) const fn clear(&mut self) {
        self.record = None;
        self.step = None;
    }
}
