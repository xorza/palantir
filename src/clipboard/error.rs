//! [`ClipboardError`]: a clipboard no backend answered for.

use std::error;
use std::fmt;

/// No clipboard backend could answer. Distinct from an empty clipboard, which is why
/// [`Clipboard::text`](crate::clipboard::Clipboard::text) returns a `Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClipboardError;

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no clipboard backend could answer")
    }
}

impl error::Error for ClipboardError {}
