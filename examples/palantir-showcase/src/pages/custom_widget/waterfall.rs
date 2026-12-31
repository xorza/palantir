//! [`Waterfall`]: a panel that puts each child under the column that ends first.

use bytemuck::NoUninit;
use palantir::widget::{Layout, MeasureCtx, Measured, PlaceCtx, Room};
use palantir::{Align, Axis, Rect, Size};

/// Columns of one width; each child goes under the column that ends first.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub(crate) struct Waterfall {
    pub(crate) columns: u32,
    pub(crate) gap: f32,
}

impl Waterfall {
    fn gaps(self) -> f32 {
        self.gap * (self.columns - 1) as f32
    }

    fn column_width(self, width: f32) -> f32 {
        (width - self.gaps()) / self.columns as f32
    }

    /// Every column empty, whatever an earlier run left.
    fn restart(self, ends: &mut Vec<f32>) {
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
    }

    /// Where a child of `height` goes: its column, and how far down that one ends so far.
    fn next(self, ends: &mut [f32], height: f32) -> (usize, f32) {
        let mut first = 0;
        for (column, end) in ends.iter().enumerate() {
            if *end < ends[first] {
                first = column;
            }
        }
        let top = ends[first];
        ends[first] += height + self.gap;
        (first, top)
    }
}

impl Layout for Waterfall {
    type List = ();
    type Kept = ();
    /// How far down each column ends.
    type Work = Vec<f32>;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let column = self.column_width(children.offer(Axis::X));
        let (mut widest, mut height) = (0.0_f32, 0.0_f32);
        for idx in 0..children.count() {
            let child = children.measure(idx, column, Room::ALL).size;
            let (_, top) = self.next(ends, child.h);
            widest = widest.max(child.w);
            height = height.max(top + child.h);
        }
        // Not the offer, which has no bound where a parent asks what the panel would like.
        Size::new(widest * self.columns as f32 + self.gaps(), height).into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let width = self.column_width(size.w);
        for idx in 0..children.count() {
            let height = children.measured(idx).size.h;
            let (column, top) = self.next(ends, height);
            let left = column as f32 * (width + self.gap);
            let slot = Rect::new(left, top, width, height);
            children.place(idx, children.fit(idx, slot, Align::default()));
        }
    }
}
