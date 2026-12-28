//! The clip-scope push the encoder hands the sink.

use palantir_core::{Corners, Rect};

/// Scissor clip payload. `corners` is all-zero for plain rect clips; non-zero selects the
/// composer's rounded-mask path.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushClipPayload {
    pub rect: Rect,
    pub corners: Corners,
}

impl PushClipPayload {
    /// A plain rect clip: zero corners select the scissor path.
    pub(crate) const fn rect(rect: Rect) -> Self {
        Self {
            rect,
            corners: Corners::ZERO,
        }
    }
}
