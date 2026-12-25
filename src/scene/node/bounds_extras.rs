//! The per-node placement column: explicit position, cell, size bounds and Tab order.

use crate::primitives::geometry::size::Size;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::FloatHash;
use glam::Vec2;
use std::hash;
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoundsExtras {
    pub(crate) pos: Vec2,
    pub(crate) grid: GridCell,
    pub(crate) min_size: Size,
    pub(crate) max_size: Size,
    /// The Tab order key; see [`Configure::tab_idx`](crate::Configure::tab_idx).
    pub(crate) tab_idx: i16,
}

impl BoundsExtras {
    /// Feed what measure and arrange read, the placement, under visual canonicalization, so a
    /// sub-`EPS` position or size bound hashes as zero. The Tab key moves no rect, so it is left
    /// out. Not `Hash`, which is the `hash_eq` half of `PartialEq`.
    #[inline]
    pub(crate) fn hash_layout<H: hash::Hasher>(&self, h: &mut H) {
        self.pos.hash_visual(h);
        self.grid.hash(h);
        self.min_size.hash_visual(h);
        self.max_size.hash_visual(h);
    }

    pub(crate) const DEFAULT: Self = Self {
        pos: Vec2::ZERO,
        grid: GridCell::at(0, 0),
        min_size: Size::ZERO,
        max_size: Size::INF,
        tab_idx: 0,
    };

    /// Whether measure and arrange read nothing but defaults here; the Tab key is not theirs.
    #[inline]
    pub(crate) fn is_layout_default(&self) -> bool {
        domain::is_approx_zero(self.pos.x)
            && domain::is_approx_zero(self.pos.y)
            && self.grid == Self::DEFAULT.grid
            && self.min_size.is_approx_zero()
            && self.max_size == Self::DEFAULT.max_size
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
