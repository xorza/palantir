//! The per-node column of size bounds and Tab order.

use crate::primitives::geometry::size::Size;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundsExtras {
    pub min_size: Size,
    pub max_size: Size,
    /// The Tab order key; see [`Configure::tab_idx`](crate::Configure::tab_idx).
    pub tab_idx: i16,
}

impl BoundsExtras {
    pub(crate) const DEFAULT: Self = Self {
        min_size: Size::ZERO,
        max_size: Size::INF,
        tab_idx: 0,
    };

    /// Whether measure and arrange read nothing but defaults here; the Tab key is not theirs.
    #[inline]
    pub(crate) fn is_layout_default(&self) -> bool {
        self.min_size.is_approx_zero() && self.max_size == Self::DEFAULT.max_size
    }

    #[inline]
    pub(crate) fn is_default(&self) -> bool {
        self.is_layout_default() && self.tab_idx == 0
    }
}

impl Default for BoundsExtras {
    fn default() -> Self {
        Self::DEFAULT
    }
}
