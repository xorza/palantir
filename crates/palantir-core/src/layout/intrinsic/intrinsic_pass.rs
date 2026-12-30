//! [`IntrinsicPass`]: the borrows one on-demand intrinsic query holds, and the
//! three layers that answer it.

use crate::layout::axis_slot::AxisSlot;
use crate::layout::drivers;
use crate::layout::drivers::grid::grid_ctx::GridCtx;
use crate::layout::drivers::placing::placing_scratch::PlacingScratch;
use crate::layout::engine::LayoutEngine;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::plane_input::PlaneInput;
use crate::layout::text::text_shape_input::TextShapeInput;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::len_req::LenReq;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::text::system::TextRunSlot;

/// One intrinsic query over a subtree: the engine it memoizes into, the tree it reads and the text
/// arena its leaves shape from. It is a pure function of the subtree and holds no
/// [`PlaneLayout`](crate::layout::plane_layout::PlaneLayout), as a
/// [`LayoutPass`](crate::layout::pass::LayoutPass) would, so it cannot write the frame's text
/// shapes.
#[derive(Debug)]
pub(crate) struct IntrinsicPass<'a> {
    engine: &'a mut LayoutEngine,
    input: PlaneInput<'a>,
}

impl<'a> IntrinsicPass<'a> {
    pub(crate) const fn new(engine: &'a mut LayoutEngine, input: PlaneInput<'a>) -> Self {
        Self { engine, input }
    }

    #[inline]
    pub(crate) const fn tree(&self) -> &'a Tree {
        self.input.tree
    }

    /// Grid's scratch, whose aggregator `Grid::intrinsic` extends, recurses through and truncates
    /// back.
    #[inline]
    pub(crate) const fn grid_ctx(&mut self) -> &mut GridCtx {
        &mut self.engine.scratch.grid
    }

    #[inline]
    pub(crate) const fn placing(&self) -> &PlacingScratch {
        &self.engine.scratch.placing
    }

    #[inline]
    pub(crate) const fn placing_mut(&mut self) -> &mut PlacingScratch {
        &mut self.engine.scratch.placing
    }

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
        &mut self.engine.scratch.measure.intrinsics[node.idx()]
    }

    /// Writes what `query` names, none of it known, to the memo.
    fn answer(&mut self, node: NodeId, query: IntrinsicQuery) {
        let tree = self.input.tree;
        let idx = node.idx();
        let engine = &mut *self.engine;
        if !tree.records.layout()[idx].meta.is_leaf()
            && let Some(saved) = engine.cache.root_intrinsics(
                tree.records.widget_id()[idx],
                tree.rollups.layout_subtree[idx],
            )
        {
            engine.scratch.measure.intrinsics[idx].take(query, saved);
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

    /// Both sizes along `axis`, as Grid's Hug tracks need the content range.
    #[inline]
    pub(crate) fn range(&mut self, node: NodeId, axis: Axis) -> IntrinsicRange {
        self.query(node, IntrinsicQuery::range(axis)).range(axis)
    }

    /// The cache miss path. Outer sizes: content + padding + margin, respecting `Sizing` and
    /// `min_size` / `max_size`.
    fn walk(&mut self, node: NodeId, query: IntrinsicQuery) {
        self.engine.scratch.counters.intrinsic_computed();
        let tree = self.input.tree;
        let layout = &tree.records.layout()[node.idx()];
        if layout.meta.visibility().is_collapsed() {
            self.known(node).take(query, &IntrinsicSizes::ZERO);
            return;
        }

        let mut found = query;
        let mut content = IntrinsicSizes::ZERO;
        // Hug and Fill both report a content-driven intrinsic (`AxisSlot::unbounded` offers
        // `INFINITY`, so Fill falls back to content); Fixed never reads it, so it asks for none.
        if let Some(open) = query.off(layout.size.fixed_axes()) {
            if layout.meta.is_leaf() {
                // A leaf's content is a `Size` of the least and one of the most, so a query for
                // one axis finds the other with its text shaped once.
                found = query.on_both_axes();
                self.leaf(node, found, &mut content);
            } else {
                drivers::intrinsic(
                    self,
                    node,
                    LayoutMode::from(layout.meta),
                    open,
                    &mut content,
                );
            }
        }

        let bounds = tree.bounds(node);
        let known = self.known(node);
        for axis in [Axis::X, Axis::Y] {
            let Some(along) = found.along(axis) else {
                continue;
            };
            let slot = AxisSlot::unbounded(layout, bounds, axis);
            for (axis, req) in along.sizes() {
                known.set(axis, req, slot.outer(content.get(axis, req)));
            }
        }
    }

    /// Leaf: walks shapes and aggregates, on both axes. Only `ShapeRecord::Text` contributes
    /// non-zero sizes; other shapes are owner-relative paint. Lives here because leaves have no
    /// driver module.
    fn leaf(&mut self, node: NodeId, query: IntrinsicQuery, content: &mut IntrinsicSizes) {
        let (tree, interned_text) = (self.input.tree, self.input.interned_text);
        let widget_id = tree.records.widget_id()[node.idx()];
        let asks_min = query.includes_any(LenReq::MinContent);
        let asks_max = query.includes_any(LenReq::MaxContent);
        let mut min_content = Size::ZERO;
        let mut max_content = Size::ZERO;
        for text in TextShapeInput::on_leaf(tree, interned_text, node) {
            let natural = self.engine.text.natural(
                TextRunSlot {
                    widget_id,
                    ordinal: text.ordinal,
                },
                text.shape_request(),
                text.wrap,
            );
            if asks_min {
                min_content = min_content.max(text.wrap.min_content(&natural));
            }
            if asks_max {
                max_content = max_content.max(text.wrap.max_content(&natural));
            }
        }
        for axis in [Axis::X, Axis::Y] {
            content.set(axis, LenReq::MinContent, axis.main(min_content));
            content.set(axis, LenReq::MaxContent, axis.main(max_content));
        }
    }
}
