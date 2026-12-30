//! [`Layers`]: how a [`Widget::zstack`](crate::widget::Widget::zstack) puts its children.

use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use bytemuck::{Pod, Zeroable};
use glam::Vec2;

/// Each child over the one before it, in all the room the panel has, which is as large as the
/// largest of them on each axis.
///
/// One that hugs offers its room too, not an unbounded one, so that a grid or a text in it wraps.
/// A `Fill` child measures to its content, so hugging it feeds nothing back.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Layers;

impl Layout for Layers {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let Measured { size, floor } = children.measure(idx, Room::ALL, Room::ALL);
            all.size = all.size.max(size);
            all.floor = all.floor.max(floor);
        }
        all
    }

    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let mut size = 0.0_f32;
        for idx in 0..children.count() {
            size = size.max(match req {
                LenReq::MinContent => children.min_content(idx, axis),
                LenReq::MaxContent => children.max_content(idx, axis),
            });
        }
        Some(size)
    }

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let slot = Rect {
            min: Vec2::ZERO,
            size: children.size,
        };
        for idx in 0..children.count() {
            children.place(idx, children.fit(idx, slot));
        }
    }
}

#[cfg(test)]
mod tests;
