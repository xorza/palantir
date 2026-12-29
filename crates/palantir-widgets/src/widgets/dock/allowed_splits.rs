//! Which splits a dock offers.

use std::fmt;
use std::ops::BitOr;

use crate::widgets::dock::split_side::SplitSide;
use palantir_core::Axis;

/// The splits a [`DockView`](crate::DockView) offers during a tab drag; a refused
/// one degrades to a join. `ALL` offers both, and `NONE` lets a dragged tab only join a strip.
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AllowedSplits(u8);

impl AllowedSplits {
    /// Side-by-side splits.
    pub const ROW: Self = Self(1 << 0);
    /// Stacking splits.
    pub const COL: Self = Self(1 << 1);
    /// No split. Also the `Default`.
    pub const NONE: Self = Self(0);
    /// Every split.
    pub const ALL: Self = Self(Self::ROW.0 | Self::COL.0);

    /// True while no split is set.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Every split in `other` is set here.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// At least one split in `other` is set here.
    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// The splits in either set.
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The splits here that `other` does not have.
    #[inline]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Add every split in `other`.
    #[inline]
    pub const fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    /// Drop every split in `other`.
    #[inline]
    pub const fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }

    /// Add or drop every split in `other`, per `on`.
    #[inline]
    pub const fn set(&mut self, other: Self, on: bool) {
        if on {
            self.insert(other);
        } else {
            self.remove(other);
        }
    }

    pub(crate) const fn allows(self, side: SplitSide) -> bool {
        self.contains(match side.axis() {
            Axis::X => Self::ROW,
            Axis::Y => Self::COL,
        })
    }
}

impl BitOr for AllowedSplits {
    type Output = Self;

    #[inline]
    fn bitor(self, other: Self) -> Self {
        self.union(other)
    }
}

impl fmt::Debug for AllowedSplits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match *self {
            Self::NONE => "AllowedSplits(empty)",
            Self::ROW => "AllowedSplits(ROW)",
            Self::COL => "AllowedSplits(COL)",
            _ => "AllowedSplits(ROW | COL)",
        })
    }
}
