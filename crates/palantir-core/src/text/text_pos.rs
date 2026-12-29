//! [`TextPos`]: a byte offset and which of its two places it names.
//!
//! - **A position holds its side.** A byte at a soft wrap ends one row and starts the next, and a
//!   byte where the direction turns has two places on one row, so a hit, a caret and a row are
//!   asked with the side, as Flutter's
//!   [`TextPosition`](https://api.flutter.dev/flutter/dart-ui/TextPosition-class.html) and Parley's
//!   [`Cursor`](https://docs.rs/parley/latest/parley/editing/struct.Cursor.html) hold an affinity.
//!   Refused: a second field beside a byte, which a writer of the byte leaves stale.
//! - **A probe takes and gives the side**, so a text field of an app's own places its caret as well as
//!   the stock one. Refused: a second pair of calls over bytes alone, which drops the side.

/// Which of its two places a byte at a soft wrap or a direction change names, as Flutter's
/// `TextAffinity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAffinity {
    /// After the character before it: the end of the upper row.
    Upstream,
    /// Before the character after it: the start of the lower row.
    #[default]
    Downstream,
}

/// A byte offset into a text and which of its two places it names, as Flutter's `TextPosition`: a
/// [`TextProbe`](crate::TextProbe) hits one and puts a [`Caret`](crate::Caret) at one. No
/// `From<usize>`, as a caller names the side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextPos {
    /// Into the text, at a character's boundary.
    pub byte: usize,
    /// Which place, where the byte has two.
    pub affinity: TextAffinity,
}

impl TextPos {
    /// `byte`, after the character before it.
    pub const fn upstream(byte: usize) -> Self {
        Self {
            byte,
            affinity: TextAffinity::Upstream,
        }
    }

    /// `byte`, before the character after it: where a caret goes that nothing put on the other side.
    pub const fn downstream(byte: usize) -> Self {
        Self {
            byte,
            affinity: TextAffinity::Downstream,
        }
    }
}
