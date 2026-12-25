//! [`HostSeam`]: what a `Ui` and its host hand each other across frames.

use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::ui::window_frames::present::screenshot_lane::ScreenshotLane;
use crate::window::waker::Waker;
use crate::window::window_frame_state::WindowFrameState;
use crate::window::window_requests::WindowRequests;

/// What a `Ui` and the host of its window hand each other: recorder requests, host facts, the
/// images it owes the app, the window's GPU timings and its waker.
#[derive(Debug)]
pub(super) struct HostSeam {
    pub(super) window_requests: WindowRequests,
    pub(super) window_frame: WindowFrameState,
    pub(super) screenshots: ScreenshotLane,
    /// This window's latest GPU timing sample, published by the backend on each submit. Boxed,
    /// as the sample is cold (`internals::hot_struct_sizes`).
    pub(super) gpu_pass_stats: Box<GpuPassStats>,
    /// Asks this window's host for a frame from any thread; set once the window opens.
    pub(super) waker: Waker,
}

impl Default for HostSeam {
    fn default() -> Self {
        Self {
            window_requests: WindowRequests::default(),
            window_frame: WindowFrameState::default(),
            screenshots: ScreenshotLane::default(),
            gpu_pass_stats: Box::default(),
            waker: Waker::new(|| {}),
        }
    }
}
