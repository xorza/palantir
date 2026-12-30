//! Every piece of grid-layout scratch the engine holds, in one bag.

use crate::common::span::Span;
use crate::layout::drivers::grid::grid_axis::GridAxis;
use crate::layout::drivers::grid::grid_track_store::GridTrackStore;
use crate::scene::tree::Tree;

/// All grid-layout scratch held by `LayoutEngine`: each grid's tracks, and the per-track
/// aggregator `Grid::intrinsic` extends by its tracks and truncates back on exit, which a nested
/// grid's query extends past.
#[derive(Debug, Default)]
pub(crate) struct GridCtx {
    pub(crate) track_state: GridTrackStore,
    /// The track extents that the content-size queries in flight gather, the innermost's last; each
    /// takes its own off as it ends.
    pub(crate) track_aggregator: Vec<f32>,
}

impl GridCtx {
    /// Size the tracks for `tree`, and drop what a layout that panicked under a query left.
    pub(crate) fn reset_for(&mut self, tree: &Tree) {
        self.track_state.reset_for(tree);
        self.track_aggregator.clear();
    }

    /// Grow what the tracks `span` crosses hold in the aggregator to `need`
    /// ([`GridAxis::distribute_span`]), the axis's first track at slot `at`.
    pub(super) fn grow_aggregate(&mut self, axis: GridAxis<'_>, span: Span, need: f32, at: usize) {
        let extents = &mut self.track_aggregator[at..][..axis.tracks.len()];
        axis.distribute_span(span, need, extents, self.track_state.fills_scratch());
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::drivers::grid::grid_ctx::GridCtx;

    impl GridCtx {
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                track_state,
                track_aggregator,
            } = self;
            track_state.scratch_bytes() + heap::vec_bytes(track_aggregator)
        }
    }
}
