//! The per-plane structural diff: [`PlaneWalk`] and the [`Tier`] it sorts each node into.
//!
//! [`NodeSnapshot`] is `Copy`, so [`PlaneWalk::classify`] decides on a copy and returns a plain
//! [`Tier`]; deciding on a live map `Entry` would cost each arm its `&mut self`.

use crate::cascade::paint::{self, PaintBlocks};
use crate::common::content_hash::ContentHash;
use crate::common::span::Span;
use crate::damage;
use crate::damage::backdrop_walk::BackdropWalk;
use crate::damage::counters::DamageCounters;
use crate::damage::inverted_overlaps::InvertedOverlaps;
use crate::damage::node_snapshot::NodeSnapshot;
use crate::damage::plane_frame::PlaneFrame;
use crate::damage::row_matcher::{NodeRows, PaintsChange, RowMatcher, RowPlaces};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
use crate::scene::tree::iter::TreeItem;
use crate::scene::tree::node_id::NodeId;

/// What the diff decided about one node, cheapest and most common first.
#[derive(Clone, Copy, Debug)]
enum Tier {
    /// New and out of the map: no paint rows (the row invariant), or childless with every row
    /// off-surface, which keeps a zoomed-out canvas from filling the map. [`Tier::SubtreeMoved`]'s
    /// insert leg repays the latter when a move brings rows on-surface.
    Untracked,
    /// No snapshot; everything this node paints is new.
    Added,
    /// Authoring, cascade state, offer class and parent all match, so every descendant is bit-identical
    /// (`layout`'s module doc, "A subtree's rects follow from its node") and the walk jumps the
    /// subtree. An idle frame takes this at the root.
    SubtreeUnchanged,
    /// Authoring and parent match but `cascade_input` moved (scroll, pan, sibling shift) or the
    /// class of the offer did. Rows keep their content, or under another offer may differ inside the
    /// extent, so damage is the subtree's prior extent ∪ current one, not the per-row flood.
    SubtreeMoved,
    /// This node is unchanged; a descendant is not. Only the rollup refreshes.
    DescendantChanged,
    /// This node's own paints changed.
    PaintsChanged(NodeSnapshot),
    /// Painted last frame, paints nothing now.
    Evicted(NodeSnapshot),
}

#[derive(Clone, Copy, Debug)]
struct Visit {
    i: usize,
    widget_id: WidgetId,
    parent_key: ContentHash,
}

/// One plane's structural diff, built per plane so mutable diff state is reborrowed from
/// `DamageEngine`.
#[derive(Debug)]
pub(super) struct PlaneWalk<'a> {
    pub(super) prev: &'a mut WidgetIdMap<NodeSnapshot>,
    pub(super) paints: &'a mut PaintBlocks,
    pub(super) matcher: &'a mut RowMatcher,
    pub(super) raw_rects: &'a mut Vec<Rect>,
    pub(super) backdrops: &'a mut BackdropWalk,
    /// The plane's place in paint order.
    pub(super) order: usize,
    /// The order-inversion scratch, filled with a node's row extents only when its row order
    /// inverted.
    pub(super) inversions: &'a mut InvertedOverlaps,
    pub(super) counters: &'a mut DamageCounters,
    pub(super) surface: Rect,
    /// On a force-full frame the caller discards the region, so arms skip rect pushes.
    pub(super) force_full: bool,
    pub(super) frame: PlaneFrame<'a>,
}

