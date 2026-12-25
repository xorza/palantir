//! [`FramePace`]: when a window's next frame starts.

use std::time::Instant;

use crate::host::winit::frame_present::FramePresent;

/// When a window's next frame runs, and the wait it takes first whatever asks for it. Two facts, as
/// a wait held in `next` would end at the first input or follow.
#[derive(Clone, Copy, Debug)]
pub(super) struct FramePace {
    pub(super) next: FramePresent,
    /// The instant before which the window starts no frame but a close request's; `None` for no
    /// wait. A frame that runs sets it to its
    /// [`FrameReport::earliest_repaint_at`](crate::FrameReport::earliest_repaint_at) less a
    /// [`reduced_frame_slack`](crate::display::frame_pacing::reduced_frame_slack); a failed acquire and a
    /// device recovery then [hold](Self::hold_until) the window.
    pub(super) earliest_redraw_at: Option<Instant>,
}

impl FramePace {
    pub(super) const IDLE: Self = Self {
        next: FramePresent::Idle,
        earliest_redraw_at: None,
    };

    /// Start no frame before `at`, nor before what already holds the window.
    pub(super) fn hold_until(&mut self, at: Instant) {
        self.earliest_redraw_at = self.earliest_redraw_at.max(Some(at));
    }

    pub(super) fn is_held(self, now: Instant) -> bool {
        self.earliest_redraw_at.is_some_and(|at| now < at)
    }

    /// The next frame as `now` finds it, after its wait.
    pub(super) fn due(self, now: Instant) -> FramePresent {
        match (self.next, self.earliest_redraw_at) {
            (next, None) | (next @ FramePresent::Idle, _) => next,
            (FramePresent::Immediate, Some(at)) => FramePresent::At(at),
            (FramePresent::At(due), Some(at)) => FramePresent::At(due.max(at)),
        }
        .resolve(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::host::winit::frame_pace::FramePace;
    use crate::host::winit::frame_present::FramePresent;

    /// A hold ends at its instant, not after it, and a second one only puts the end off.
    #[test]
    fn a_hold_lasts_until_the_latest_end_asked() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut pace = FramePace {
            next: FramePresent::Immediate,
            ..FramePace::IDLE
        };
        assert!(!pace.is_held(t0));
        assert_eq!(pace.due(t0), FramePresent::Immediate);
        for (hold, end) in [(100, 100), (50, 100), (300, 300)] {
            pace.hold_until(at(hold));
            assert!(pace.is_held(at(end - 1)), "held to {hold}");
            assert!(!pace.is_held(at(end)), "held to {hold}");
            assert_eq!(pace.due(at(end - 1)), FramePresent::At(at(end)));
            assert_eq!(pace.due(at(end)), FramePresent::Immediate);
        }
    }
}
