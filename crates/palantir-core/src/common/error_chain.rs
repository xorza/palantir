//! [`ErrorChain`]: an error and every cause under it, for a report a person reads.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// An error, then each cause [`Error::source`] reaches under it on a line of its own, in the shape
/// of std's unstable `std::error::Report`: palantir's errors name their cause in `source` alone,
/// so printing an error by itself hides what failed under it.
///
/// ```
/// # use palantir_core::ErrorChain;
/// # fn report(error: &dyn std::error::Error) {
/// eprintln!("{}", ErrorChain(error));
/// # }
/// ```
///
/// A chain past [`Self::MAX_DEPTH`] causes ends with a line that says so, as a source that leads
/// back into the chain would print forever.
#[derive(Clone, Copy, Debug)]
pub struct ErrorChain<'a>(pub &'a dyn Error);

impl ErrorChain<'_> {
    /// The most causes printed under the error.
    pub const MAX_DEPTH: usize = 64;
}

impl Display for ErrorChain<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)?;
        let mut cause = self.0.source();
        for _ in 0..Self::MAX_DEPTH {
            let Some(error) = cause else {
                return Ok(());
            };
            write!(f, "\ncaused by: {error}")?;
            cause = error.source();
        }
        if cause.is_some() {
            write!(f, "\ncaused by: … more past {} causes", Self::MAX_DEPTH)?;
        }
        Ok(())
    }
}
