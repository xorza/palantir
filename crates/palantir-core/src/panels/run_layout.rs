//! [`RunLayout`]: a layout of any type, as core runs it.

use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use glam::Vec2;

/// A [`Layout`] with its type left out, each run in a work of its own from the pool: what an app
/// gave a widget and what palantir's panels are run by alike.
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
    fn run_place(&self, works: &mut WorkPool, children: &mut PlacedChildren<'_>);
}

impl<L: Layout> RunLayout for L {
    fn run_measure(&self, children: &mut MeasuredChildren<'_>) -> Measured {
        let mut taken = children.works().take::<L::Work>();
        let measured = self.measure(&mut taken.work, children);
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
        let size = self.content_size(children, axis, req)?;
        assert!(
            size.is_finite(),
            "a layout answers {size} for its {req:?} along {axis:?}, not a finite size",
        );
        Some(size)
    }

    fn run_place(&self, works: &mut WorkPool, children: &mut PlacedChildren<'_>) {
        let mut taken = works.take::<L::Work>();
        self.place(&mut taken.work, children);
        works.give_back(taken);
    }
}
