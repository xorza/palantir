//! One frame's captured measure: the node columns, the per-subtree
//! descriptors that slice them, and the map that finds a descriptor by id.

use crate::common::content_hash::ContentHash;
use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::layout::cache::node_arenas::NodeArenas;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::layout_scratch::LayoutScratch;
use crate::layout::measure_cols::{UNMEASURED, same_offer};
use crate::layout::node_measure::NodeMeasure;
use crate::layout::node_runs::NodeRuns;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::text::shaped_text::ShapedText;
use glam::Vec2;
use std::iter;

/// One cacheable subtree's place in a [`MeasureSnapshot`]: what it was
/// measured as, and the spans of its rows in each arena.
#[derive(Clone, Copy, Debug)]
pub struct SubtreeDesc {
    pub subtree_hash: ContentHash,
    pub available: Size,
    pub nodes: Span,
    pub(super) kept: Span,
    /// The first of its text runs; the tree it is put back into says how many follow.
    pub first_run: u32,
}

/// What a subtree is found by from one frame to the next: its root's id and its rolled authoring
/// hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubtreeKey {
    pub(crate) widget_id: WidgetId,
    pub(crate) subtree_hash: ContentHash,
}

impl SubtreeKey {
    #[inline]
    pub(crate) fn of(tree: &Tree, node: NodeId) -> Self {
        Self {
            widget_id: tree.cur.nodes.widget_id()[node.idx()],
            subtree_hash: tree.rollups.layout_subtree[node.idx()],
        }
    }
}

/// One subtree as a snapshot holds it, its authoring unchanged since.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CachedSubtree<'a> {
    snapshot: &'a MeasureSnapshot,
    desc: &'a SubtreeDesc,
}

/// A subtree's arrange as last frame captured it: each node's rect and its
/// slot origin in its parent's inner box, with the rows of the subtrees in it put nowhere.
#[derive(Debug)]
pub(crate) struct ArrangedRows<'a> {
    pub(crate) rects: &'a [Rect],
    pub(crate) locals: &'a [Vec2],
    pub(crate) nowhere: &'a [Span],
}

#[derive(Debug, Default)]
pub struct MeasureSnapshot {
    pub nodes: NodeArenas,
    /// The words the panels keep from their measure for their arrange, every node's.
    pub(super) kept: Vec<u32>,
    /// Every plane's text runs, in record order.
    pub(super) runs: Vec<Option<ShapedText>>,
    pub desc_by_id: WidgetIdMap<u32>,
    pub(super) descs: Vec<SubtreeDesc>,
    pub(super) desc_widget_ids: Vec<WidgetId>,
    /// The `desc_widget_ids` [`Self::desc_by_id`] was built for, held beside the map so both
    /// travel through `end_frame`'s swap: the map is reusable exactly when a capture yields the
    /// same sequence. Compared whole, one `memcmp`. Refused: a 64-bit fold of the sequence, whose
    /// collision handed a capture another sequence's indices.
    desc_by_id_ids: Vec<WidgetId>,
    /// Room for a capture, by node of the tree captured last: the words its subtree kept.
    kept_bounds: Vec<Span>,
}

impl MeasureSnapshot {
    /// Empty everything, retained descriptor map included.
    pub(super) fn forget_all(&mut self) {
        self.clear_capture();
        self.desc_by_id.clear();
        self.desc_by_id_ids.clear();
    }

    /// Empty the captured columns, keeping the descriptor map.
    pub(super) fn clear_capture(&mut self) {
        self.nodes.clear();
        self.kept.clear();
        self.runs.clear();
        self.descs.clear();
        self.desc_widget_ids.clear();
    }

    /// The descriptor captured for `widget_id`'s subtree, if any.
    #[inline]
    pub fn desc(&self, widget_id: WidgetId) -> Option<&SubtreeDesc> {
        let idx = *self.desc_by_id.get(&widget_id)? as usize;
        Some(&self.descs[idx])
    }

    /// The size the node captured at `row` was arranged to; `None` where it was arranged to none,
    /// in a subtree put nowhere.
    #[inline]
    pub(crate) fn arranged_size(&self, row: usize) -> Option<Size> {
        let NodeArenas { rect, nowhere, .. } = &self.nodes;
        (!nowhere.holds(row)).then(|| rect[row].size)
    }

