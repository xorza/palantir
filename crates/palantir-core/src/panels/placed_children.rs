//! [`PlacedChildren`]: what a layout that places the children of a widget reads and answers.

use crate::panels::child_settings::{ChildAt, ChildSettings, SettingsTables};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::placed_child::PlacedChild;
use bytemuck::{CheckedBitPattern, NoUninit};
use glam::BVec2;

/// The children of a widget as its [`Layout`](crate::widget::Layout) places them, in record order.
/// One that is [`Visibility::Collapsed`](crate::Visibility::Collapsed) is not among them.
#[derive(Debug)]
pub struct PlacedChildren<'a> {
    /// The size the widget got, less its padding. On an axis it [pans](crate::Configure::pans),
    /// the size its content measured to where that is more.
    pub size: Size,
    /// The extent of the content of the viewport the layout stands
    /// [beside](crate::widget::Layout::beside), as
    /// [`Window::scroll_content`](crate::Window::scroll_content) reads it a frame later; `None`
    /// where it stands beside none.
    pub content: Option<Size>,
    /// One for each child.
    pub(crate) child_rows: &'a mut [PlacedRow],
    pub(crate) tables: SettingsTables<'a>,
    /// How [`Self::fit`] aligns a child that aligns itself nowhere: the widget's
    /// [`child_align`](crate::Configure::child_align). A layout with a way of its own sets it on
    /// the axes left `Auto`, as a grid stretches its cells.
    pub child_align: Align,
    /// The axes on which nothing gives way.
    pub(crate) rigid: BVec2,
}

/// A child as it is placed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedRow {
    pub(crate) child_at: ChildAt,
    pub(crate) measured: Measured,
    /// `None` until the layout puts it.
    pub(crate) rect: Option<Rect>,
}

impl PlacedChildren<'_> {
    /// How many children there are to place.
    #[inline]
    pub const fn count(&self) -> usize {
        self.child_rows.len()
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

    /// What the panel of child `idx` recorded it with, by
    /// [`Recording::with_child_data`](crate::Recording::with_child_data); `None` where it gave no
    /// `T`.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn data<T: NoUninit + CheckedBitPattern>(&self, idx: usize) -> Option<T> {
        self.tables.child_data(self.child_rows[idx].child_at)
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
        self.child_rows[idx].measured
    }

    /// Where child `idx` stands in `slot`, as palantir's own panels put one: a
    /// [`Sizing::FILL`](crate::Sizing::FILL) or stretched axis takes the slot and any other what it
    /// measured to, within the bounds of the child, aligned by its `align` and then by
    /// [`Self::child_align`]. In a slot too small the child gives way, not below its floor, and
    /// overflows at the far edge; a scroll that is not [`Sizing::fixed`](crate::Sizing::fixed) gives
    /// way to any slot, as it clips.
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
    /// padding. A child put nowhere is gone with all in it, as one that is
    /// [`Visibility::Collapsed`](crate::Visibility::Collapsed): it has no size, paints nothing and
    /// takes no input.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`]. The frame panics on a rect that is not finite,
    /// and on a size under zero but for a negative margin that pulls the child out past its own.
    #[inline]
    #[track_caller]
    pub const fn place(&mut self, idx: usize, rect: Rect) {
        self.child_rows[idx].rect = Some(rect);
    }

    #[inline]
    #[track_caller]
    fn settings(&self, idx: usize) -> ChildSettings<'_> {
        self.tables.settings(self.child_rows[idx].child_at)
    }
}
