//! [`RecordPass`]: which of a frame's records runs.

/// Which record pass of its frame runs. An app is not told: its record reads the app and draws, so
/// one more changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RecordPass {
    /// A cold window's first frame only, and its output is discarded: its layout is what the next
    /// pass reads.
    Warmup,
    /// Every recorded frame's.
    #[default]
    First,
    /// The one past [`Self::First`], where the layout left what that one read untrue.
    Second,
}
