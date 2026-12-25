//! What a window's host hands its `Ui` for one frame.

use crate::primitives::geometry::size::Size;
use crate::window::screenshot::Screenshot;
use crate::window::window_placement::WindowPlacement;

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

/// Where the window sits, as of the last frame the host tried, or as it opened before one; the
/// `Default` is a host that reports none.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowPlace {
    pub(crate) placement: WindowPlacement,
    /// The content size in logical px the window returns to from maximized; `None` where the
    /// host tracks none, which reads as the live size.
    pub(crate) restored_size: Option<Size>,
}
