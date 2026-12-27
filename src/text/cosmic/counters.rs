//! Observability for the shaped-buffer cache, built on
//! [`TestOnly`](crate::common::counters::TestOnly). [`CosmicMeasure`] entry points return a
//! measurement whether they reshaped or hit the cache, and [`TextShaper::measure_calls`] counts
//! dispatches, not reshapes; these counters separate them, and the inserted / looked-up /
//! superseded events that tell a resize drag from a scroll. They accumulate, since the shaper
//! outlives any frame and is shared across windows.
//!
//! [`CosmicMeasure`]: crate::text::cosmic::CosmicMeasure
//! [`TextShaper::measure_calls`]: crate::text::shaper::TextShaper

/// What the shaped-buffer cache did; subtract two readings to get what a span of frames did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CacheCounts {
    /// Runs actually pushed through cosmic (`set_text` plus `shape_until_scroll`), the cost the
    /// other counters explain.
    pub(crate) shapes: u32,
    /// Of `shapes`, the runs laid out from another key's shaped lines, with no shaping.
    pub(crate) relayouts: u32,
    /// Lookups answered from the cache, layout-side and render-side.
    pub(crate) hits: u32,
    /// Entries demoted to the probation window because their reuse slot moved to a different key.
    pub(crate) supersedes: u32,
    /// Buffers dropped by the end-of-frame sweep.
    pub(crate) expiries: u32,
    /// Lookups that found another text's buffer under their key, which they evicted.
    pub(crate) collisions: u32,
    /// Times the "…" advance was reshaped because no slot held that face; separate from
    /// `shapes`, since the probe shapes without inserting.
    pub(crate) ellipsis_misses: u32,
}

#[cfg(test)]
mod test_internals {
    use crate::text::cosmic::counters::CacheCounts;
    use std::ops::Sub;

    impl Sub for CacheCounts {
        type Output = Self;

        fn sub(self, before: Self) -> Self {
            Self {
                shapes: self.shapes - before.shapes,
                relayouts: self.relayouts - before.relayouts,
                hits: self.hits - before.hits,
                supersedes: self.supersedes - before.supersedes,
                expiries: self.expiries - before.expiries,
                collisions: self.collisions - before.collisions,
                ellipsis_misses: self.ellipsis_misses - before.ellipsis_misses,
            }
        }
    }
}
