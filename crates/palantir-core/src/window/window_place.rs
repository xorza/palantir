//! [`WindowPlace`]: where a host says its window sits.

use crate::primitives::geometry::size::Size;
use crate::window::window_placement::WindowPlacement;

/// Where the window sits, as of the last frame the host tried, or as it opened before one; the
/// `Default` is a host that reports none.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowPlace {
    pub placement: WindowPlacement,
    /// The content size in logical px the window returns to from maximized; `None` where the
    /// host tracks none, which reads as the live size.
    pub restored_size: Option<Size>,
}
