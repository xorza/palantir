//! [`LevelReads`]: what the record read of the input as it stands, whose change records again.

use crate::primitives::input::keyboard::key::Key;

/// What of the pointer and the keyboard a record drew from, each of which wakes the window as it
/// moves. Made anew by each frame's record, so bounded by its reads, the capacity kept. What a row
/// waits for wakes the window by the row ([`Listens`](crate::input::listens::Listens)).
#[derive(Debug, Default)]
pub(super) struct LevelReads {
    /// Where the pointer is.
    pub(super) pointer: bool,
    /// The modifiers held.
    pub(super) modifiers: bool,
    /// Whether each of these is down, whatever the modifiers.
    pub(super) keys: Vec<Key>,
}

impl LevelReads {
    /// Pushed unconditionally, duplicates included: a `contains` would cost O(n²) over the reads.
    pub(super) fn read_key(&mut self, key: Key) {
        self.keys.push(key);
    }

    pub(super) fn reads_key(&self, key: Key) -> bool {
        self.keys.iter().any(|read| read.same_key(key))
    }

    /// Run as a frame's first pass opens.
    pub(super) fn clear(&mut self) {
        self.pointer = false;
        self.modifiers = false;
        self.keys.clear();
    }
}
