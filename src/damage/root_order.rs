//! The paint order of a plane's roots between frames.

use crate::common::non_max::NonMaxU32;
use crate::damage::inverted_overlaps::{self, InvertedOverlaps};
use crate::damage::plane_frame::PlaneFrame;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::per_plane::PerPlane;
use crate::scene::tree::Tree;

/// Each plane's roots from last frame in paint order: the child list of a virtual parent the plane
/// would be as a node.
///
/// A node's children are paint rows, so swapped children flip the row order and the walk damages
/// their overlap. A root has no parent row and no hash includes its position, so two overlapping
/// roots raised past each other with the same content and rects would read as unchanged. Matched
/// by id, so adding or removing a root shifts no other.
#[derive(Debug, Default)]
pub(super) struct RootOrder {
    prev: PerPlane<Vec<WidgetId>>,
    /// Scratch: last frame's roots of the plane being diffed with their positions, sorted by id.
    poss: Vec<(WidgetId, NonMaxU32)>,
    /// Scratch: each current root's position last frame, `None` for a new root.
    matched: Vec<Option<NonMaxU32>>,
}

impl RootOrder {
    /// Damage into `out` the overlap of every two roots of `frame`'s plane whose order flipped,
    /// through `inversions`, grown by `reach`, and remember this frame's order. Returns whether any
    /// did.
    pub(super) fn diff(
        &mut self,
        frame: PlaneFrame<'_>,
        inversions: &mut InvertedOverlaps,
        out: &mut Vec<Rect>,
        reach: f32,
    ) -> bool {
        let PlaneFrame {
            plane,
            tree,
            cascade,
        } = frame;
        let ids = tree.records.widget_id();
        self.prev.ensure(plane);
        let prev = &self.prev[plane];
        if prev.iter().copied().eq(roots(tree)) {
            return false;
        }
        let mut inverted = false;
        if !prev.is_empty() {
            self.poss.clear();
            self.poss.extend(
                prev.iter()
                    .enumerate()
                    .map(|(at, id)| (*id, NonMaxU32::from_idx(at))),
            );
            self.poss.sort_unstable_by_key(|(id, _)| id.as_hash());
            self.matched.clear();
            let extents = inversions.cleared_extents();
            for slot in &tree.roots {
                let id = ids[slot.first_node.idx()];
                let at = self
                    .poss
                    .binary_search_by_key(&id.as_hash(), |(id, _)| id.as_hash())
                    .ok()
                    .map(|found| self.poss[found].1);
                self.matched.push(at);
                extents.push(cascade.subtree_paint_rects[slot.first_node.idx()]);
            }
            inverted = inverted_overlaps::is_inverted(&self.matched);
            if inverted {
                inversions.push(out, &self.matched, reach);
            }
        }
        self.remember(frame);
        inverted
    }

    /// Remember `frame`'s root order and damage nothing, for a frame that repaints every root anyway.
    pub(super) fn remember(&mut self, frame: PlaneFrame<'_>) {
        self.prev.ensure(frame.plane);
        let prev = &mut self.prev[frame.plane];
        prev.clear();
        prev.extend(roots(frame.tree));
    }
}

/// `tree`'s roots in paint order.
fn roots(tree: &Tree) -> impl Iterator<Item = WidgetId> + '_ {
    let ids = tree.records.widget_id();
    tree.roots
        .iter()
        .map(move |slot| ids[slot.first_node.idx()])
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::damage::root_order::RootOrder;
    use crate::internals::scratch_report;

    impl RootOrder {
        /// Leaves out `prev`, the order the next frame diffs against.
        pub(crate) fn scratch_bytes(&self) -> usize {
            let Self {
                prev: _,
                poss,
                matched,
            } = self;
            scratch_report::vec_bytes(poss) + scratch_report::vec_bytes(matched)
        }
    }
}
