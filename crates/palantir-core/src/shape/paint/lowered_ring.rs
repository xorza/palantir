//! [`LoweredRing`]: the two bands of the keyboard-focus ring, lowered.

use crate::common::hash::Hasher;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::paint::border::Border;
use crate::shape::paint::lowered_border::LoweredBorder;

/// The keyboard-focus ring: `outer` at the node's edge and `inner` just inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoweredRing {
    /// Its width insets `inner` also where its color paints nothing, a gap at the node's edge.
    pub outer: LoweredBorder,
    pub inner: LoweredBorder,
}

impl LoweredRing {
    /// The ring of two authored bands; `None` when `outer` has no width or neither paints.
    pub fn lower(outer: Border, inner: Border) -> Option<Self> {
        let ring = Self {
            outer: LoweredBorder {
                width: outer.width,
                ..LoweredBorder::lower(outer)
            },
            inner: LoweredBorder::lower(inner),
        };
        let paints = !(ring.outer.is_noop() && ring.inner.is_noop());
        (!is_invisible(outer.width) && paints).then_some(ring)
    }

    #[inline]
    pub(crate) fn hash_into(self, h: &mut Hasher) {
        self.outer.hash_into(h);
        self.inner.hash_into(h);
    }
}
