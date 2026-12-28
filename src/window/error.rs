//! [`ScreenshotError`]: why [`Commands::screenshot`](crate::Commands::screenshot) gave no
//! image.

use std::error;
use std::fmt;

use crate::window::screenshot::MAX_PENDING_SCREENSHOTS;

/// Why a screenshot asked for gives no image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotError {
    /// The region holds no pixel of the window, at the ask or in the frame that was to paint it.
    EmptyRegion,
    /// The window already owes as many images as it holds at once (asked and not painted, or on
    /// their way back). One lands a frame, so a later ask finds room.
    Full,
}

impl fmt::Display for ScreenshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyRegion => f.write_str("the region holds no pixel of the window"),
            Self::Full => write!(
                f,
                "the window owes {MAX_PENDING_SCREENSHOTS} screenshots already; one lands a frame"
            ),
        }
    }
}

impl error::Error for ScreenshotError {}
