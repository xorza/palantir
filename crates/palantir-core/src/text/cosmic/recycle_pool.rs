//! [`RecyclePool`]: the buffers whose shapes left, kept for their allocations.

use cosmic_text::Buffer;

/// Frames a pooled buffer must sit untouched before the pool lets it go: long against the pauses
/// in a resize drag, short against a session.
pub(crate) const POOL_TRIM_PERIOD_FRAMES: u64 = 600;

/// LIFO pool fed by eviction; `Buffer::set_text` reuses its allocations.
///
/// Uncapped, as a buffer is built only when the pool is empty, so it never holds more than the
/// cache's peak; a lower cap would drop buffers the next drag frame builds again. It trims what
/// goes cold instead, as Go's `sync.Pool` drops a victim generation: buffers the pool never dipped
/// into over a [`POOL_TRIM_PERIOD_FRAMES`] period are surplus and go one per frame over the next,
/// so no frame frees a heap.
#[derive(Debug, Default)]
pub(super) struct RecyclePool {
    buffers: Vec<Buffer>,
    /// The fewest buffers the pool held this period: that many sat untouched through it.
    low_water: usize,
    /// Surplus from the last period, not yet dropped.
    surplus: usize,
    period_ends: u64,
}

impl RecyclePool {
    /// Pool `buffer` in the room [`Self::reserve_for`] made, so an expiry allocates nothing.
    pub(super) fn push(&mut self, buffer: Buffer) {
        debug_assert!(
            self.buffers.len() < self.buffers.capacity(),
            "the frame that shaped this buffer reserved its room in the pool",
        );
        self.buffers.push(buffer);
    }

    pub(super) fn reserve_for(&mut self, count: usize) {
        self.buffers.reserve(count);
    }

    pub(super) fn pop(&mut self) -> Option<Buffer> {
        let buffer = self.buffers.pop();
        self.low_water = self.low_water.min(self.buffers.len());
        buffer
    }

    /// Close the period once `frame` reaches its end, then drop one surplus buffer. Compared, not
    /// counted, as the frame clock can jump.
    pub(super) fn tick(&mut self, frame: u64) {
        if frame >= self.period_ends {
            self.surplus = self.low_water;
            self.low_water = self.buffers.len();
            self.period_ends = frame + POOL_TRIM_PERIOD_FRAMES;
        }
        if self.surplus > 0 && self.pop().is_some() {
            self.surplus -= 1;
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use super::*;

    impl RecyclePool {
        pub fn capacity(&self) -> usize {
            self.buffers.capacity()
        }

        pub fn len(&self) -> usize {
            self.buffers.len()
        }
    }
}
