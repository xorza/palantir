//! What a partial frame's encode keeps.

use palantir_core::Rect;
use palantir_core::parts::DamageRegion;

/// The screen a partial frame encodes: its damage, and the footprints of the backdrops it repaints,
/// which the main pass repaints when such a backdrop captures.
#[derive(Clone, Copy, Debug)]
pub(super) struct CullRegion<'a> {
    pub(super) damage: &'a DamageRegion,
    pub(super) footprints: &'a [Rect],
}

impl CullRegion<'_> {
    pub(super) fn any_intersects(self, r: Rect) -> bool {
        self.damage.any_intersects(r) || self.footprints.iter().any(|f| f.intersects(r))
    }
}
