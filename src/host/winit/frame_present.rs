//! [`FramePresent`]: when a window runs its next frame, which the window sets and its set paces.

use std::time::Instant;

/// When a window's next frame runs. Why it runs is its `FrameRuntime`'s, which holds the reason
/// through a frame the window skips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FramePresent {
    Immediate,
    At(Instant),
    Idle,
}

impl FramePresent {
    /// Collapse a deadline already due into `Immediate`; a past `WaitUntil` spins the loop.
    pub(super) fn resolve(self, now: Instant) -> Self {
        match self {
            Self::At(t) if t <= now => Self::Immediate,
            other => other,
        }
    }

    /// This frame as the reduced-power interval holds it: due no sooner than `earliest_redraw_at`.
    pub(super) fn held_until(self, earliest_redraw_at: Option<Instant>) -> Self {
        let Some(at) = earliest_redraw_at else {
            return self;
        };
        match self {
            Self::Immediate => Self::At(at),
            Self::At(due) => Self::At(due.max(at)),
            Self::Idle => Self::Idle,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::host::winit::frame_present::FramePresent;

    #[test]
    fn due_deadlines_resolve_to_immediate_and_future_ones_stand() {
        let now = Instant::now();
        let past = now - Duration::from_millis(1);
        let future = now + Duration::from_millis(16);

        assert_eq!(FramePresent::At(past).resolve(now), FramePresent::Immediate);
        // `<=` — a deadline landing exactly on `now` is due, not pending.
        assert_eq!(FramePresent::At(now).resolve(now), FramePresent::Immediate);
        assert_eq!(
            FramePresent::At(future).resolve(now),
            FramePresent::At(future)
        );
        assert_eq!(
            FramePresent::Immediate.resolve(now),
            FramePresent::Immediate
        );
        assert_eq!(FramePresent::Idle.resolve(now), FramePresent::Idle);
    }
}
