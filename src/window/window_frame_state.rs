//! What a window's host hands its `Ui` for one frame.

use crate::window::screenshot::Screenshot;
use crate::window::window_place::WindowPlace;

/// What the host hands `Ui`: the window manager's edges of one frame, where the window sits, and
/// the screenshot that landed for a frame, which the app may read until the next frame replaces
/// it.
#[derive(Debug, Default)]
pub(crate) struct WindowFrameState {
    pub(crate) edges: WindowEdges,
    pub(crate) place: WindowPlace,
    /// The image that landed for this frame, if one did. Boxed: a rare, cold value kept out of
    /// the fields every pass walks (`hot_struct_sizes`).
    pub(crate) screenshot: Option<Box<Screenshot>>,
}

/// What holds for one frame, cleared as the frame's output drains.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowEdges {
    pub(crate) close_requested: bool,
    /// The window showed no frame since its last one, hidden by occlusion or a minimize.
    pub(crate) shown_again: bool,
}
