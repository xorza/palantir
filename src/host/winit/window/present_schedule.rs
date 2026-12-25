//! [`PresentSchedule`]: when a window's next frame runs, from how its last acquire went.

use crate::ui::frame_report::FrameReport;
use glam::UVec2;
use std::time::Duration;

/// First delay after a `Validation` or `Lost` acquire: about one frame at 60 Hz.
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
    /// The swapchain no longer matches the surface.
    Outdated,
    /// The platform lost the surface, and the host makes a new one.
    Lost,
    Timeout,
    /// The call was rejected.
    Validation,
    /// The window is not visible.
    Occluded,
}

/// When the next frame runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wake {
    Now,
    /// At this frame time.
    At(Duration),
    Idle,
}

/// What a window does after a frame's acquire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PresentDecision {
    /// Rebuild the swapchain before the next acquire.
    pub(super) rebuild: bool,
    pub(super) wake: Wake,
    /// The least wait before the next frame, whatever asks for it.
    pub(super) retry_after: Option<Duration>,
}

/// The acquire history a window's next frames depend on.
#[derive(Debug, Default)]
pub(super) struct PresentSchedule {
    /// How long the next frame waits before retrying an acquire that failed validation or lost
    /// its surface; `None` while healthy. These can repeat, so without a delay the host builds a
    /// full CPU draw list per loop iteration for nothing. Doubles to [`ACQUIRE_RETRY_MAX`].
    acquire_retry: Option<Duration>,
    /// The surface size a suboptimal acquire last rebuilt for, so the swapchain rebuilds once per
    /// size, not every frame while a resize is pending. Cleared by an optimal present and by any
    /// other rebuild, so a later suboptimal acquire at a size seen before rebuilds again.
    suboptimal_handled: Option<UVec2>,
}

impl PresentSchedule {
    /// Settle the frame `report` describes, whose acquire gave `outcome`.
    pub(super) fn after(
        &mut self,
        outcome: AcquireOutcome,
        report: &FrameReport,
    ) -> PresentDecision {
        let retry = self.acquire_retry.take();
        let mut rebuild = false;
        let repaint = match outcome {
            AcquireOutcome::Skipped => report.repaint_requested,
            AcquireOutcome::Presented => {
                self.suboptimal_handled = None;
                report.repaint_requested
            }
            AcquireOutcome::Withheld => {
                self.acquire_retry = retry;
                true
            }
            AcquireOutcome::Suboptimal(size) => {
                if self.suboptimal_handled != Some(size) {
                    self.suboptimal_handled = Some(size);
                    rebuild = true;
                }
                report.repaint_requested
            }
            AcquireOutcome::Outdated => {
                self.suboptimal_handled = None;
                rebuild = true;
                true
            }
            AcquireOutcome::Timeout => true,
            // A surface made again can fail again, so a loss backs off as a rejection does.
            AcquireOutcome::Validation | AcquireOutcome::Lost => {
                self.suboptimal_handled = None;
                self.acquire_retry = Some(retry.map_or(ACQUIRE_RETRY_MIN, |delay| {
                    (delay * 2).min(ACQUIRE_RETRY_MAX)
                }));
                true
            }
            AcquireOutcome::Occluded => false,
        };
        let wake = if repaint {
            Wake::Now
        } else if let Some(due) = report.repaint_at {
            Wake::At(due)
        } else {
            Wake::Idle
        };
        PresentDecision {
            rebuild,
            wake,
            retry_after: self.acquire_retry,
        }
    }
}
