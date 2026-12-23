//! [`TextPos`]: a byte offset and which of its two places it names.
//!
//! - **A position holds its side.** A byte at a soft wrap ends one row and starts the next, and a
//!   byte where the direction turns has two places on one row, so a hit, a caret and a row are
//!   asked with the side, as Flutter's
//!   [`TextPosition`](https://api.flutter.dev/flutter/dart-ui/TextPosition-class.html) and Parley's
//!   [`Cursor`](https://docs.rs/parley/latest/parley/editing/struct.Cursor.html) hold an affinity.
//!   Refused: a second field beside a byte, which a writer of the byte leaves stale.
//! - **The side stays in the crate**: a public [`TextProbe`](crate::TextProbe) answers bytes, until
//!   a caller outside needs it. Refused: exporting this now, for no caller.

/// Which of its two places a byte at a soft wrap or a direction change names, as Flutter's
/// `TextAffinity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TextAffinity {
    /// After the character before it: the end of the upper row.
    Upstream,
    /// Before the character after it: the start of the lower row.
    #[default]
    Downstream,
}

/// A byte offset into a text and its side. No `From<usize>`: a caller names the side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextPos {
    pub(crate) byte: usize,
    pub(crate) affinity: TextAffinity,
}

impl TextPos {
    pub(crate) const fn upstream(byte: usize) -> Self {
        Self {
            byte,
            affinity: TextAffinity::Upstream,
        }
    }

    pub(crate) const fn downstream(byte: usize) -> Self {
        Self {
            byte,
            affinity: TextAffinity::Downstream,
        }
    }
}
