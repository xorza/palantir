//! [`OverlayMarks`]: the debug marks a window's kept pixels carry.

use crate::diagnostics::DebugOverlayConfig;

/// The debug marks the last painted frames left in pixels a later frame may keep. No damage names
/// them, as they are no part of the scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverlayMarks {
    /// The target holds the last painted frame's damage outline.
    pub(super) outlined: bool,
    /// The pixels a partial frame kept since the last whole one were dimmed, in the backbuffer or
    /// in a retained target.
    pub(super) dimmed: bool,
}

impl OverlayMarks {
    /// Whether a mark `overlay` no longer asks for is still there; only a whole repaint wipes it.
    pub(crate) const fn outlives(self, overlay: DebugOverlayConfig) -> bool {
        (self.outlined && !overlay.damage_rect) || (self.dimmed && !overlay.dim_undamaged)
    }
}
