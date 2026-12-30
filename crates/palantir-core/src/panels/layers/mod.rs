//! [`Layers`]: how a [`Widget::zstack`](crate::widget::Widget::zstack) puts its children.

use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::place_ctx::PlaceCtx;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use bytemuck::NoUninit;
use glam::Vec2;

/// Each child over the one before it, in all the room the panel has, which is as large as the
/// largest of them on each axis.
///
/// One that hugs offers its room too, not an unbounded one, so that a grid or a text in it wraps.
/// A `Fill` child measures to its content, so hugging it feeds nothing back.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub(crate) struct Layers;

impl Layers {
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
}

impl Layout for Layers {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let Measured { size, floor } = children.measure(idx, Room::ALL, Room::ALL);
            all.size = all.size.max(size);
            all.floor = all.floor.max(floor);
        }
        all
    }

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        Some(Self::largest(ctx.children, axis, req))
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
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
