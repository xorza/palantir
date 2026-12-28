//! [`LocateMiss`]: why a place an app names found nothing.

use crate::driver::error::LocateError;

/// How many candidates [`LocateMiss::NotFound`] lists.
const NEAREST: usize = 10;

/// Why [`Locate::find_all`](crate::Locate::find_all) found no place, without the locator, whose
/// text [`Locator`](crate::Locator) adds as it turns this into a [`LocateError`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocateMiss {
    /// Nothing matches; `nearest` lists what to try instead, which [`Self::not_found`] picks.
    NotFound {
        /// Names to try instead.
        nearest: Vec<String>,
    },
    /// It matches only what does not show, so no pointer reaches it.
    OffScreen,
    /// The app's own reason, for a person to read. Refused: an associated error type, which would
    /// put a type parameter on [`PlayError`](crate::PlayError) and all that hold it.
    Refused {
        /// What stands in the way, as the end of a sentence.
        reason: String,
    },
}

impl LocateMiss {
    /// Nothing is named `wanted`: the nearest are the `candidates` that contain it, ignoring case,
    /// or the first ones when none does, ten at most. Each is trimmed, and an empty one left out.
    pub fn not_found(wanted: &str, candidates: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let wanted = wanted.to_lowercase();
        let (mut close, mut first) = (Vec::new(), Vec::new());
        for candidate in candidates {
            let candidate = candidate.as_ref().trim();
            if candidate.is_empty() {
                continue;
            }
            if candidate.to_lowercase().contains(&wanted) {
                close.push(candidate.to_owned());
                if close.len() == NEAREST {
                    break;
                }
            }
            if first.len() < NEAREST {
                first.push(candidate.to_owned());
            }
        }
        Self::NotFound {
            nearest: if close.is_empty() { first } else { close },
        }
    }

    /// This miss as the error of `locator`, a locator's `Debug` text.
    pub(crate) fn into_error(self, locator: String) -> LocateError {
        match self {
            Self::NotFound { nearest } => LocateError::NotFound { locator, nearest },
            Self::OffScreen => LocateError::OffScreen { locator },
            Self::Refused { reason } => LocateError::Refused { locator, reason },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::driver::locate_miss::LocateMiss;

    /// Of the candidates, those that contain the text come alone, in order and ignoring case; when
    /// none does, the first ten, blank ones left out.
    #[test]
    fn a_miss_names_the_nearest() {
        let nearest = |wanted: &str, candidates: &[&str]| {
            let LocateMiss::NotFound { nearest } = LocateMiss::not_found(wanted, candidates) else {
                panic!("a miss by name is not found");
            };
            nearest
        };
        let few = ["Open", " Save As ", "", "  ", "save"];
        assert_eq!(nearest("SAVE", &few), ["Save As", "save"]);
        assert_eq!(nearest("Quit", &few), ["Open", "Save As", "save"]);
        assert!(nearest("Quit", &[]).is_empty());

        let many: Vec<String> = (0..24)
            .map(|n| format!("{}{n}", ["a", "b"][n % 2]))
            .collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(nearest("z", &many), many[..10]);
        let b: Vec<&str> = many.iter().copied().skip(1).step_by(2).take(10).collect();
        assert_eq!(nearest("b", &many), b, "b1 to b19 of b1 to b23");
    }
}
