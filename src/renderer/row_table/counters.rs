//! Observability for the gradient row table, built on [`BenchOnly`]. A row id does not say how
//! [`RowTable::register`] reached it (index hit, free-row bake, eviction bake, doubling, magenta
//! fallback), which cost very differently. Counters accumulate rather than reset, as the table is
//! shared across windows with no single pass to scope a reset to.
//!
//! [`BenchOnly`]: crate::common::counters::BenchOnly
//! [`RowTable::register`]:
//!     crate::renderer::row_table::RowTable::register

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RowTableCounts {
    /// `register` calls, however they resolved.
    pub(super) registrations: u32,
    /// Calls answered from the index without a bake.
    pub(super) hits: u32,
    /// Rows claimed for a ramp (free rows and evictions), each baked at the next flush: one per
    /// miss.
    pub(super) bakes: u32,
    /// Bakes that displaced a resident gradient, which re-bakes if it returns.
    pub(super) evictions: u32,
    /// Capacity doublings.
    pub(super) growths: u32,
    /// Rows a decay or a purge took out, idle past the expiry window or undrawn.
    pub(super) expiries: u32,
    /// Rows moved into an expired row's place, each baked at the next flush.
    pub(super) moves: u32,
    /// Capacity drops, each to the smallest rung that holds twice the rows.
    pub(super) shrinks: u32,
    /// LUT rows handed to the GPU, summed over flushes: each flush's dirty runs, with clean gaps
    /// of up to `MERGE_GAP_ROWS` folded in, so compare with [`Self::bakes`].
    pub(super) rows_uploaded: u32,
    /// Registrations that resolved to
    /// [`LutRow::FALLBACK`](crate::renderer::row_table::lut_row::LutRow): table full and capped.
    pub(super) fallbacks: u32,
}

#[cfg(test)]
mod test_internals {
    use crate::renderer::row_table::counters::RowTableCounts;
    use std::ops::Sub;

    impl Sub for RowTableCounts {
        type Output = Self;

        fn sub(self, before: Self) -> Self {
            Self {
                registrations: self.registrations - before.registrations,
                hits: self.hits - before.hits,
                bakes: self.bakes - before.bakes,
                evictions: self.evictions - before.evictions,
                growths: self.growths - before.growths,
                expiries: self.expiries - before.expiries,
                moves: self.moves - before.moves,
                shrinks: self.shrinks - before.shrinks,
                rows_uploaded: self.rows_uploaded - before.rows_uploaded,
                fallbacks: self.fallbacks - before.fallbacks,
            }
        }
    }
}
