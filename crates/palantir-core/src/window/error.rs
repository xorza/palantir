//! Why a window gave no image, [`ScreenshotError`], and why one did not open, [`OpenWindowError`].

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

/// Why [`Commands::open_window`](crate::Commands::open_window) opened no window.
#[derive(Debug)]
pub enum OpenWindowError {
    /// The window is open already, and stays as it is.
    AlreadyOpen,
    /// A later command closed it before it opened.
    Withdrawn,
    /// The system or the device gave no window.
    Refused {
        /// What it reported.
        source: Box<dyn error::Error + Send + Sync>,
    },
    /// The host opens none: an `OffscreenHost`, whose owner reads the ask in `window_commands`.
    NoWindows,
}

impl fmt::Display for OpenWindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlreadyOpen => "the window is open already",
            Self::Withdrawn => "the window was closed before it opened",
            Self::Refused { .. } => "the window could not be opened",
            Self::NoWindows => "the host opens no windows",
        })
    }
}

impl error::Error for OpenWindowError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Refused { source } => Some(&**source),
            Self::AlreadyOpen | Self::Withdrawn | Self::NoWindows => None,
        }
    }
}
