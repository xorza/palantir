//! Observability for the damage diff. `subtree_skips` is the `damage` bench's headline metric
//! ([`BenchOnly`]); `dirty` allocates, so only tests read it ([`TestOnly`]).

use crate::common::counters::{BenchOnly, TestOnly};
use crate::scene::tree::node_id::NodeId;

/// What the diff walk did this pass, reset by [`Self::begin_pass`] at the top of every `compute`.
#[derive(Debug, Default)]
pub struct DamageCounters {
    /// Nodes whose paint rows the diff re-read; only tests read it.
    dirty: TestOnly<Vec<NodeId>>,
    /// Whole-subtree skips taken: the headline steady-state metric.
    subtree_skips: BenchOnly<u32>,
}

impl DamageCounters {
    #[inline]
    pub(crate) fn begin_pass(&mut self) {
        self.dirty.clear();
        self.subtree_skips.edit(|count| *count = 0);
    }

    #[inline]
    pub(crate) fn mark_dirty(&mut self, node: NodeId) {
        self.dirty.push(node);
    }

    /// Records a subtree skip of `span` nodes; a span of 1 would drown the metric and is ignored.
    #[inline]
    pub(crate) fn subtree_skipped(&mut self, span: usize) {
        if span > 1 {
            self.subtree_skips.edit(|count| *count += 1);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::counters::DamageCounters;

    impl DamageCounters {
        pub const fn subtree_skips(&self) -> u32 {
            *self.subtree_skips.get()
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::damage::counters::DamageCounters;
    use crate::scene::tree::node_id::NodeId;

    impl DamageCounters {
        pub fn dirty(&self) -> &[NodeId] {
            self.dirty.as_slice()
        }
    }
}
