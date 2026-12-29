//! Which driver lays out a node's children, and its per-mode settings.

use crate::common::non_max::NonMaxU16;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::scroll_axes::ScrollAxes;

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayoutMode {
    Leaf,
    Stack(Axis),
    WrapStack(Axis),
    ZStack,
    Canvas,
    Grid(GridDefId),
    Scroll(ScrollAxes),
    Placed(PlacingId),
}

/// An index into `Tree::grid_defs`, whose rows are too large for the 16 bits `LayoutMode` packs.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridDefId(NonMaxU16);

impl GridDefId {
    pub(crate) const fn to_raw(self) -> u16 {
        NonMaxU16::to_raw(Some(self.0))
    }

    /// The inverse of [`Self::to_raw`]; `None` for 0, which no id packs to.
    pub(crate) const fn from_raw(raw: u16) -> Option<Self> {
        match NonMaxU16::from_raw(raw) {
            Some(idx) => Some(Self(idx)),
            None => None,
        }
    }

    /// # Panics
    ///
    /// Panics past [`NonMaxU16::LAST`], at the caller's site.
    #[track_caller]
    pub(crate) fn from_idx(idx: usize) -> Self {
        Self(NonMaxU16::from_idx(idx))
    }

    pub(crate) const fn idx(self) -> usize {
        self.0.idx()
    }
}

/// An index into [`Placings`](crate::scene::tree::placings::Placings), as [`GridDefId`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlacingId(NonMaxU16);

impl PlacingId {
    pub(crate) const fn to_raw(self) -> u16 {
        NonMaxU16::to_raw(Some(self.0))
    }

    /// The inverse of [`Self::to_raw`]; `None` for 0, which no id packs to.
    pub(crate) const fn from_raw(raw: u16) -> Option<Self> {
        match NonMaxU16::from_raw(raw) {
            Some(idx) => Some(Self(idx)),
            None => None,
        }
    }

    /// # Panics
    ///
    /// Panics past [`NonMaxU16::LAST`], at the caller's site.
    #[track_caller]
    pub(crate) fn from_idx(idx: usize) -> Self {
        Self(NonMaxU16::from_idx(idx))
    }

    pub(crate) const fn idx(self) -> usize {
        self.0.idx()
    }
}
