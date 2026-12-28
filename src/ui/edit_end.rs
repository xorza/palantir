//! [`EditEnd`]: how a text edit ended.

/// How a text edit ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditEnd {
    /// Enter in a single-line field: the accept signal. A field that stays shown keeps the focus
    /// and is ready for the next edit.
    Submitted,
    /// Escape with no selection left to collapse: the cancel signal. Nothing is committed.
    Canceled,
    /// The focus went elsewhere, but to the field's own menu.
    Blurred,
}
