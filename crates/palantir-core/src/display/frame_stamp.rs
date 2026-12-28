//! [`FrameStamp`]: the display a frame presents under, and when.

use crate::display::Display;
use std::time::Duration;

/// Per-frame window-driver inputs: monotonic `time` and the active [`Display`]. One struct so `Ui`
/// retains one `Option<FrameStamp>`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStamp {
    pub display: Display,
    pub time: Duration,
}

#[doc(hidden)]
impl FrameStamp {
    pub const fn new(display: Display, time: Duration) -> Self {
        Self { display, time }
    }
}
