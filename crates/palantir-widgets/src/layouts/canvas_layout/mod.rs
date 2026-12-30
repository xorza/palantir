//! [`CanvasLayout`]: each child where it says.

use crate::axis;
use bytemuck::NoUninit;
use glam::{BVec2, Vec2};
use palantir_core::widget::{Layout, LenReq, MeasureCtx, Measured, PlaceCtx, Room};
use palantir_core::{Axis, Rect, Size, SizeSpec};

/// Each child at the position its panel
/// [records it with](palantir_core::Recording::with_child_data), a `Vec2` from the inner corner,
/// whatever its `align`, in the room past it; one with none stands at zero.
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
#[derive(Clone, Copy, Debug, NoUninit)]
pub struct CanvasLayout;

impl Layout for CanvasLayout {
    type List = ();
    type Kept = ();
    type Work = ();

    #[inline]
    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let hugs = hugging(ctx.own.size());
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let pos: Vec2 = children.data(idx).unwrap_or_default();
            let child = children.measure(idx, Room::AllBut(pos.x), Room::AllBut(pos.y));
            let reach = |size: Size| pick(hugs, Size::new(pos.x + size.w, pos.y + size.h), size);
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
            floor: pick(hugs, all.floor, Size::ZERO),
        }
    }

    #[inline]
    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        let children = ctx.children;
        let hugs = axis::main_sizing(axis, ctx.own.size()).is_hug();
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
                axis::main_v(axis, children.data(idx).unwrap_or_default())
            } else {
                0.0
            };
            size = size.max(past + child);
        }
        Some(size)
    }

    #[inline]
    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let hugs = hugging(ctx.own.size());
        let Size { w, h } = children.size;
        for idx in 0..children.count() {
            let child = children.child(idx);
            let pos: Vec2 = children.data(idx).unwrap_or_default();
            let measured = children.measured(idx).size;
            let room = Size::new(w - pos.x, h - pos.y);
            let fills = BVec2::new(
                child.size.w().fill_weight().is_some(),
                child.size.h().fill_weight().is_some(),
            );
            // `fit` stretches a child with that align to its slot, so only one that fills gets
            // more than it measured to.
            let bounded = pick(fills, room, room.min(measured));
            let slot = Rect {
                min: pos,
                size: pick(hugs, measured, bounded),
            };
            let size = children.fit(idx, slot).size;
            children.place(idx, Rect { min: pos, size });
        }
    }
}

/// The axes on which the canvas hugs.
const fn hugging(size: SizeSpec) -> BVec2 {
    BVec2::new(size.w().is_hug(), size.h().is_hug())
}

/// `on` along the axes of `mask`, `off` along the others.
const fn pick(mask: BVec2, on: Size, off: Size) -> Size {
    Size {
        w: if mask.x { on.w } else { off.w },
        h: if mask.y { on.h } else { off.h },
    }
}

#[cfg(test)]
mod tests;
