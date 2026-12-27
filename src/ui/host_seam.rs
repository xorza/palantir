//! [`HostSeam`]: what a `Ui` and its host hand each other across frames.

use crate::ui::window_frames::screenshot_lane::ScreenshotLane;
use crate::window::window_frame_state::WindowFrameState;
use crate::window::window_requests::WindowRequests;

/// What a `Ui` and the host of its window hand each other: recorder requests, what the host says of
/// one frame, and the images it owes the app.
#[derive(Debug, Default)]
pub(super) struct HostSeam {
    pub(super) window_requests: WindowRequests,
    pub(super) window_frame: WindowFrameState,
    pub(super) screenshots: ScreenshotLane,
}
