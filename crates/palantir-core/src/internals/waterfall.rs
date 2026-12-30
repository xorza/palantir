//! [`Waterfall`]: the panel of an app's own that tests lay out and a bench times.

use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::place_ctx::PlaceCtx;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::measured::Measured;
use bytemuck::NoUninit;

/// Equal columns with `gap` around each; a child goes under the column that ends first.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub struct Waterfall {
    pub columns: u32,
    pub gap: f32,
}

impl Waterfall {
    fn gaps(self) -> f32 {
        self.gap * (self.columns - 1) as f32
    }

    fn column(self, width: f32) -> f32 {
        (width - self.gaps()) / self.columns as f32
    }

    /// Takes `height` in the column that ends first: which one, and where it starts there.
    fn take(self, ends: &mut [f32], height: f32) -> (usize, f32) {
        let mut at = 0;
        for idx in 1..ends.len() {
            if ends[idx] < ends[at] {
                at = idx;
            }
        }
        let y = ends[at];
        ends[at] += height + self.gap;
        (at, y)
    }
}

impl Layout for Waterfall {
    type List = ();
    type Kept = ();
    type Work = Vec<f32>;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            work: ends,
            children,
            ..
        } = ctx;
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
        let column = self.column(children.offer(Axis::X));
        let (mut widest, mut bottom) = (0.0_f32, 0.0_f32);
        for idx in 0..children.count() {
            let child = children.measure(idx, column, f32::INFINITY).size;
            let (_, y) = self.take(ends, child.h);
            widest = widest.max(child.w);
            bottom = bottom.max(y + child.h);
        }
        Size::new(widest * self.columns as f32 + self.gaps(), bottom).into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            work: ends,
            children,
            ..
        } = ctx;
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
        let column = self.column(size.w);
        for idx in 0..children.count() {
            let height = children.measured(idx).size.h;
            let (at, y) = self.take(ends, height);
            let slot = Rect::new(at as f32 * (column + self.gap), y, column, height);
            children.place(idx, children.fit(idx, slot, Align::default()));
        }
    }
}
