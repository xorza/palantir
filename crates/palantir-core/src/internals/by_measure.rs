//! [`ByMeasure`]: a layout to hold the content sizes of another to.

use crate::panels::layout::Layout;
use crate::panels::layout_with::LayoutWith;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::place_ctx::PlaceCtx;
use crate::primitives::layout::measured::Measured;
use bytemuck::NoUninit;

/// `L` with its content sizes left to its measure.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, NoUninit)]
pub struct ByMeasure<L>(pub L);

impl<L: Layout> ByMeasure<L> {
    /// The layout of `with` by its measure, and its list.
    pub fn over<I>(with: LayoutWith<L, I>) -> LayoutWith<Self, I> {
        LayoutWith::new(Self(with.layout), with.list)
    }
}

impl<L: Layout> Layout for ByMeasure<L> {
    type List = L::List;
    type Kept = L::Kept;
    type Work = L::Work;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            own,
            list,
            kept,
            work,
            children,
        } = ctx;
        self.0.measure(MeasureCtx {
            own,
            list,
            kept,
            work,
            children,
        })
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            own,
            size,
            content,
            list,
            kept,
            work,
            children,
        } = ctx;
        self.0.place(PlaceCtx {
            own,
            size,
            content,
            list,
            kept,
            work,
            children,
        });
    }
}
