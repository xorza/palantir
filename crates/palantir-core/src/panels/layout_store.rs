//! [`LayoutStore`]: the layouts of one type a plane was given, run with the type left out.

use std::any::Any;

use crate::common::span::Span;
use crate::common::type_slots;
use crate::panels::kept_data::sealed::KeptWords as _;
use crate::panels::layout::Layout;
use crate::panels::layout_list::sealed::StoredList;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::own_size::OwnSize;
use crate::panels::place_ctx::{PlaceCtx, PlaceRoom};
use crate::panels::placed_children::PlacedChildren;
use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use glam::Vec2;

/// The layouts of one type, and the entries of all their lists in one run.
pub(crate) struct LayoutsOf<L: Layout> {
    pub(crate) layouts: Vec<ListedLayout<L>>,
    pub(crate) entries: Vec<EntryOf<L>>,
}

/// A layout and where its list stands in [`LayoutsOf::entries`].
pub(crate) struct ListedLayout<L> {
    pub(crate) layout: L,
    pub(crate) list: Span,
}

/// An entry of the list `L` reads.
pub(crate) type EntryOf<L> = <<L as Layout>::List as StoredList>::Entry;

impl<L: Layout> LayoutsOf<L> {
    /// The layout at `idx` and its list.
    fn listed(&self, idx: usize) -> (&L, &L::List) {
        let ListedLayout { layout, list } = &self.layouts[idx];
        (layout, L::List::of(&self.entries[list.range()]))
    }
}

impl<L: Layout> Default for LayoutsOf<L> {
    fn default() -> Self {
        Self {
            layouts: Vec::new(),
            entries: Vec::new(),
        }
    }
}

/// What a run of `L` works in and what it keeps, taken from the pool as one.
type RunMemory<L> = (<L as Layout>::Work, <L as Layout>::Kept);

/// [`LayoutsOf`] with its type left out: each runs the layout at `idx`, in a work of its own from
/// the pool.
pub(crate) trait LayoutStore: Any {
    fn clear(&mut self);

    /// [`Layout::measure`], its answer finite and with a floor within it.
    fn measure(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured;

    /// [`Layout::content_size`], finite.
    fn content_size(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32>;

    /// [`Layout::place`]; `kept` is what the measure of the same widget left.
    fn place(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        room: PlaceRoom,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    );
}

type_slots::upcasts!(dyn LayoutStore);

impl<L: Layout> LayoutStore for LayoutsOf<L> {
    fn clear(&mut self) {
        self.layouts.clear();
        self.entries.clear();
    }

    fn measure(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured {
        let (layout, list) = self.listed(idx);
        let mut taken = children.works().take::<RunMemory<L>>();
        let (work, kept) = &mut *taken.work;
        kept.set_words(&[]);
        let measured = layout.measure(MeasureCtx {
            own,
            list,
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

    fn content_size(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let (layout, list) = self.listed(idx);
        let mut taken = children.works().take::<RunMemory<L>>();
        let (work, kept) = &mut *taken.work;
        kept.set_words(&[]);
        let ctx = MeasureCtx {
            own,
            list,
            kept,
            work,
            children,
        };
        let answer = layout.content_size(ctx, axis, req);
        children.works().give_back(taken);
        let size = answer?;
        assert!(
            size.is_finite(),
            "a layout answers {size} for its {req:?} along {axis:?}, not a finite size",
        );
        Some(size)
    }

    fn place(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        room: PlaceRoom,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        let (layout, list) = self.listed(idx);
        let mut taken = works.take::<RunMemory<L>>();
        let (work, data) = &mut *taken.work;
        data.set_words(kept);
        let PlaceRoom { size, content } = room;
        layout.place(PlaceCtx {
            own,
            size,
            content,
            list,
            kept: data,
            work,
            children,
        });
        works.give_back(taken);
    }
}
