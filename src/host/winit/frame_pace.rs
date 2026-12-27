//! [`FramePace`]: when a window's next frame starts.

use std::time::Instant;

use crate::host::winit::frame_present::FramePresent;

/// When a window's next frame runs, and the waits it takes first: one whatever asks for it, and one
/// where the app does. Apart, as a wait held in `next` would end at the first input or follow.
#[derive(Clone, Copy, Debug)]
pub(super) struct FramePace {
    next: FramePresent,
    /// The instant before which the window starts no frame but a close request's; `None` for no
    /// wait. A frame that runs sets it to its
    /// [`FrameReport::earliest_repaint_at`](crate::FrameReport::earliest_repaint_at) less a
    /// [`reduced_frame_slack`](crate::display::frame_pacing::reduced_frame_slack); a failed acquire and a
    /// device recovery then [hold](Self::hold_until) the window.
    pub(super) earliest_redraw_at: Option<Instant>,
    /// What the last frame's [`FrameClock::tick`](crate::host::winit::frame_clock::FrameClock::tick)
    /// gave: what the app drives starts no sooner, and input and the platform do not wait for it.
    refresh_at: Option<Instant>,
    /// The platform was asked for a redraw that has not come.
    pub(super) redraw_asked: bool,
}

impl FramePace {
    pub(super) const IDLE: Self = Self {
        next: FramePresent::Idle,
        earliest_redraw_at: None,
        refresh_at: None,
        redraw_asked: false,
    };

    /// A frame ran and asked for `next`, which waits for `refresh_at`, as all that the app drives.
    pub(super) fn settle(&mut self, next: FramePresent, refresh_at: Option<Instant>) {
        self.refresh_at = refresh_at;
        self.next = match (next, refresh_at) {
            (FramePresent::Immediate, Some(at)) => FramePresent::At(at),
            (FramePresent::At(due), Some(at)) => FramePresent::At(due.max(at)),
            (next, _) => next,
        };
    }

    /// A frame at once, for what comes from outside the app: input, the platform, a remote's step.
    pub(super) const fn ask_now(&mut self) {
        self.next = FramePresent::Immediate;
    }

    /// A frame for what the app does past the window's own frame: another window's frame, a wake, a
    /// setting. It keeps a frame asked at once.
    pub(super) fn ask_for_app(&mut self) {
        if self.next != FramePresent::Immediate {
            self.next = self
                .refresh_at
                .map_or(FramePresent::Immediate, FramePresent::At);
        }
    }

    /// The window runs no frame until one is asked.
    pub(super) const fn rest(&mut self) {
        self.next = FramePresent::Idle;
    }

    /// When a frame the app drives may run, where that is past `now`.
    pub(super) fn app_waits_until(self, now: Instant) -> Option<Instant> {
        self.refresh_at.filter(|&at| now < at)
    }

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
pub(super) mod test_internals {
    use crate::host::winit::frame_pace::FramePace;
    use crate::host::winit::frame_present::FramePresent;

    impl FramePace {
        pub(crate) const fn next(self) -> FramePresent {
            self.next
        }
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
        let mut pace = FramePace::IDLE;
        pace.ask_now();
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

    /// With a refresh at 16 ms, an ask for the app runs at 16 and input's at once, whichever of the
    /// two comes first; with none to wait for, both at once. What the frame itself asked for waits
    /// as an ask does: at once, or for a time before the refresh, is at 16, and 20 stays 20.
    #[test]
    fn what_the_app_drives_waits_for_the_refresh_and_input_does_not() {
        let t0 = Instant::now();
        let refresh = t0 + Duration::from_millis(16);
        let settled = |refresh_at| {
            let mut pace = FramePace::IDLE;
            pace.settle(FramePresent::Idle, refresh_at);
            pace
        };

        let mut pace = settled(Some(refresh));
        assert_eq!(pace.app_waits_until(t0), Some(refresh));
        assert_eq!(pace.app_waits_until(refresh), None);
        pace.ask_for_app();
        assert_eq!(pace.due(t0), FramePresent::At(refresh));
        assert_eq!(pace.due(refresh), FramePresent::Immediate);
        pace.ask_now();
        assert_eq!(pace.due(t0), FramePresent::Immediate);
        pace.ask_for_app();
        assert_eq!(pace.due(t0), FramePresent::Immediate, "input's stands");

        let at = |ms| FramePresent::At(t0 + Duration::from_millis(ms));
        for (next, waits, want) in [
            (FramePresent::Immediate, Some(refresh), at(16)),
            (at(5), Some(refresh), at(16)),
            (at(20), Some(refresh), at(20)),
            (FramePresent::Idle, Some(refresh), FramePresent::Idle),
            (FramePresent::Immediate, None, FramePresent::Immediate),
            (at(5), None, at(5)),
        ] {
            let mut pace = FramePace::IDLE;
            pace.settle(next, waits);
            assert_eq!(pace.next(), want, "{next:?}, {waits:?}");
        }

        let mut pace = settled(None);
        assert_eq!(pace.app_waits_until(t0), None);
        pace.ask_for_app();
        assert_eq!(pace.due(t0), FramePresent::Immediate);
    }
}
