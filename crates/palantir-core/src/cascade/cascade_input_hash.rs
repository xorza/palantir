//! What one node's paint state inherits from its ancestors, as one word.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::math::float_hash::FloatHash;

/// Per-node fingerprint of the cascade inputs from ancestors (transform, clip and its rounded
/// masks, disabled, invisible) and the node's arranged rect: a 63-bit `FxHash` with the resolved
/// `invisible` bit on top, read in one 8-byte load by encoder and damage.
///
/// `DamageEngine::compute` skips a subtree when this and `subtree[i]` both match, jumping to
/// `subtree_end[i]`. Packing is sound because `subtree[i]` covers every descendant's `node_hash`
/// (own visibility) and parent invisibility is a hash input.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CascadeInputHash(u64);

const INVISIBLE_BIT: u64 = 1u64 << 63;
const HASH_MASK: u64 = !INVISIBLE_BIT;

impl CascadeInputHash {
    /// Packs `invisible` into the top bit after masking it off the hash: 63 bits suffice, and
    /// branchless avoids a per-node conditional move.
    #[inline]
    const fn pack(hash: ContentHash, invisible: bool) -> Self {
        Self((hash.as_u64() & HASH_MASK) | ((invisible as u64) << 63))
    }

    /// A node's input: its parent's
    /// [`CascadeCtx::prefix`](crate::cascade::engine::CascadeCtx::prefix) folded with its own
    /// arranged rect, packed with its resolved `invisible`.
    #[inline]
    pub fn finish(prefix: &Hasher, layout_rect: Rect, invisible: bool) -> Self {
        let mut h = prefix.clone();
        layout_rect.hash_visual(&mut h);
        Self::pack(ContentHash::finish(&h), invisible)
    }

    #[inline]
    pub const fn invisible(self) -> bool {
        self.0 & INVISIBLE_BIT != 0
    }
}
