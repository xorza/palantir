//! [`Canvas`]: how a [`Widget::canvas`](crate::widget::Widget::canvas) puts its children.

use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::primitives::layout::sizing::SizeSpec;
use bytemuck::{Pod, Zeroable};
use glam::{BVec2, UVec2};

/// Each child at the position it was set to, whatever its `align`, in the room past it.
///
/// An axis that hugs reaches as far as its children do. A child at a position under zero stands
/// outside the canvas, which starts at zero; a scroll reaches it.
///
/// Any other axis takes what its largest child does, no further than its offer, as WPF's
/// `Canvas.MeasureOverride` asks for nothing: no child widens the canvas or moves what stands
/// beside it. Refused: a canvas that keeps its content's width and gives way at arrange alone, as
/// the row beside it measures that width. It has no floor, so a larger child overflows it, as in
/// CSS scroll containers and WPF's: a floor would rise through every `Fill` parent and push a
/// window's layout past the window.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Canvas {
    /// 1 for an axis that hugs, as no `bool` is `Pod`.
    hugs: UVec2,
}

impl Canvas {
    /// The layout of a canvas sized by `size`.
    pub(crate) fn new(size: SizeSpec) -> Self {
        Self {
            hugs: size.hug_mask().into(),
        }
    }

    fn hugs(self) -> BVec2 {
        self.hugs.cmpne(UVec2::ZERO)
    }
}

impl Layout for Canvas {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let hugs = self.hugs();
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let pos = children.child(idx).pos;
            let child = children.measure(idx, Room::AllBut(pos.x), Room::AllBut(pos.y));
            let reach = |size: Size| Size::new(pos.x + size.w, pos.y + size.h).select(hugs, size);
            all.size = all.size.max(reach(child.size));
            all.floor = all.floor.max(reach(child.floor));
        }
        let Size { mut w, mut h } = all.size;
        if !hugs.x && !children.fits(Axis::X, w) {
            w = children.offer(Axis::X);
        }
        if !hugs.y && !children.fits(Axis::Y, h) {
            h = children.offer(Axis::Y);
        }
        Measured {
            size: Size::new(w, h),
            floor: all.floor.select(hugs, Size::ZERO),
        }
    }

    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let hugs = self.hugs().test(usize::from(axis.bit()));
        if !hugs && req == LenReq::MinContent {
            return Some(0.0);
        }
        let mut size = 0.0_f32;
        for idx in 0..children.count() {
            let child = match req {
                LenReq::MinContent => children.min_content(idx, axis),
                LenReq::MaxContent => children.max_content(idx, axis),
            };
            let past = if hugs {
                axis.main_v(children.child(idx).pos)
            } else {
                0.0
            };
            size = size.max(past + child);
        }
        Some(size)
    }

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let hugs = self.hugs();
        let Size { w, h } = children.size;
        for idx in 0..children.count() {
            let child = children.child(idx);
            let measured = children.measured(idx).size;
            let room = Size::new(w - child.pos.x, h - child.pos.y);
            let fills = BVec2::new(
                child.size.w().fill_weight().is_some(),
                child.size.h().fill_weight().is_some(),
            );
            // `fit` stretches a child with that align to its slot, so only one that fills gets
            // more than it measured to.
            let bounded = room.select(fills, room.min(measured));
            let slot = Rect {
                min: child.pos,
                size: measured.select(hugs, bounded),
            };
            let size = children.fit(idx, slot).size;
            let min = child.pos;
            children.place(idx, Rect { min, size });
        }
    }
}

#[cfg(test)]
mod tests;