impl PlaneWalk<'_> {
    pub(super) fn run(&mut self) {
        let n = self.frame.tree.records.len();
        let mut i = 0;
        while i < n {
            let node = Visit {
                i,
                widget_id: self.frame.tree.records.widget_id()[i],
                parent_key: self.parent_key(i),
            };
            let span = self.frame.cascade.paint_arena.node_spans[i];
            self.backdrops.mark(
                self.raw_rects.len(),
                BackdropWalk::node_pos(self.order, span),
            );
            let advance = match self.classify(node) {
                Tier::Untracked => 1,
                Tier::Added => self.on_added(node),
                Tier::SubtreeUnchanged => self.on_subtree_unchanged(i),
                Tier::SubtreeMoved => self.on_subtree_moved(i),
                Tier::DescendantChanged => self.on_descendant_changed(node),
                Tier::PaintsChanged(prev) => self.on_paints_changed(node, prev),
                Tier::Evicted(prev) => self.on_evicted(node, prev),
            };
            i += advance;
        }
    }

    fn snapshot(&self, i: usize, parent_key: ContentHash, paint_span: Span) -> NodeSnapshot {
        NodeSnapshot {
            paint_span,
            hash: self.frame.tree.rollups.node[i],
            subtree_hash: self.frame.tree.rollups.subtree[i],
            cascade_input: self.frame.cascade.cascade_inputs[i],
            offer_class: self.frame.cascade.offer_classes[i],
            parent_key,
        }
    }

    /// The `parent_key` node `i` sits under: its parent's `WidgetId` bits, or the plane's hash for
    /// a root, so a subtree changing planes cannot read as unchanged.
    fn parent_key(&self, i: usize) -> ContentHash {
        match self.frame.tree.parent_of(i) {
            Some(parent) => self.frame.tree.records.widget_id()[parent.idx()].as_hash(),
            None => ContentHash::of(self.frame.plane),
        }
    }

    /// The map read is the classification; writing arms re-probe the bucket. Deliberate and cheap:
    /// `prev` hashes by identity.
    fn classify(&self, node: Visit) -> Tier {
        let Visit {
            i,
            widget_id,
            parent_key,
        } = node;
        let Some(prev) = self.prev.get(&widget_id).copied() else {
            let rows = self.frame.cascade.paint_arena.rows_of(i);
            if rows.is_empty() {
                return Tier::Untracked;
            }
            return if !self.frame.tree.has_children(i) && !paint::any_on_surface(rows, self.surface)
            {
                Tier::Untracked
            } else {
                Tier::Added
            };
        };
        // A reparent or plane move keeps every hash but flips compositing order, so it disqualifies
        // every skip tier.
        let same_parent = prev.parent_key == parent_key;
        let same_subtree = prev.subtree_hash == self.frame.tree.rollups.subtree[i];
        let same_cascade = prev.cascade_input == self.frame.cascade.cascade_inputs[i];
        let same_offer = prev.offer_class == self.frame.cascade.offer_classes[i];
        match () {
            () if same_parent && same_subtree && same_cascade && same_offer => {
                Tier::SubtreeUnchanged
            }
            () if same_parent && same_subtree => Tier::SubtreeMoved,
            () if same_parent && same_cascade && prev.hash == self.frame.tree.rollups.node[i] => {
                Tier::DescendantChanged
            }
            () if self.frame.cascade.paint_arena.rows_of(i).is_empty() => Tier::Evicted(prev),
            () => Tier::PaintsChanged(prev),
        }
    }

    fn on_added(&mut self, node: Visit) -> usize {
        let Visit {
            i,
            widget_id,
            parent_key,
        } = node;
        let rows = self.frame.cascade.paint_arena.rows_of(i);
        let paint_span = self.paints.store(rows);
        if !self.force_full {
            self.raw_rects.extend(paint::screens(rows));
        }
        let snapshot = self.snapshot(i, parent_key, paint_span);
        self.prev.insert(widget_id, snapshot);
        self.counters.mark_dirty(NodeId(i as u32));
        1
    }

    fn on_subtree_unchanged(&mut self, i: usize) -> usize {
        let span = self.frame.tree.subtree_end_of(i) - i;
        self.counters.subtree_skipped(span);
        span
    }

    fn on_descendant_changed(&mut self, node: Visit) -> usize {
        // `classify` read this snapshot first, so the bucket exists; a miss would leave a stale
        // subtree hash forever. The offer class reaches only what is inside the node.
        let snap = self
            .prev
            .get_mut(&node.widget_id)
            .expect("DescendantChanged is classified from this node's own snapshot");
        snap.subtree_hash = self.frame.tree.rollups.subtree[node.i];
        snap.offer_class = self.frame.cascade.offer_classes[node.i];
        1
    }

    fn on_evicted(&mut self, node: Visit, prev: NodeSnapshot) -> usize {
        // Rows → rowless: push everything the node was painting, then drop it.
        if prev.parent_key != node.parent_key {
            self.backdrops.note_reorder();
        }
        self.raw_rects
            .extend(paint::screens(&self.paints.slots[prev.paint_span.range()]));
        self.prev.remove(&node.widget_id);
        self.paints.release(prev.paint_span);
        self.counters.mark_dirty(NodeId(node.i as u32));
        1
    }

    fn on_paints_changed(&mut self, node: Visit, prev: NodeSnapshot) -> usize {
        let Visit {
            i,
            widget_id,
            parent_key,
        } = node;
        let node = NodeId(i as u32);
        let cur = self.frame.cascade.paint_arena.rows_of(i);
        let change = PaintsChange {
            prev: prev.paint_span,
            cur,
        };
        let span = self.frame.cascade.paint_arena.node_spans[i];
        let leg = self.matcher.diff_changed_leg(
            self.paints,
            self.raw_rects,
            change,
            &mut RowPlaces {
                backdrops: self.backdrops,
                of: NodeRows {
                    order: self.order,
                    span,
                },
                backdrop_rows: &self.frame.cascade.backdrop_rows,
            },
        );
        self.backdrops.mark(
            self.raw_rects.len(),
            BackdropWalk::node_pos(self.order, span),
        );

        // Exact-matched rows emit no content damage, but a pair whose paint order inverted still
        // flips its overlap; moved and added rows already cover theirs.
        if leg.order_inverted {
            self.backdrops.note_reorder();
            self.emit_inverted_overlaps(node);
        }
        if let Some(from) = leg.shifted_from {
            self.backdrops.drop_held(widget_id, from);
        }

        // Any `cascade_input` change alters pixels of exact-matched rows, so the union repaints on
        // every flip. A pure `node_hash` flip (a child added or removed) is covered by the subtree
        // diff; the union there would re-damage every direct shape.
        if prev.cascade_input != self.frame.cascade.cascade_inputs[i] {
            let union = paint::union_screens(self.frame.cascade.paint_arena.rows_of(i));
            damage::push_screen(self.raw_rects, union);
        }

        // Reparent / plane move at identical content: damage the subtree's current extent.
        if prev.parent_key != parent_key {
            self.backdrops.note_reorder();
            let extent = self.frame.cascade.subtree_paint_rects[i];
            damage::push_screen(self.raw_rects, extent);
        }

        let snapshot = self.snapshot(i, parent_key, leg.span);
        self.prev.insert(widget_id, snapshot);
        self.counters.mark_dirty(node);
        1
    }

    /// Tier [`Tier::SubtreeMoved`]: damage the union of what the subtree painted and paints now,
    /// then re-baseline every node in it.
    ///
    /// Equal `subtree_hash` pins each painting node's row count, so the in-place `copy_from_slice`
    /// is sound and only `cascade_input` and `offer_class` refresh. A node the cascade made invisible has no rows
    /// and is evicted here. A node with no snapshot is inserted when a move brings its rows
    /// on-surface.
    fn on_subtree_moved(&mut self, i: usize) -> usize {
        let end = self.frame.tree.subtree_end_of(i);
        let mut prev_extent = Rect::ZERO;
        for j in i..end {
            let widget_id = self.frame.tree.records.widget_id()[j];
            let cur = self.frame.cascade.paint_arena.rows_of(j);
            if cur.is_empty() {
                if let Some(snap) = self.prev.remove(&widget_id) {
                    prev_extent = prev_extent.union(paint::union_screens(
                        &self.paints.slots[snap.paint_span.range()],
                    ));
                    self.paints.release(snap.paint_span);
                    self.counters.mark_dirty(NodeId(j as u32));
                }
                continue;
            }
            if let Some(snap) = self.prev.get_mut(&widget_id) {
                snap.cascade_input = self.frame.cascade.cascade_inputs[j];
                snap.offer_class = self.frame.cascade.offer_classes[j];
                let paint_span = snap.paint_span;
                prev_extent =
                    prev_extent.union(paint::union_screens(&self.paints.slots[paint_span.range()]));
                self.paints.slots[paint_span.range()].copy_from_slice(cur);
            } else {
                if !paint::any_on_surface(cur, self.surface) {
                    continue;
                }
                let paint_span = self.paints.store(cur);
                let snapshot = self.snapshot(j, self.parent_key(j), paint_span);
                self.prev.insert(widget_id, snapshot);
            }
            self.counters.mark_dirty(NodeId(j as u32));
        }
        damage::push_screen(self.raw_rects, prev_extent);
        // Rolled-up curr extent from the cascade; `Rect::ZERO` for an invisible subtree. The prev
        // half cannot use the column, since last frame's is gone.
        let cur_extent = self.frame.cascade.subtree_paint_rects[i];
        damage::push_screen(self.raw_rects, cur_extent);
        end - i
    }

    /// Damage the overlap of every exact-matched row pair whose paint order inverted. Reached only
    /// behind [`ChangedLeg::order_inverted`](crate::damage::row_matcher::ChangedLeg::order_inverted).
    fn emit_inverted_overlaps(&mut self, node: NodeId) {
        self.build_row_extents(node);
        self.inversions.push(
            self.raw_rects,
            self.matcher.matched_poss(),
            self.backdrops.reach(),
        );
    }

    /// Screen extent per row of `node`'s paint span: chrome and shapes keep their
    /// `PaintRow.screen`; a child marker's zero rect becomes its subtree's painted extent. One
    /// cursor advances across rows and the `TreeItems` stream.
    fn build_row_extents(&mut self, node: NodeId) {
        let arena = &self.frame.cascade.paint_arena;
        let node_span = arena.node_spans[node.idx()];
        let extents = self.inversions.cleared_extents();
        let mut row = node_span.start as usize;
        if self.frame.tree.chrome(node).is_some() {
            extents.push(arena.rows[row].screen);
            row += 1;
        }
        for item in self.frame.tree.tree_items(node) {
            let extent = match item {
                TreeItem::ShapeRecord(..) => arena.rows[row].screen,
                TreeItem::Child(child) => self.frame.cascade.subtree_paint_rects[child.id.idx()],
            };
            row += 1;
            extents.push(extent);
        }
        debug_assert_eq!(
            extents.len(),
            node_span.len as usize,
            "row extents out of sync with the owner's paint span",
        );
    }
}
