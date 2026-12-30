//! [`RunLayout`]: a layout of any type, as core runs it.

use crate::panels::kept_data::sealed::KeptWords;
use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::place_ctx::PlaceCtx;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use glam::Vec2;

/// A layout with its list, each run in a work of its own from the pool: what an app gave a widget
/// and what palantir's panels are run by alike.
pub(crate) trait RunLayout {
    /// [`Layout::measure`], its answer finite and with a floor within it.
    fn run_measure(&self, children: &mut MeasuredChildren<'_>) -> Measured;
    /// [`Layout::content_size`], finite.
    fn run_content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32>;
    /// [`Layout::place`]; `kept` is what the measure of the same widget left.
    fn run_place(&self, works: &mut WorkPool, kept: &[u32], children: &mut PlacedChildren<'_>);
}

/// A layout and the list it was given.
pub(crate) struct Given<'t, L: Layout> {
    pub(crate) layout: &'t L,
    pub(crate) list: &'t L::List,
}

impl<L: Layout> RunLayout for Given<'_, L> {
    fn run_measure(&self, children: &mut MeasuredChildren<'_>) -> Measured {
        let mut taken = children.works().take::<L::Work>();
        let mut kept = children.works().take::<L::Kept>();
        kept.work.set_words(&[]);
        let measured = self.layout.measure(MeasureCtx {
            list: self.list,
            kept: &mut *kept.work,
            work: &mut *taken.work,
            children,
        });
        let words = kept.work.words();
        if !words.is_empty() {
            children.keep(words);
        }
        children.works().give_back(kept);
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

    fn run_content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let mut taken = children.works().take::<L::Work>();
        let mut kept = children.works().take::<L::Kept>();
        kept.work.set_words(&[]);
        let ctx = MeasureCtx {
            list: self.list,
            kept: &mut *kept.work,
            work: &mut *taken.work,
            children,
        };
        let answer = self.layout.content_size(ctx, axis, req);
        children.works().give_back(kept);
        children.works().give_back(taken);
        let size = answer?;
        assert!(
            size.is_finite(),
            "a layout answers {size} for its {req:?} along {axis:?}, not a finite size",
        );
        Some(size)
    }

    fn run_place(&self, works: &mut WorkPool, kept: &[u32], children: &mut PlacedChildren<'_>) {
        let mut taken = works.take::<L::Work>();
        let mut data = works.take::<L::Kept>();
        data.work.set_words(kept);
        self.layout.place(PlaceCtx {
            list: self.list,
            kept: &*data.work,
            work: &mut *taken.work,
            children,
        });
        works.give_back(data);
        works.give_back(taken);
    }
}
