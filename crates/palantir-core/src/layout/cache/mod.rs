//! Cross-frame measure cache with one whole-tree snapshot per frame. Measure
//! reads only the previous snapshot; the completed layout is materialized once
//! in pre-order, so each node, word a panel kept and shaped text run is retained
//! once.
//!
//! The snapshot is a copy of the engine's columns, taken on a frame that
//! rebuilds it. Refused: measure and arrange writing the snapshot columns in
//! place, which moves every reader of `FrameLayout` onto forest-wide columns to save
//! the copy, about 1 % of a resizing frame (2026-10-28, `sample` on
//! `integration/frame/cpu/resizing`).

pub(crate) mod measure_snapshot;
mod node_arenas;

use crate::common::counters::BenchOnly;
use crate::layout::cache::measure_snapshot::MeasureSnapshot;
use std::mem;

#[derive(Debug, Default)]
pub struct MeasureCache {
    pub prev: MeasureSnapshot,
    pub cur: MeasureSnapshot,
    /// Snapshot-map rebuilds so far, so a test can prove the reuse gate in [`Self::end_frame`]
    /// fires and busts. Accumulates; readers take a delta.
    pub snapshot_rebuilds: BenchOnly<u32>,
}

impl MeasureCache {
    pub(super) fn begin_frame(&mut self) {
        self.cur.clear_capture();
    }

    pub(super) fn end_frame(&mut self) {
        if self.cur.refresh_desc_by_id() {
            self.snapshot_rebuilds.edit(|count| *count += 1);
        }
        mem::swap(&mut self.prev, &mut self.cur);
    }

    /// Force a cold start: both buffers forget everything. A font load changes none of the
    /// inputs the other invalidations check (see `TextSystem::sync_fonts`).
    pub(super) fn forget_all(&mut self) {
        self.prev.forget_all();
        self.cur.forget_all();
    }
}

/// What the measure-cache tests reach.
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::layout::cache::MeasureCache;
    use crate::primitives::geometry::size::Size;

    impl MeasureCache {
        /// Last frame's measured `desired` column.
        pub fn captured_desired(&self) -> &[Size] {
            &self.prev.nodes.measure.desired
        }

        /// Last frame's `available` column, what each node was offered.
        pub fn captured_available(&self) -> &[Size] {
            &self.prev.nodes.measure.available
        }
    }
}
