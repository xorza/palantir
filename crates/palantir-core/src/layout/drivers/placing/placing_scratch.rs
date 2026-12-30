//! What the placed widgets of a run work in.

use std::mem;

use crate::panels::placed_children::PlacedRow;
use crate::panels::work_pool::WorkPool;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;

/// A child a layout measures.
#[derive(Clone, Copy, Debug)]
pub(super) struct OfferedChild {
    node: NodeId,
    /// The turn that measured it, 0 for none.
    measured_in: u32,
}

/// The children one run of a layout measures, from `first` in [`PlacingScratch`].
#[derive(Clone, Copy, Debug)]
pub(super) struct ChildRun {
    first: usize,
    pub(super) count: usize,
    /// Counted from 1.
    turn: u32,
}

impl ChildRun {
    /// The next run over the same children, each to be measured once more.
    pub(super) const fn next(self) -> Self {
        Self {
            turn: self.turn + 1,
            ..self
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct PlacingScratch {
    /// The children of the placed widgets being measured, the innermost's last; drained as each
    /// ends.
    pub(super) offered: Vec<OfferedChild>,
    /// The children of the placed widgets being arranged, the innermost's last; drained as each
    /// ends.
    pub(super) rows: Vec<PlacedRow>,
    pub(super) works: WorkPool,
}

impl PlacingScratch {
    /// Drop what a layout that panicked left.
    pub(crate) fn reset(&mut self) {
        self.offered.clear();
        self.rows.clear();
    }

    /// Opens a run over the children of `node`, to be closed once its layout answered.
    pub(super) fn open(&mut self, tree: &Tree, node: NodeId) -> ChildRun {
        let first = self.offered.len();
        for node in tree.active_children(node) {
            self.offered.push(OfferedChild {
                node,
                measured_in: 0,
            });
        }
        ChildRun {
            first,
            count: self.offered.len() - first,
            turn: 1,
        }
    }

    pub(super) fn child(&self, run: ChildRun, idx: usize) -> NodeId {
        self.offered[run.first + idx].node
    }

    /// Child `idx`, to be measured now, or `None` where it was before.
    pub(super) fn take(&mut self, run: ChildRun, idx: usize) -> Option<NodeId> {
        let child = &mut self.offered[run.first + idx];
        let before = mem::replace(&mut child.measured_in, run.turn);
        (before != run.turn).then_some(child.node)
    }

    pub(super) fn close(&mut self, run: ChildRun) {
        self.offered.truncate(run.first);
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::drivers::placing::placing_scratch::PlacingScratch;

    impl PlacingScratch {
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                offered,
                rows,
                // Of an app's own types, whose size is not known here.
                works: _,
            } = self;
            heap::vec_bytes(offered) + heap::vec_bytes(rows)
        }
    }
}
