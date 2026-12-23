//! [`LoweredRing`]: the two bands of the keyboard-focus ring, lowered.

use crate::common::hash::Hasher;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::paint::border::Border;
use crate::shape::paint::lowered_border::LoweredBorder;

/// The keyboard-focus ring: `outer` at the node's edge and `inner` just inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LoweredRing {
    /// Its width insets `inner` also where its color paints nothing, a gap at the node's edge.
    pub(crate) outer: LoweredBorder,
    pub(crate) inner: LoweredBorder,
}

impl LoweredRing {
    /// No ring: the value every ring that paints nothing lowers to.
    pub(crate) const NONE: Self = Self {
        outer: LoweredBorder::NONE,
        inner: LoweredBorder::NONE,
    };

    /// The ring of two authored bands, [`Self::NONE`] when `outer` has no width.
    pub(crate) fn lower(outer: Border, inner: Border) -> Self {
        let ring = Self {
            outer: LoweredBorder {
                width: outer.width,
                ..LoweredBorder::lower(outer)
            },
            inner: LoweredBorder::lower(inner),
        };
        if is_invisible(outer.width) || ring.is_noop() {
            Self::NONE
        } else {
            ring
        }
    }

    #[inline]
    pub(crate) const fn is_noop(self) -> bool {
        self.outer.is_noop() && self.inner.is_noop()
    }

    #[inline]
    pub(crate) fn hash_into(self, h: &mut Hasher) {
        self.outer.hash_into(h);
        self.inner.hash_into(h);
    }
}
