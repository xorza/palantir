//! [`ShotName`]: what a script names a picture by.

use std::fmt::{self, Display, Formatter};

/// A picture's name, which its file takes: letters, digits, spaces, `-` and `_`, not all spaces. So
/// it stays in the output folder, and no name ends in the `.diff` of a comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShotName(String);

impl ShotName {
    pub(super) fn checked(text: &str) -> Option<Self> {
        let held = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
        (!text.trim().is_empty() && text.chars().all(held)).then(|| Self(text.to_owned()))
    }

    /// Whether both name one file on a file system that ignores case.
    pub(super) fn is_same_file(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl Display for ShotName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
