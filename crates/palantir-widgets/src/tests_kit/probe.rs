//! [`Probe`]: what a node asks of its parent, read off the rects of two marks beside it.

use bytemuck::NoUninit;
use glam::Vec2;
use palantir_core::widget::{Layout, MeasureCtx, Measured, PlaceCtx, Room};
use palantir_core::{Axis, Rect, Size, Spacing};

/// Lays its first child out as if it were not there, and puts two marks at its own start: the
/// second child as large as the first measured to, and the third as wide as the least the first
/// takes and as high as the most, both along X.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub(crate) struct Probe;

impl Layout for Probe {
    type List = ();
    type Kept = Vec<f32>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let margin = ctx.children.child(0).margin;
        assert_eq!(margin, Spacing::ZERO, "a probed node has no margin");
        let least = ctx.children.min_content(0, Axis::X);
        let most = ctx.children.max_content(0, Axis::X);
        ctx.kept.extend([least, most]);
        ctx.children.measure(0, Room::ALL, Room::ALL)
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let at_start = |size| Rect {
            min: Vec2::ZERO,
            size,
        };
        let [least, most] = ctx.kept[..] else {
            panic!("a probe keeps two lengths, not {:?}", ctx.kept);
        };
        let measured = ctx.children.measured(0).size;
        ctx.children.place(0, at_start(ctx.size));
        ctx.children.place(1, at_start(measured));
        ctx.children.place(2, at_start(Size::new(least, most)));
    }
}