    /// The captured arrange of a subtree of `len` nodes whose capture starts at `base`, itself
    /// put somewhere.
    pub(crate) fn arranged(&self, base: usize, len: usize) -> ArrangedRows<'_> {
        let nodes = base..base + len;
        let NodeArenas {
            rect,
            local,
            nowhere,
            ..
        } = &self.nodes;
        ArrangedRows {
            nowhere: nowhere.within(nodes.clone()),
            rects: &rect[nodes.clone()],
            locals: &local[nodes],
        }
    }

    /// The subtree captured under `key`, if any was.
    #[inline]
    pub(crate) fn subtree(&self, key: SubtreeKey) -> Option<CachedSubtree<'_>> {
        let desc = self.desc(key.widget_id)?;
        (desc.subtree_hash == key.subtree_hash).then_some(CachedSubtree {
            snapshot: self,
            desc,
        })
    }

    /// The width the container captured at `row` had its texts shaped at; `None` where they were
    /// not shaped.
    pub(crate) fn container_text_width(&self, row: usize) -> Option<f32> {
        let nodes = &self.nodes;
        nodes
            .shaped_containers
            .contains(row)
            .then(|| nodes.rect[row].size.w)
    }

    /// Append `tree` as laid out: what the measure left in `scratch`, each node's slot origin and
    /// what the panels kept there, and the output of the plane.
    pub(crate) fn capture_tree(
        &mut self,
        tree: &Tree,
        scratch: &LayoutScratch,
        layout: &PlaneLayout,
    ) {
        let LayoutScratch {
            measure,
            local,
            kept,
            ..
        } = scratch;
        let PlaneLayout {
            rect,
            scroll_content,
            runs,
            nowhere,
            ..
        } = layout;
        let available = &measure.available;
        let node_count = tree.cur.nodes.len();
        // Debug only: column-length agreement is an engine invariant, and this
        // runs once per plane per frame.
        debug_assert_eq!(measure.len(), node_count);
        debug_assert_eq!(rect.len(), node_count);
        debug_assert_eq!(local.len(), node_count);
        debug_assert_eq!(scroll_content.len(), node_count);
        debug_assert_eq!(runs.len(), tree.run_count());

        let node_base = self.nodes.measure.len() as u32;

        self.nodes.rect.extend_from_slice(rect);
        self.nodes.local.extend_from_slice(local);
        self.nodes
            .nowhere
            .extend_moved(nowhere.as_slice(), 0, node_base as usize);
        let shaped_containers = &mut self.nodes.shaped_containers;
        shaped_containers.grow(node_base as usize + node_count);
        for idx in tree.rollups.container_text.ones() {
            shaped_containers.set(node_base as usize + idx, !nowhere.holds(idx));
        }
        self.nodes.scroll_content.extend_from_slice(scroll_content);
        let run_base = self.runs.len();
        self.runs.extend_from_slice(runs);
        kept.runs().capture(
            tree,
            &mut self.kept,
            &mut self.nodes.kept,
            &mut self.kept_bounds,
        );

        let layouts = tree.cur.nodes.layout();
        for idx in 0..node_count {
            if layouts[idx].meta.is_leaf() || same_offer(available[idx], UNMEASURED) {
                continue;
            }
            let end = tree.subtree_end_of(idx);
            let widget_id = tree.cur.nodes.widget_id()[idx];
            self.descs.push(SubtreeDesc {
                subtree_hash: tree.rollups.layout_subtree[idx],
                available: available[idx],
                nodes: Span::new(node_base + idx as u32, (end - idx) as u32),
                kept: self.kept_bounds[idx],
                first_run: (run_base + tree.run_at(tree.cur.nodes.shape_span()[idx].start)) as u32,
            });
            self.desc_widget_ids.push(widget_id);
        }

        self.nodes.measure.extend_from(measure);
    }

    /// Rebuild `desc_by_id` unless the capture produced the id sequence the
    /// retained map was built for. Returns whether it rebuilt.
    pub(super) fn refresh_desc_by_id(&mut self) -> bool {
        if self.desc_by_id_ids == self.desc_widget_ids {
            return false;
        }
        self.desc_by_id.clear();
        self.desc_by_id.extend(
            self.desc_widget_ids
                .iter()
                .enumerate()
                .map(|(desc, &widget_id)| (widget_id, desc as u32)),
        );
        self.desc_by_id_ids.clone_from(&self.desc_widget_ids);
        true
    }
}

