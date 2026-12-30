//! [`Given`]: a layout of any type with its list, as core runs it.

use crate::panels::kept_data::sealed::KeptWords;
use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::own_size::OwnSize;
use crate::panels::place_ctx::PlaceCtx;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use glam::Vec2;

/// A layout and the list it was given, each run in a work of its own from the pool.
pub(crate) struct Given<'t, L: Layout> {
    pub(crate) layout: &'t L,
    pub(crate) list: &'t L::List,
}

/// What a run of `L` works in and what it keeps, taken from the pool as one.
type RunMemory<L> = (<L as Layout>::Work, <L as Layout>::Kept);

impl<L: Layout> Given<'_, L> {
    /// [`Layout::measure`], its answer finite and with a floor within it.
    pub(crate) fn measure(
        &self,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured {
        let mut taken = children.works().take::<RunMemory<L>>();
        let (work, kept) = &mut *taken.work;
        kept.set_words(&[]);
        let measured = self.layout.measure(MeasureCtx {
            own,
            list: self.list,
            kept,
            work,
            children,
        });
        let words = kept.words();
        if !words.is_empty() {
            children.keep(words);
        }
        children.works().give_back(taken);
        let Measured { size, floor } = measured;
        assert!(
            Vec2::from(size).is_finite(),
            "a layout measured to {size:?}, not a finite size",
        );
        assert!(
            floor.w <= size.w,
            "a layout measured to {size:?}, narrower than its floor of {floor:?}",
        );
        assert!(
            floor.h <= size.h,
            "a layout measured to {size:?}, lower than its floor of {floor:?}",
        );
        measured
    }

    /// [`Layout::content_size`], finite.
    pub(crate) fn content_size(
        &self,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let mut taken = children.works().take::<RunMemory<L>>();
        let (work, kept) = &mut *taken.work;
        kept.set_words(&[]);
        let ctx = MeasureCtx {
            own,
            list: self.list,
            kept,
            work,
            children,
        };
        let answer = self.layout.content_size(ctx, axis, req);
        children.works().give_back(taken);
        let size = answer?;
        assert!(
            size.is_finite(),
            "a layout answers {size} for its {req:?} along {axis:?}, not a finite size",
        );
        Some(size)
    }

    /// [`Layout::place`]; `kept` is what the measure of the same widget left.
    pub(crate) fn place(
        &self,
        own: OwnSize<'_>,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        let mut taken = works.take::<RunMemory<L>>();
        let (work, data) = &mut *taken.work;
        data.set_words(kept);
        self.layout.place(PlaceCtx {
            own,
            list: self.list,
            kept: data,
            work,
            children,
        });
        works.give_back(taken);
    }
}
