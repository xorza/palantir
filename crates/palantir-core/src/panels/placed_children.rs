//! [`PlacedChildren`]: what a layout that places the children of a widget reads and answers.

use crate::common::non_max::NonMaxU32;
use crate::panels::measured_children::ChildSettings;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::placed_child::PlacedChild;
use glam::BVec2;

/// The children of a widget as its [`Layout`](crate::widget::Layout) places them, in record order.
/// One that is [`Visibility::Collapsed`](crate::Visibility::Collapsed) is not among them.
#[derive(Debug)]
pub struct PlacedChildren<'a> {
    /// The size the widget got, less its padding.
    pub size: Size,
    /// The extent of the content of the viewport that
    /// [`Widget::place_by`](crate::widget::Widget::place_by) named, as
    /// [`Window::scroll_content`](crate::Window::scroll_content) reads it a frame later; `None`
    /// where it named none.
    pub content: Option<Size>,
    /// One for each child.
    pub(crate) rows: &'a mut [PlacedRow],
    /// What the nodes of the tree were set to, which the rows point into.
    pub(crate) layouts: &'a [LayoutCore],
    pub(crate) bounds: &'a [BoundsExtras],
    pub(crate) child_align: Align,
    /// The axes on which nothing gives way.
    pub(crate) rigid: BVec2,
}

/// A child as it is placed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedRow {
    /// Its place among the nodes of the tree.
    pub(crate) node_idx: u32,
    /// Its place among the bounds; `None` where it has the default ones.
    pub(crate) bounds_idx: Option<NonMaxU32>,
    pub(crate) measured: Measured,
    pub(crate) rect: Rect,
}

impl PlacedChildren<'_> {
    /// How many children there are to place.
    #[inline]
    pub const fn count(&self) -> usize {
        self.rows.len()
    }

    /// What child `idx` was set to.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn child(&self, idx: usize) -> LayoutChild {
        self.settings(idx).child()
    }

    /// What child `idx` measured to, margin included. Its floor is as wide as it is, as the text in
    /// it is shaped and gives no width back.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub const fn measured(&self, idx: usize) -> Measured {
        self.rows[idx].measured
    }

    /// Where child `idx` stands in `slot`, as palantir's own panels put one: a
    /// [`Sizing::FILL`](crate::Sizing::FILL) or stretched axis takes the slot and any other what it
    /// measured to, within the bounds of the child, aligned by its `align` and then the widget's
    /// `child_align`. In a slot too small the child gives way, not below its floor, and overflows
    /// at the far edge; a scroll that is not [`Sizing::fixed`](crate::Sizing::fixed) gives way to
    /// any slot, as it clips.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn fit(&self, idx: usize, slot: Rect) -> Rect {
        let ChildSettings { core, bounds } = self.settings(idx);
        PlacedChild {
            layout: core,
            bounds,
            measured: self.measured(idx),
            rigid: self.rigid,
        }
        .arrange_rect(self.child_align, slot)
    }

    /// Puts child `idx` at `rect`: its box, margin included, from the widget's corner inside the
    /// padding. A child put nowhere takes no room there.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`]. The frame panics on a rect that is not finite,
    /// and on a size under zero but for a negative margin that pulls the child out past its own.
    #[inline]
    #[track_caller]
    pub const fn place(&mut self, idx: usize, rect: Rect) {
        self.rows[idx].rect = rect;
    }

    #[inline]
    #[track_caller]
    fn settings(&self, idx: usize) -> ChildSettings<'_> {
        let row = &self.rows[idx];
        ChildSettings {
            core: &self.layouts[row.node_idx as usize],
            bounds: row
                .bounds_idx
                .map_or(&BoundsExtras::DEFAULT, |at| &self.bounds[at.idx()]),
        }
    }
}
