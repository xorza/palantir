//! [`PresentSchedule`]: what a window does after a frame, from how its acquire went.

use std::time::Duration;

use glam::UVec2;

use crate::host::winit::frame_clock::FrameOutcome;

/// First delay after an acquire that failed: about one frame at 60 Hz.
const ACQUIRE_RETRY_MIN: Duration = Duration::from_millis(16);

/// Ceiling for the back-off: two wake-ups a second.
const ACQUIRE_RETRY_MAX: Duration = Duration::from_millis(500);

/// What a frame's acquire gave, as the schedule reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AcquireOutcome {
    /// The frame painted nothing, so it acquired nothing.
    Skipped,
    /// Drawn and not presented, so the next frame paints whole; nothing acquired, so the history of
    /// the acquires stands.
    Withheld,
    Presented,
    /// Presented from a stale swapchain of this size.
    Suboptimal(UVec2),
    /// The swapchain, of this size, no longer matches the surface.
    Outdated(UVec2),
    /// The platform lost the surface, and the host makes a new one.
    Lost,
    Timeout,
    /// The call was rejected.
    Validation,
    /// The window is not visible, and showing again asks for a frame.
    Occluded,
}

impl AcquireOutcome {
    /// What the frame left for the display.
    pub(super) const fn frame(self) -> FrameOutcome {
        match self {
            Self::Presented | Self::Suboptimal(_) => FrameOutcome::Presented,
            Self::Skipped
            | Self::Withheld
            | Self::Outdated(_)
            | Self::Lost
            | Self::Timeout
            | Self::Validation
            | Self::Occluded => FrameOutcome::Unpresented,
        }
    }
}

/// What the next frame runs for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NextFrame {
    /// What the frame asked for, if anything.
    Asked,
    /// To show what this one could not, whatever it asked for.
    Retry,
    /// Nothing, until the platform asks.
    Idle,
}

/// What a window does after a frame's acquire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PresentDecision {
    /// Rebuild the swapchain before the next acquire.
    pub(super) rebuild: bool,
    pub(super) next: NextFrame,
    /// The least wait before the next frame, whatever asks for it.
    pub(super) retry_after: Option<Duration>,
}

/// The acquire history a window's next frames depend on.
#[derive(Debug, Default)]
pub(super) struct PresentSchedule {
    /// How long the next frame waits before retrying an acquire that failed; `None` while healthy.
    /// A failure can repeat, so without a delay the host builds a full CPU draw list per loop
    /// iteration for nothing. Doubles to [`ACQUIRE_RETRY_MAX`].
    acquire_retry: Option<Duration>,
    /// The size of the last swapchain found outdated since a present. A rebuild mends the first at a
    /// size, which retries at once, as each step of a live resize makes one; the next at that size
    /// backs off.
    outdated: Option<UVec2>,
    /// The surface size a suboptimal acquire last rebuilt for, so the swapchain rebuilds once per
    /// size, not every frame while a resize is pending. Cleared by an optimal present and by any
    /// other rebuild, so a later suboptimal acquire at a size seen before rebuilds again.
    suboptimal_handled: Option<UVec2>,
}

impl PresentSchedule {
    /// Settle a frame whose acquire gave `outcome`.
    pub(super) fn after(&mut self, outcome: AcquireOutcome) -> PresentDecision {
        let retry = self.acquire_retry.take();
        let mut rebuild = false;
        if outcome.frame() == FrameOutcome::Presented {
            self.outdated = None;
        }
        let next = match outcome {
            AcquireOutcome::Skipped => NextFrame::Asked,
            AcquireOutcome::Presented => {
                self.suboptimal_handled = None;
                NextFrame::Asked
            }
            AcquireOutcome::Withheld => {
                self.acquire_retry = retry;
                NextFrame::Retry
            }
            AcquireOutcome::Suboptimal(size) => {
                if self.suboptimal_handled != Some(size) {
                    self.suboptimal_handled = Some(size);
                    rebuild = true;
                }
                NextFrame::Asked
            }
            AcquireOutcome::Outdated(size) => {
                self.suboptimal_handled = None;
                rebuild = true;
                if self.outdated.replace(size) == Some(size) {
                    self.back_off(retry);
                }
                NextFrame::Retry
            }
            // Metal answers a timeout at once, having waited for nothing.
            AcquireOutcome::Timeout => {
                self.back_off(retry);
                NextFrame::Retry
            }
            // A surface made again can fail again, so a loss backs off as a rejection does.
            AcquireOutcome::Validation | AcquireOutcome::Lost => {
                self.suboptimal_handled = None;
                self.back_off(retry);
                NextFrame::Retry
            }
            AcquireOutcome::Occluded => NextFrame::Idle,
        };
        PresentDecision {
            rebuild,
            next,
            retry_after: self.acquire_retry,
        }
    }

    /// Put the next acquire off, by twice the wait `before` the one that failed.
    fn back_off(&mut self, before: Option<Duration>) {
        self.acquire_retry = Some(before.map_or(ACQUIRE_RETRY_MIN, |delay| {
            (delay * 2).min(ACQUIRE_RETRY_MAX)
        }));
    }
}
