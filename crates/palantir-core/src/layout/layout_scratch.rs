//! Per-frame layout scratch for the measure and arrange passes, with capacity kept across frames.

use crate::common::non_max::NonMaxU32;
use crate::layout::counters::LayoutCounters;
use crate::layout::kept_pool::KeptPool;
use crate::layout::measure_cols::MeasureCols;
use crate::layout::panel_run::placing_scratch::PlacingScratch;
use crate::scene::tree::Tree;
use glam::Vec2;

/// One inner box a translated replay is inside: where its subtree ends, and its
/// page position.
#[derive(Clone, Copy, Debug)]
pub(super) struct ReplayOrigin {
    pub(super) end: usize,
    pub(super) origin: Vec2,
}

/// Per-frame intermediate state, reset at the top of
/// [`LayoutEngine::run`](crate::layout::engine::LayoutEngine::run). Capacity is retained so steady
/// state is alloc-free.
///
/// A [`CachedSubtree`](crate::layout::cache::measure_snapshot::CachedSubtree) that holds skips the
/// measure of its nodes, so what a measure leaves here is either drained as it ends, as the pools of
/// `placing`, or put back by `CachedSubtree::restore`, as `measure` and `kept`. Of the rest,
/// `arrange_src` is what a restore writes, `local` is written as the nodes are arranged, and
/// `replay_origins` is drained by each replay.
#[derive(Debug, Default)]
pub struct LayoutScratch {
    /// Test-only observability for this run; see [`LayoutCounters`].
    pub counters: LayoutCounters,
    pub measure: MeasureCols,
    /// Each node's slot origin in its parent's inner box; captured beside `rect` so a translated
    /// replay rebuilds it with the same adds.
    pub(super) local: Vec<Vec2>,
    /// Inner-box origins of the nodes a translated replay is inside, innermost last. Drained by
    /// every replay.
    pub(super) replay_origins: Vec<ReplayOrigin>,
    pub(crate) placing: PlacingScratch,
    /// What layouts keep from their measure for their arrange.
    pub(super) kept: KeptPool,
    /// Snapshot arena row of each node whose subtree measure was restored from the cache this
    /// frame. `None` makes arrange run the layouts.
    pub(super) arrange_src: Vec<Option<NonMaxU32>>,
}

impl LayoutScratch {
    /// Destructured so a new field cannot be left un-reset.
    pub(super) fn resize_for(&mut self, tree: &Tree) {
        let n = tree.cur.nodes.len();
        let Self {
            counters: _,
            measure,
            arrange_src,
            local,
            replay_origins: _,
            placing,
            kept,
        } = self;
        placing.reset();
        kept.clear();
        measure.resize_for(n);
        arrange_src.clear();
        arrange_src.resize(n, None);
        local.clear();
        local.resize(n, Vec2::ZERO);
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::layout_scratch::LayoutScratch;

    impl LayoutScratch {
        pub fn scratch_bytes(&self) -> usize {
            let Self {
                counters: _,
                measure,
                local,
                replay_origins,
                placing,
                kept,
                arrange_src,
            } = self;
            measure.scratch_bytes()
                + heap::vec_bytes(local)
                + heap::vec_bytes(replay_origins)
                + placing.scratch_bytes()
                + kept.scratch_bytes()
                + heap::vec_bytes(arrange_src)
        }
    }
}
