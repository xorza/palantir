//! What a window's host hands its `Ui` for one frame.

use crate::window::screenshot::Screenshot;

/// What the host hands `Ui` for one frame: a close request, cleared as the frame's output drains, and
/// the screenshot that landed, which the app may read until the next frame replaces it.
#[derive(Debug, Default)]
pub(crate) struct WindowFrameState {
    pub(crate) close_requested: bool,
    /// The image that landed for this frame, if one did. Boxed: a rare, cold value kept out of
    /// the fields every pass walks (`hot_struct_sizes`).
    pub(crate) screenshot: Option<Box<Screenshot>>,
}
