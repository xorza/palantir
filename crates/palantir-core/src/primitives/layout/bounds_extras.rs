//! The per-node column of size bounds, Tab order and what the parent gave the node.

use crate::common::content_hash::ContentHash;
use crate::common::non_max::NonMaxU32;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::float_hash::FloatHash;
use std::hash;
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundsExtras {
    /// The row of [`ChildData`](crate::panels::child_data::ChildData) the parent recorded the node
    /// with.
    pub(crate) child_data: Option<NonMaxU32>,
    pub min_size: Size,
    pub max_size: Size,
    /// The Tab order key; see [`Configure::tab_idx`](crate::Configure::tab_idx).
    pub tab_idx: i16,
}

impl BoundsExtras {
    /// Feed what measure and arrange read, the bounds under visual canonicalization, so a sub-`EPS`
    /// one hashes as zero, and the hash of the [child data](Self::child_data), whose row is an
    /// index of one frame. The Tab key moves no rect, so it is left out. Not `Hash`, which is the
    /// `hash_eq` half of `PartialEq`.
    #[inline]
    pub(crate) fn hash_layout<H: hash::Hasher>(&self, child_data: Option<ContentHash>, h: &mut H) {
        child_data.hash(h);
        self.min_size.hash_visual(h);
        self.max_size.hash_visual(h);
    }

    pub(crate) const DEFAULT: Self = Self {
        child_data: None,
        min_size: Size::ZERO,
        max_size: Size::INF,
        tab_idx: 0,
    };

    /// Whether measure and arrange read nothing but defaults here; the Tab key is not theirs.
    #[inline]
    pub(crate) fn is_layout_default(&self) -> bool {
        self.child_data.is_none()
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
