//! The identity a widget's cross-frame state hangs off, and the hasher a map of them skips hashing with.

use crate::common::content_hash::ContentHash;
use crate::common::hash::word::Word;
use crate::common::hash::{Hasher, const_str};
use std::collections::{HashMap, HashSet};
use std::hash;
use std::hash::BuildHasherDefault;
use std::hash::Hash;
use std::hash::Hasher as _;
use std::num::NonZeroU64;
use std::panic::Location;

/// Identity hasher for [`WidgetIdMap`]: a [`WidgetId`] is already a hash, so re-hashing is wasted.
///
/// Forwarding means the bucket index is the id's low bits, so distribution comes entirely from [`WidgetId::finalize`], which every constructor funnels through.
#[derive(Debug, Default)]
pub struct IdHasher(u64);

impl hash::Hasher for IdHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }

    fn write(&mut self, _bytes: &[u8]) {
        unreachable!("IdHasher only sees write_u64 from WidgetId's derived Hash impl");
    }
}

pub(crate) type WidgetIdMap<V> = HashMap<WidgetId, V, BuildHasherDefault<IdHasher>>;

/// The set half of `WidgetIdMap`, on the same identity hasher; per-frame id sets are probed once
/// per retained entry.
pub type WidgetIdSet = HashSet<WidgetId, BuildHasherDefault<IdHasher>>;

/// A widget's identity across frames, derived from the call site and any
/// [`Configure::id_salt`](crate::Configure::id_salt) above it. Cross-frame state, focus and
/// animation key on it.
///
/// Never zero, so `Option<WidgetId>` takes 8 B, as std's `ThreadId` and egui's `Id` do. Its own
/// `NonZeroU64`, not a wrapper of [`ContentHash`], whose zero the niche
/// refuses and which lacks the mix a `WidgetIdMap` trusts. Refused: a `NonZeroU64` base for every
/// hash, which adds a zero branch to each `finish` and removes the zero of a default hash.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, bytemuck::NoUninit)]
pub struct WidgetId(NonZeroU64);

impl WidgetId {
    /// Id of the `Layer::Main` synthetic viewport root. Hard-coded so refactors don't shift it;
    /// a top-level `id_salt("k")` resolves to `VIEWPORT.with(from_hash("k"))`.
    pub(crate) const VIEWPORT: Self = Self(NonZeroU64::MAX);

    /// The id's bits as a hash, for a row, a key or an order that mixes them in. Crate-private and
    /// not a `From`, which would be public and blur the two public types.
    #[inline]
    pub(crate) const fn as_hash(self) -> ContentHash {
        ContentHash::from_u64(self.0.get())
    }

    /// The id of a name: [`Self::from_hash`] of the same text, for a constant.
    ///
    /// ```
    /// use palantir_core::WidgetId;
    ///
    /// const SEARCH: WidgetId = WidgetId::named("my_app::search");
    /// assert_eq!(SEARCH, WidgetId::from_hash("my_app::search"));
    /// ```
    pub const fn named(name: &str) -> Self {
        Self::finalize(const_str::finish(name))
    }

    /// An id from anything hashable, with no parent mixed in; [`Self::with`] derives a child.
    pub fn from_hash(h: impl Hash) -> Self {
        let mut hasher = Hasher::new();
        h.hash(&mut hasher);
        Self::finalize(hasher.finish())
    }

    /// Derive a child id by mixing `h` into this id; used to key child nodes opened inside a `show` body.
    #[must_use]
    pub fn with(self, h: impl Hash) -> Self {
        let mut hasher = Hasher::new();
        self.0.hash(&mut hasher);
        h.hash(&mut hasher);
        Self::finalize(hasher.finish())
    }

    /// Avalanche a raw [`Hasher`] output into the final id, and keep it off zero, the niche
    /// `Option<Self>` takes. Every constructor funnels through here.
    ///
    /// A `WidgetId` is its own hash ([`IdHasher`] forwards it), so a map's bucket index is the
    /// id's low bits. `FxHasher` leaves those linear in the last word written, so sequential
    /// inputs (`parent.with(row_idx)`) stride by a constant sharing a factor of two with the table
    /// size and half the buckets go unreachable (4096 sequential ids occupied ~2000 buckets,
    /// against ~2590 for uniform).
    ///
    /// The mix (splitmix64's finalizer) is a bijection, so distinctness arguments elsewhere
    /// survive and the zero check is exact. The one non-injective step is the displacement of zero
    /// to `1` (a 1-in-2^64 collision); `1` not `u64::MAX`, because [`Self::VIEWPORT`] holds that.
    /// Five ALU ops per id, well under 1% of the record pass; a three-op variant has thinner
    /// margin against untested input patterns.
    const fn finalize(h: u64) -> Self {
        let mut x = h;
        x ^= x >> 30;
        x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        Self(match NonZeroU64::new(x) {
            Some(x) => x,
            None => NonZeroU64::MIN,
        })
    }

    /// Stable across frames while the call site is unchanged. Repeated calls from one location
    /// (a loop or closure helper) get an occurrence counter mixed in; use
    /// [`Configure::id_salt`](crate::widget_core::configure::Configure::id_salt) when call order
    /// is unstable.
    #[track_caller]
    pub fn auto() -> Self {
        Self::from_location(Location::caller())
    }

    /// `self` under `parent`, or `self` where nothing is open (a side layer's root).
    #[inline]
    #[must_use]
    pub(crate) fn scoped(self, parent: Option<Self>) -> Self {
        match parent {
            Some(p) => p.with(self.0),
            None => self,
        }
    }

    /// The id [`Self::auto`] gives at `site`: its `(file, line, col)` through the crate's FxHash
    /// `Hasher`. It cannot alias [`Self::from_hash`]: `str`'s `Hash` appends a `0xff` terminator
    /// the raw byte write here never produces.
    ///
    /// Hashing the file path costs a word at a time, so widgets keep the `Location` and hash it
    /// only when the id tracker cannot match the call site to last frame's (see
    /// `SeenIds::resolve_scoped`).
    pub(crate) fn from_location(site: &Location<'_>) -> Self {
        let mut hasher = Hasher::new();
        hasher.write(site.file().as_bytes());
        hasher.write_u64(Word::new().u32(site.line()).u32(site.column()).get());
        Self::finalize(hasher.finish())
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::common::content_hash::ContentHash;
    use crate::primitives::identity::widget_id::WidgetId;

    pub const VIEWPORT: WidgetId = WidgetId::VIEWPORT;

    pub const fn as_hash(id: WidgetId) -> ContentHash {
        id.as_hash()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use std::num::NonZeroU64;

    impl WidgetId {
        /// The id of these bits, for a test that needs an order among ids.
        pub(crate) const fn of_bits(bits: u64) -> Self {
            Self(NonZeroU64::new(bits).expect("an id is not zero"))
        }
    }
}

#[cfg(test)]
mod tests;
