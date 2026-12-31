//! [`MeasuredChildren`]: what a layout that sizes a widget from its children asks of them.

use std::fmt::Debug;

use bytemuck::{CheckedBitPattern, NoUninit};

use crate::panels::settings_tables::{ChildAt, SettingsTables};
use crate::panels::work_pool::WorkPool;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;

/// The children of a widget as its [`Layout`](crate::widget::Layout) measures them, in record
/// order. One that is [`Visibility::Collapsed`](crate::Visibility::Collapsed) is not among them.
///
/// It notes what of the widget's room the layout read, so that a widget whose size moves in a way
/// that changes no answer keeps its measure.
#[derive(Debug)]
pub struct MeasuredChildren<'a> {
    pub(crate) source: &'a mut dyn MeasureChild,
    pub(crate) offered: &'a mut [OfferedChild],
    pub(crate) tables: SettingsTables<'a>,
    /// Which run over `offered` this is, counted from 1.
    pub(crate) turn: u32,
    /// How many children the layout measured.
    pub(crate) measured_count: usize,
}

/// A child a layout measures.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OfferedChild {
    pub(crate) child_at: ChildAt,
    /// The turn that measured it last, 0 for none.
    pub(crate) measured_in: u32,
}

/// What a layout asks of a child, by its place among the nodes of the tree, and of the room of the
/// widget: the pass that measures them answers it, or the one that asks for their content sizes. A
/// trait object, as `panels` stands below both.
pub(crate) trait MeasureChild: Debug {
    fn min_content(&mut self, node_idx: u32, axis: Axis) -> f32;
    fn max_content(&mut self, node_idx: u32, axis: Axis) -> f32;
    fn fits(&mut self, axis: Axis, need: f32) -> bool;
    fn offer(&mut self, axis: Axis) -> f32;
    /// Measures the child in the room `w` by `h`.
    fn measure(&mut self, node_idx: u32, w: Room, h: Room) -> Measured;
    /// Keeps `words` of the widget for its arrange, or drops them where none follows.
    fn keep(&mut self, words: &[u32]);
    /// What the layouts work in, reached through here as the source holds the pass it is kept in.
    fn works(&mut self) -> &mut WorkPool;
}

impl MeasuredChildren<'_> {
    /// How many children there are to measure.
    pub const fn count(&self) -> usize {
        self.offered.len()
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
        self.tables.settings(self.offered[idx].child_at).child()
    }

    /// What the panel of child `idx` recorded it with, by
    /// [`Recording::with_child_data`](crate::Recording::with_child_data); `None` where it gave no
    /// `T`.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn data<T: NoUninit + CheckedBitPattern>(&self, idx: usize) -> Option<T> {
        self.check_idx(idx);
        self.tables.child_data(self.offered[idx].child_at)
    }

    /// The least child `idx` takes along `axis` without breaking, margin included: the longest word
    /// of a text.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn min_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.check_idx(idx);
        self.source
            .min_content(self.offered[idx].child_at.node_idx, axis)
    }

    /// What child `idx` takes along `axis` with no bound, margin included: a text on one line.
    ///
    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::count`].
    #[inline]
    #[track_caller]
    pub fn max_content(&mut self, idx: usize, axis: Axis) -> f32 {
        self.check_idx(idx);
        self.source
            .max_content(self.offered[idx].child_at.node_idx, axis)
    }

    /// Whether `need`, logical px, fits in the room there is along `axis`.
    ///
    /// # Panics
    ///
    /// Panics on a `need` of NaN.
    #[inline]
    #[track_caller]
    pub fn fits(&mut self, axis: Axis, need: f32) -> bool {
        assert!(!need.is_nan(), "a layout asks whether NaN fits");
        self.source.fits(axis, need)
    }

    /// The room there is along `axis`, logical px, less the widget's padding; infinite where
    /// nothing bounds it. A layout that reads it is measured again at each step of a resize, which
    /// [`Room::AllBut`] and [`Self::fits`] spare it.
    #[inline]
    pub fn offer(&mut self, axis: Axis) -> f32 {
        self.source.offer(axis)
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
    #[inline]
    #[track_caller]
    pub fn measure(&mut self, idx: usize, w: impl Into<Room>, h: impl Into<Room>) -> Measured {
        self.measure_in(idx, w.into(), h.into())
    }

    #[inline]
    #[track_caller]
    fn measure_in(&mut self, idx: usize, w: Room, h: Room) -> Measured {
        self.check_idx(idx);
        w.check();
        h.check();
        let child = &mut self.offered[idx];
        assert!(
            child.measured_in != self.turn,
            "a layout measures child {idx} a second time",
        );
        child.measured_in = self.turn;
        self.measured_count += 1;
        self.source.measure(child.child_at.node_idx, w, h)
    }

    pub(crate) fn keep(&mut self, words: &[u32]) {
        self.source.keep(words);
    }

    pub(crate) fn works(&mut self) -> &mut WorkPool {
        self.source.works()
    }

    #[track_caller]
    fn check_idx(&self, idx: usize) {
        let count = self.count();
        assert!(idx < count, "a layout asks for child {idx} of {count}");
    }
}
