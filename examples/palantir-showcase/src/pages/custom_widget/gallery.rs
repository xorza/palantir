//! [`Gallery`]: a panel that fills each row with pictures, as tall as that takes.

use bytemuck::{NoUninit, Pod, Zeroable};
use palantir::widget::{Layout, MeasureCtx, Measured, PlaceCtx};
use palantir::{Axis, Rect, Size};

/// Rows of pictures, each row as tall as makes it fill the width. Its list holds the width of each
/// picture over its height.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub(crate) struct Gallery {
    /// The tallest a row gets, as a last one that does not fill the width.
    pub(crate) row_height: f32,
    pub(crate) gap: f32,
}

/// A row as the measure broke it, for the place to size again in the width the panel got.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Row {
    /// The picture after its last.
    end: u32,
    /// Its pictures' widths over their heights, added up: its width at a height of 1.
    aspect: f32,
}

impl Gallery {
    fn gaps(self, pictures: usize) -> f32 {
        self.gap * (pictures - 1) as f32
    }

    /// The height at which so many pictures, side by side `aspect` wide at a height of 1, fill
    /// `width`.
    fn filling_height(self, width: f32, pictures: usize, aspect: f32) -> f32 {
        (width - self.gaps(pictures)).max(0.0) / aspect
    }
}

impl Layout for Gallery {
    type List = [f32];
    type Kept = Vec<Row>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let width = children.offer(Axis::X);
        let mut size = Size::ZERO;
        let (mut start, mut aspect) = (0, 0.0);
        for end in 1..=children.count() {
            aspect += aspects[end - 1];
            let filling = self.filling_height(width, end - start, aspect);
            if filling > self.row_height && end < children.count() {
                continue;
            }
            // Only a full row has a height, so its pictures are measured now, not as they come.
            let height = filling.min(self.row_height);
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                children.measure(idx, height * picture, height);
            }
            let above = if rows.is_empty() { 0.0 } else { self.gap };
            size.w = size.w.max(height * aspect + self.gaps(end - start));
            size.h += above + height;
            rows.push(Row {
                end: u32::try_from(end).expect("a gallery holds fewer pictures than that"),
                aspect,
            });
            (start, aspect) = (end, 0.0);
        }
        size.into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let (mut start, mut top) = (0, 0.0);
        for row in rows {
            let end = row.end as usize;
            let height = self
                .filling_height(size.w, end - start, row.aspect)
                .min(self.row_height);
            let mut left = 0.0;
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                let width = height * picture;
                children.place(idx, Rect::new(left, top, width, height));
                left += width + self.gap;
            }
            top += height + self.gap;
            start = end;
        }
    }
}
