//! [`IntrinsicPass`]: what a question for a content size reads and writes, and the three layers that
//! answer it.

use crate::layout::axis_slot::AxisSlot;
use crate::layout::cache::measure_snapshot::{MeasureSnapshot, SubtreeKey};
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::layout_scratch::LayoutScratch;
use crate::layout::panel_run::PanelRun;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::text::interned_text::InternedText;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::text::system::TextSystem;

/// Asks for the content sizes of the nodes of one plane, each a pure function of the node's subtree.
/// It holds no [`PlaneLayout`](crate::layout::plane_layout::PlaneLayout), as the
/// [`LayoutPass`](crate::layout::pass::LayoutPass) around it does, so it cannot write the frame's
/// text shapes.
#[derive(Debug)]
pub(crate) struct IntrinsicPass<'a> {
    pub(crate) tree: &'a Tree,
    pub(crate) interned_text: InternedText<'a>,
    /// Last frame's measure.
    pub(crate) last: &'a MeasureSnapshot,
    /// Where the answers are kept for the run.
    pub(crate) scratch: &'a mut LayoutScratch,
    pub(crate) text: &'a mut TextSystem,
}

impl IntrinsicPass<'_> {
    /// Outer (margin-inclusive) content sizes of `node`, the ones `query` asks for among them. A
    /// pure function of the subtree at `node`, independent of the parent's available width and the
    /// arranged rect. Answered by this run's memo, last frame's snapshot, then a real subtree walk,
    /// cheapest first. Only what is missing reaches the walk.
    ///
    /// Lent, not copied: a copy of the four right after the write of one waits for that write to
    /// leave the store buffer, which cost a tenth of a wrap panel's miss.
    #[inline]
    pub(crate) fn query(&mut self, node: NodeId, query: IntrinsicQuery) -> &IntrinsicSizes {
        if let Some(open) = query.missing_in(self.known(node)) {
            self.answer(node, open);
        }
        self.known(node)
    }

    /// What the queries of this run have answered of `node`.
    #[inline]
    fn known(&mut self, node: NodeId) -> &mut IntrinsicSizes {
        &mut self.scratch.measure.intrinsics[node.idx()]
    }

    /// Writes what `query` names, none of it known, to the memo. Never inlined, so that a query the
    /// memo answers is, into the loops of the panels.
    #[inline(never)]
    fn answer(&mut self, node: NodeId, query: IntrinsicQuery) {
        let tree = self.tree;
        let idx = node.idx();
        if !tree.cur.nodes.layout()[idx].meta.is_leaf()
            && let Some(cached) = self.last.subtree(SubtreeKey::of(tree, node))
        {
            let saved = cached.intrinsics();
            self.scratch.measure.intrinsics[idx].take(query, saved);
            if let Some(open) = query.missing_in(saved) {
                self.walk(node, open);
            }
        } else {
            self.walk(node, query);
        }
    }

    /// One size of [`Self::query`].
    #[inline]
    pub(crate) fn single(&mut self, node: NodeId, axis: Axis, req: LenReq) -> f32 {
        self.query(node, IntrinsicQuery::single(axis, req))
            .get(axis, req)
    }

    /// The cache miss path. Outer sizes: content + padding + margin, respecting `Sizing` and
    /// `min_size` / `max_size`.
    fn walk(&mut self, node: NodeId, query: IntrinsicQuery) {
        self.scratch.counters.intrinsic_computed();
        let tree = self.tree;
        let layout = &tree.cur.nodes.layout()[node.idx()];
        if layout.meta.visibility().is_collapsed() {
            self.known(node).take(query, &IntrinsicSizes::ZERO);
            return;
        }

        let mut found = query;
        let mut content = IntrinsicSizes::ZERO;
        // Hug and Fill both report a content-driven intrinsic (`AxisSlot::unbounded` offers
        // `INFINITY`, so Fill falls back to content); Fixed never reads it, so it asks for none.
        let pans = layout.meta.pans();
        let mut open = query.off(layout.size.fixed_axes());
        if pans.is_any() {
            open = open.and_then(|open| open.retain(|axis, req| pans.passes_on(axis, req)));
        }
        if let Some(open) = open {
            if let Some(run) = PanelRun::new(tree, node) {
                run.intrinsic(self, open, &mut content);
            } else {
                // A leaf's content is a `Size` of the least and one of the most, so a query for
                // one axis finds the other with its text shaped once.
                found = query.on_both_axes();
                self.leaf(node, &mut content);
                if pans.is_any() {
                    content.clear_unless(|axis, req| pans.passes_on(axis, req));
                }
            }
        }

        let settings = tree.cur.settings(node);
        let known = self.known(node);
        for axis in [Axis::X, Axis::Y] {
            let Some(along) = found.along(axis) else {
                continue;
            };
            let slot = AxisSlot::unbounded(settings, axis);
            for (axis, req) in along.sizes() {
                known.set(axis, req, slot.outer(content.get(axis, req)));
            }
        }
    }

    /// Leaf: walks shapes and aggregates, on both axes. Only `ShapeRecord::Text` contributes
    /// non-zero sizes; other shapes are owner-relative paint.
    fn leaf(&mut self, node: NodeId, content: &mut IntrinsicSizes) {
        let mut min = Size::ZERO;
        let mut max = Size::ZERO;
        for run in self.tree.leaf_text_runs(node, self.interned_text) {
            let run = self.text.content(&run);
            min = min.max(run.min);
            max = max.max(run.max);
        }
        for axis in [Axis::X, Axis::Y] {
            content.set(axis, LenReq::MinContent, axis.main(min));
            content.set(axis, LenReq::MaxContent, axis.main(max));
        }
    }
}
