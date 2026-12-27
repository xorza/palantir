//! Observability for the cascade pass, built on [`TestOnly`] and [`BenchOnly`] (see their module
//! doc for the gated-cell pattern).
//!
//! Accumulate is the right default: [`CascadeEngine::run`] skips on an unchanged key, so a per-pass reset would never fire and those frames would report the previous run's numbers.
//!
//! [`CascadeEngine::run`]: crate::cascade::engine::CascadeEngine

use crate::common::counters::{BenchOnly, TestOnly};

/// What the cascade did, for tests and benches: tells a rebuild, a repack the key foresaw and a
/// patch that gave up halfway apart.
#[derive(Debug, Default)]
pub(crate) struct CascadeCounters {
    full_rebuilds: BenchOnly<u32>,
    /// Incremental walks that gave up partway, so their plane was repacked after them.
    abandoned_incrementals: BenchOnly<u32>,
    /// Planes whose paint arena a refresh laid out afresh, keeping the structural tables.
    repacks: TestOnly<u32>,
    /// Nodes an incremental walk recomputed rather than kept; tells a repair inside the changed
    /// subtree from a full-tree walk.
    refreshed_nodes: TestOnly<u32>,
    /// Whether the last run did work rather than skip on an unchanged key.
    ran: BenchOnly<bool>,
}

impl CascadeCounters {
    #[inline]
    pub(crate) fn full_rebuild(&mut self) {
        self.full_rebuilds.edit(|count| *count += 1);
    }

    #[inline]
    pub(crate) fn abandoned_incremental(&mut self) {
        self.abandoned_incrementals.edit(|count| *count += 1);
    }

    #[inline]
    pub(crate) fn repack(&mut self) {
        self.repacks.edit(|count| *count += 1);
    }

    #[inline]
    pub(crate) fn refreshed_node(&mut self) {
        self.refreshed_nodes.edit(|count| *count += 1);
    }

    #[inline]
    pub(crate) fn note_ran(&mut self, ran: bool) {
        self.ran.edit(|noted| *noted = ran);
    }
}

/// The reads the cascade's benches share with its tests.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::counters::CascadeCounters;

    impl CascadeCounters {
        pub(crate) const fn full_rebuilds(&self) -> u32 {
            *self.full_rebuilds.get()
        }

        pub(crate) const fn abandoned_incrementals(&self) -> u32 {
            *self.abandoned_incrementals.get()
        }

        pub(crate) const fn ran(&self) -> bool {
            *self.ran.get()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::counters::CascadeCounters;

    impl CascadeCounters {
        pub(crate) fn repacks(&self) -> u32 {
            *self.repacks.get()
        }

        pub(crate) fn refreshed_nodes(&self) -> u32 {
            *self.refreshed_nodes.get()
        }
    }
}
