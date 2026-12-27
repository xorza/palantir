//! Observability for the encoded-run cache, on a [`TestOnly`](crate::common::counters::TestOnly)
//! cell.
//!
//! [`EncodedCounts::encodes`] tells a frame that replayed every run from a cached template from
//! one that re-encoded them (both emit the same instances); [`EncodedCounts::expiries`] against
//! resident rows shows the retention bound holding. The arena under the cache is counted by
//! [`BlockArenaCounts`](crate::common::block_arena::BlockArenaCounts) via `EncodedCache::arena`.

/// The encoded-run cache's tallies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EncodedCounts {
    /// Runs through the full miss path (glyph extraction, atlas touch or raster per glyph); zero on
    /// full replay.
    pub(crate) encodes: u32,
    /// Rows dropped by the sweep because their window lapsed.
    pub(crate) expiries: u32,
    /// Tickets whose row was still live, so the sweep re-filed rather than dropped.
    pub(crate) refiles: u32,
}
