//! Shared hashing primitive: `FxHasher` from a seed and over folded words, with a whole-slice
//! [`Hasher::pod_slice`] write beside the `Hasher` trait; `clippy.toml` refuses `FxHasher`
//! everywhere else. FxHasher beat foldhash and ahash in the per-frame micro-shootout (~2.4-3.3x on
//! the node+shape mix) because our writes are many and small.
//!
//! Text is the exception, as text comes from outside the program and FxHash's fixed seed lets
//! its author pick a collision: [`str()`] is foldhash under a seed drawn once per process.
#![expect(
    clippy::disallowed_types,
    reason = "the one wrapper of FxHasher, which `clippy.toml` refuses everywhere else"
)]

pub(crate) mod word;

use crate::common::content_hash::ContentHash;
use foldhash::SharedSeed;
use foldhash::quality::SeedableRandomState;
use rustc_hash::FxHasher;
use std::fmt;
use std::hash::{self, BuildHasher as _, Hasher as _};

/// The content hash of a text, stored by `RecordedText` and carried by a text cache key: foldhash
/// under the process's random seed, so no text can be written to collide with another on
/// purpose; two texts still meet by chance about once in 2^64. Stable within a process, which is
/// as long as a hash is kept.
pub(crate) fn str(s: &str) -> ContentHash {
    ContentHash::from_u64(
        SeedableRandomState::with_seed(0, SharedSeed::global_random()).hash_one(s),
    )
}

/// Where a hash starts: `FxHasher` adds a word and multiplies, so from zero a leading zero leaves no
/// trace. The golden ratio's bits; any other than zero does.
const SEED: usize = 0x9e37_79b9;

/// `word` with its top bits folded into its low ones. `FxHasher` adds and multiplies, which carries
/// a difference upward alone, so two words that differ at the top alone, as two points with `y`
/// negated do, would cancel. A bijection: no two words meet in it.
///
/// The shift is no multiple of a lane's 16 or 32 bits, which would fold one lane onto another and
/// cancel a change they share, as a point negated in both. `docs/PERF.md` holds the shifts compared.
#[inline]
const fn folded(word: u64) -> u64 {
    word ^ (word >> 26)
}

#[doc(hidden)]
#[derive(Clone)]
pub struct Hasher(FxHasher);

// Manual: `FxHasher` has no `Debug`.
impl fmt::Debug for Hasher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Hasher").field(&self.0.finish()).finish()
    }
}

#[doc(hidden)]
impl Hasher {
    #[inline]
    pub const fn new() -> Self {
        Self(FxHasher::with_seed(SEED))
    }

    /// Hashes a slice of pod values as one contiguous byte run (`NoUninit` proves no padding). For
    /// a column written long before, not a value just built, whose field-by-field stores the CPU
    /// cannot forward.
    ///
    /// Does **not** write the length: fold it in for variable-length columns. **Not hash-equal to
    /// one `write` per element**, so fine for a hash compared only against itself, wrong for
    /// anything persisted. Pinned by `pod_slice_matches_write_of_bytes_and_chunks_by_word`.
    #[inline]
    pub(crate) fn pod_slice<T: bytemuck::NoUninit>(&mut self, v: &[T]) {
        self.0.write(bytemuck::cast_slice(v));
    }
}

impl Default for Hasher {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl hash::Hasher for Hasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    // Written out, as the default integer writes detour through `write(&[u8])`.
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0.write_u8(i);
    }
    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.0.write_u16(i);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0.write_u32(i);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0.write_u64(folded(i));
    }
    #[inline]
    fn write_u128(&mut self, i: u128) {
        self.write_u64(i as u64);
        self.write_u64((i >> 64) as u64);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
}

#[cfg(test)]
mod tests;
