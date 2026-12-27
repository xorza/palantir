//! [`HostSeam`]: what a `Ui` and its host hand each other across frames.

use crate::ui::window_frames::screenshot_lane::ScreenshotLane;
use crate::window::window_requests::WindowRequests;

/// What a `Ui` and the host of its window hand each other: recorder requests, a close request, and the
/// images the host owes the app.
#[derive(Debug, Default)]
pub(super) struct HostSeam {
    pub(super) window_requests: WindowRequests,
    /// A close the desktop or a host asked, until the frame's output drains.
    pub(super) close_requested: bool,
    pub(super) screenshots: ScreenshotLane,
}
