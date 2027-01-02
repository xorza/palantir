//! [`ClipboardError`]: a clipboard the system did not let be read.

use std::error;
use std::fmt;

/// The system's clipboard could not be read. Distinct from an empty clipboard, which is why
/// [`Clipboard::text`](crate::clipboard::Clipboard::text) returns a `Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardError;

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the system's clipboard could not be read")
    }
}

impl error::Error for ClipboardError {}
