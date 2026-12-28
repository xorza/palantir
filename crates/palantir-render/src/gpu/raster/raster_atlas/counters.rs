//! Observability for a [`RasterAtlas`](super::RasterAtlas), on a
//! [`BenchOnly`](palantir_core::parts::BenchOnly) cell: whether a real workload drives eviction
//! is only reachable from the `text_atlas` benchmark, which alone gates the reads.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtlasCounts {
    /// Rasters the pool evicted, either tenant's insert taking their room, counted as the tenant
    /// learns of each: at a lookup that finds it gone, or at the drain.
    pub evictions: u32,
    /// Rasters past a page, each counted as it takes its slot that draws nothing: content asks for
    /// rasters no page can hold, which no later frame clears, unlike a full atlas.
    pub oversized: u32,
}
