//! [`Layers`]: each child over the one before it.

use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use glam::Vec2;

/// Each child over the one before it, in all the room the widget has, which is as large as the
/// largest of them on each axis.
///
/// One that hugs offers its room too, not an unbounded one, so that a grid or a text in it wraps.
/// A `Fill` child measures to its content, so hugging it feeds nothing back.
///
/// Core runs it for itself, under a window, a [frame](crate::widget::Widget::split_frame) and an
/// overlay, so it is no [`Layout`](crate::widget::Layout) and nothing is stored for it.
#[derive(Clone, Copy, Debug, Default)]
#[must_use = "a layout does nothing until a widget records by it"]
pub struct Layers {
    pub(crate) child_align: Align,
}

impl Layers {
    /// With each child in the corner, but for one that aligns itself.
    pub const fn new() -> Self {
        Self {
            child_align: Align::new(HAlign::Auto, VAlign::Auto),
        }
    }

    /// Where a child stands on an axis its own [`align`](crate::Configure::align) leaves `Auto`: an
    /// [`Align`] for both, or an [`HAlign`] or a [`VAlign`] for one.
    pub fn child_align(self, align: impl Into<Align>) -> Self {
        Self {
            child_align: align.into(),
        }
    }

    pub(crate) fn measure(children: &mut MeasuredChildren<'_>) -> Measured {
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let Measured { size, floor } = children.measure(idx, Room::ALL, Room::ALL);
            all.size = all.size.max(size);
            all.floor = all.floor.max(floor);
        }
        all
    }

    /// What the largest child takes along `axis`: the content size of any panel whose children
    /// share that axis.
    pub(crate) fn largest(children: &mut MeasuredChildren<'_>, axis: Axis, req: LenReq) -> f32 {
        let mut size = 0.0_f32;
        for idx in 0..children.count() {
            size = size.max(match req {
                LenReq::MinContent => children.min_content(idx, axis),
                LenReq::MaxContent => children.max_content(idx, axis),
            });
        }
        size
    }

    pub(crate) fn place(self, size: Size, children: &mut PlacedChildren<'_>) {
        let slot = Rect {
            min: Vec2::ZERO,
            size,
        };
        for idx in 0..children.count() {
            children.place(idx, children.fit(idx, slot, self.child_align));
        }
    }
}

#[cfg(test)]
mod tests;
