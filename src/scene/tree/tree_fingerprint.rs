//! The two whole-tree numbers `CascadeKey::reuse` compares each frame.

use crate::common::content_hash::ContentHash;

/// Whole-tree fingerprints stamped by [`Tree::post_record`](crate::scene::tree::Tree::post_record)
/// and read by the cascade's incremental-update gate, beside the per-node
/// [`SubtreeRollups`](crate::scene::tree::subtree_rollups::SubtreeRollups).
#[derive(Debug, Default)]
pub(crate) struct TreeFingerprint {
    /// Hash of what the cascade's structural tables are built from (widget id, nesting, flags,
    /// visibility, Tab order key). Geometry and paint stay out, so a change here forces a full
    /// rebuild, and only one here.
    pub(crate) cascade_static: ContentHash,
    /// Counts of stored shapes, chrome rows and nodes folded together, so any move in how many
    /// paint rows nodes emit changes the hash. It lets `CascadeKey::reuse` foresee that the
    /// incremental walk, which repairs paint rows only in place, would bail (a widget adding a
    /// shape without moving, e.g. a caret). It can miss or over-fire; the per-node length check
    /// stays the correctness backstop.
    pub(crate) paint_counts: ContentHash,
}