impl CachedSubtree<'_> {
    pub(crate) const fn node_count(&self) -> usize {
        self.desc.nodes.len as usize
    }

    /// The content sizes of its root.
    #[inline]
    pub(crate) fn intrinsics(&self) -> &IntrinsicSizes {
        &self.snapshot.nodes.measure.intrinsics[self.desc.nodes.start as usize]
    }

    /// What its root measured to, where that holds under `available`: per axis, the offer it was
    /// measured at, bit for bit, or any finite offer past [`NodeMeasure::stable_from`].
    #[inline]
    pub(crate) fn measured_in(&self, available: Size) -> Option<NodeMeasure> {
        let measured_at = self.desc.available;
        let root = self
            .snapshot
            .nodes
            .measure
            .measured(self.desc.nodes.start as usize);
        let holds = |measured_at: f32, offer: f32, from: f32| {
            measured_at.to_bits() == offer.to_bits() || (offer.is_finite() && offer >= from)
        };
        let NodeMeasure { stable_from, .. } = root;
        (holds(measured_at.w, available.w, stable_from.w)
            && holds(measured_at.h, available.h, stable_from.h))
        .then_some(root)
    }

    /// Puts all a measure leaves of the subtree back at `at` in `tree`, its texts with it, and
    /// points the arrange of each node at its row here, as one arranged at the size it had replays,
    /// even below a root of a new size.
    pub(crate) fn restore(
        &self,
        tree: &Tree,
        at: NodeId,
        scratch: &mut LayoutScratch,
        out: &mut PlaneLayout,
    ) {
        let Self { snapshot, desc } = *self;
        let rows = desc.nodes.range();
        let subtree = at.idx()..at.idx() + rows.len();
        // Destructured, so that a new column is restored, or is said not to be.
        let NodeArenas {
            measure,
            rect: _,
            local: _,
            nowhere: _,
            scroll_content,
            kept,
            shaped_containers: _,
        } = &snapshot.nodes;
        scratch
            .measure
            .copy_rows(subtree.clone(), measure, rows.clone());
        for (src, row) in iter::zip(&mut scratch.arrange_src[subtree.clone()], rows.clone()) {
            *src = Some(NonMaxU32::from_idx(row));
        }
        let kept = NodeRuns {
            spans: &kept[rows.clone()],
            entries: &snapshot.kept[desc.kept.range()],
            base: desc.kept.start,
        };
        scratch.kept.restore(subtree.clone(), &kept);
        out.scroll_content[subtree].copy_from_slice(&scroll_content[rows]);
        let runs = tree.subtree_runs(at);
        let captured = desc.first_run as usize..desc.first_run as usize + runs.len();
        out.runs[runs].copy_from_slice(&snapshot.runs[captured]);
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::cache::measure_snapshot::MeasureSnapshot;
    use crate::primitives::identity::widget_id::WidgetId;

    /// The map is rebuilt exactly when the captured sequence differs from the one it was built
    /// for: the same ids reuse it, another order or one fewer rebuild it. A forgotten snapshot over
    /// an empty capture keeps the empty map.
    #[test]
    fn the_map_follows_the_exact_id_sequence() {
        let [a, b, c] = ["a", "b", "c"].map(WidgetId::from_hash);
        let mut snapshot = MeasureSnapshot::default();
        let capture = |snapshot: &mut MeasureSnapshot, ids: &[WidgetId]| {
            snapshot.desc_widget_ids.clear();
            snapshot.desc_widget_ids.extend_from_slice(ids);
            snapshot.refresh_desc_by_id()
        };
        assert!(capture(&mut snapshot, &[a, b, c]));
        assert!(!capture(&mut snapshot, &[a, b, c]), "the same sequence");
        assert!(capture(&mut snapshot, &[b, a, c]), "reordered");
        assert_eq!(
            [a, b, c].map(|id| snapshot.desc_by_id.get(&id).copied()),
            [Some(1), Some(0), Some(2)]
        );
        assert!(capture(&mut snapshot, &[b, a]), "one fewer");
        assert_eq!(snapshot.desc_by_id.get(&c), None);
        snapshot.forget_all();
        assert!(!capture(&mut snapshot, &[]));
        assert!(snapshot.desc_by_id.is_empty());
    }
}
