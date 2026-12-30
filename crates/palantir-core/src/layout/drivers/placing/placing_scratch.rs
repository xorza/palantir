//! What the placed widgets of a run work in.

use crate::layout::kept_pool::KeptPool;
use crate::panels::measured_children::OfferedChild;
use crate::panels::placed_children::PlacedRow;
use crate::panels::work_pool::WorkPool;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;

#[derive(Debug, Default)]
pub(crate) struct PlacingScratch {
    /// The lists of children that no panel is measured by, empty: at most as many as panels were
    /// measured one inside another, the outermost's last.
    pub(super) free_lists: Vec<Vec<OfferedChild>>,
    /// The children of the placed widgets being arranged, the innermost's last; drained as each
    /// ends.
    pub(super) rows: Vec<PlacedRow>,
    pub(super) works: WorkPool,
    /// What layouts keep from their measure for their arrange.
    pub(crate) kept: KeptPool,
}

impl PlacingScratch {
    /// Drop what the last plane kept, and what a layout that panicked left.
    pub(crate) fn reset(&mut self) {
        self.rows.clear();
        self.kept.clear();
    }

    /// The children of `node` for its layout to measure, in a free list, to be given back by
    /// [`Self::close`]. Out of the scratch, so that the layout reads it while the pass measures.
    pub(super) fn open(&mut self, tree: &Tree, node: NodeId) -> Vec<OfferedChild> {
        let mut offered = self.free_lists.pop().unwrap_or_default();
        offered.extend(tree.active_children(node).map(|node| OfferedChild {
            child_at: tree.child_at(node),
            measured_in: 0,
        }));
        offered
    }

    pub(super) fn close(&mut self, mut offered: Vec<OfferedChild>) {
        offered.clear();
        self.free_lists.push(offered);
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::drivers::placing::placing_scratch::PlacingScratch;

    impl PlacingScratch {
        pub fn scratch_bytes(&self) -> usize {
            let Self {
                free_lists,
                rows,
                // Of an app's own types, whose size is not known here.
                works: _,
                kept,
            } = self;
            heap::vec_bytes(free_lists)
                + free_lists.iter().map(heap::vec_bytes).sum::<usize>()
                + heap::vec_bytes(rows)
                + kept.scratch_bytes()
        }
    }
}
