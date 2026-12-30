//! [`MeasuredChildren`]: what a layout that sizes a widget from its children asks of them.

use std::fmt::Debug;

use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;

/// The children of a widget as its [`Layout`](crate::widget::Layout) measures them, in record
/// order. One that is [`Visibility::Collapsed`](crate::Visibility::Collapsed) is not among them.
///
/// It notes what of the widget's room the layout read, so that a widget whose size moves in a way
/// that changes no answer keeps its measure.
#[derive(Debug)]
pub struct MeasuredChildren<'a> {
    children: &'a mut dyn MeasureChild,
    count: usize,
}

/// The children of one widget, each by its place among them, as the pass that measures them or the
/// one that asks for their content sizes answers. A trait object, as `panels` stands below both.
pub(crate) trait MeasureChild: Debug {
    fn settings(&self, idx: usize) -> ChildSettings<'_>;
    fn min_content(&mut self, idx: usize, axis: Axis) -> f32;
    fn max_content(&mut self, idx: usize, axis: Axis) -> f32;
    fn fits(&mut self, axis: Axis, need: f32) -> bool;
    fn offer(&mut self, axis: Axis) -> f32;
    /// Measures the child in the room `w` by `h`, or answers `None` where it was measured before.
    fn measure(&mut self, idx: usize, w: Room, h: Room) -> Option<Measured>;
    /// What the layouts work in, reached through here as the children hold the pass it is kept in.
    fn works(&mut self) -> &mut WorkPool;
}

/// Where the settings of a child are kept.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChildSettings<'a> {
    pub(crate) core: &'a LayoutCore,
    pub(crate) bounds: &'a BoundsExtras,
}

impl ChildSettings<'_> {
    #[inline]
    pub(crate) const fn child(self) -> LayoutChild {
        let Self { core, bounds } = self;
        LayoutChild {
            size: core.size,
            max_size: bounds.max_size,
            margin: core.margin,
            align: core.meta.align(),
            pos: bounds.pos,
            grid_cell: bounds.grid,
        }
    }
}

impl<'a> MeasuredChildren<'a> {
    pub(crate) fn new(children: &'a mut dyn MeasureChild, count: usize) -> Self {
        Self { children, count }
    }

    /// How many children there are to measure.
    pub const fn count(&self) -> usize {
        self.count
    }

    /// What child `idx` was set to.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[track_caller]
    #[inline]
    pub fn child(&self, idx: usize) -> LayoutChild {
        self.check_idx(idx);
        self.children.settings(idx).child()
    }

    /// The least child `idx` takes along `axis` without breaking, margin included: the longest word
    /// of a text.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[track_caller]
    pub fn min_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.check_idx(idx);
        self.children.min_content(idx, axis)
    }

    /// What child `idx` takes along `axis` with no bound, margin included: a text on one line.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[track_caller]
    pub fn max_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.check_idx(idx);
        self.children.max_content(idx, axis)
    }

    /// Whether `need`, logical px, fits in the room there is along `axis`.
    ///
    /// # Panics
    ///
    /// Panics on a `need` of NaN.
    #[track_caller]
    pub fn fits(&mut self, axis: Axis, need: f32) -> bool {
        assert!(!need.is_nan(), "a layout asks whether NaN fits");
        self.children.fits(axis, need)
    }

    /// The room there is along `axis`, logical px, less the widget's padding; infinite where
    /// nothing bounds it. A layout that reads it is measured again at each step of a resize, which
    /// [`Room::AllBut`] and [`Self::fits`] spare it.
    pub fn offer(&mut self, axis: Axis) -> f32 {
        self.children.offer(axis)
    }

    /// Measures child `idx` in the room `w` by `h`, margin included: a number for that much, or a
    /// [`Room`]. Text breaks its lines in the width it is given here, so [`Layout::place`] gives
    /// the child that width again.
    ///
    /// [`Layout::place`]: crate::widget::Layout::place
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`], on a child measured before in the same run, as
    /// [`Self::min_content`] and [`Self::max_content`] answer ahead of the measure, on a room of
    /// NaN, and on a [`Room::AllBut`] that is not finite.
    #[track_caller]
    pub fn measure(&mut self, idx: usize, w: impl Into<Room>, h: impl Into<Room>) -> Measured {
        self.measure_in(idx, w.into(), h.into())
    }

    #[track_caller]
    fn measure_in(&mut self, idx: usize, w: Room, h: Room) -> Measured {
        self.check_idx(idx);
        w.check();
        h.check();
        let Some(measured) = self.children.measure(idx, w, h) else {
            panic!("a layout measures child {idx} a second time");
        };
        measured
    }

    pub(crate) fn works(&mut self) -> &mut WorkPool {
        self.children.works()
    }

    #[track_caller]
    fn check_idx(&self, idx: usize) {
        let count = self.count;
        assert!(idx < count, "a layout asks for child {idx} of {count}");
    }
}
