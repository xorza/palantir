//! [`LayoutPass`]: the borrows one plane's measure/arrange walk holds, and the recursion that
//! rides them. Driver scratch is reached through the accessors below, so one driver can't depend
//! on another's.
//!
//! The intrinsic query lives in [`IntrinsicPass`], which has no `PlaneLayout` in reach, so it
//! cannot write the frame's text shapes. [`LayoutPass::intrinsic`] and
//! [`LayoutPass::intrinsic_range`] forward.

use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::layout::axis_slot::NodeSlot;
use crate::layout::cache::ArrangedRows;
use crate::layout::cache::measure_snapshot::SubtreeKey;
use crate::layout::drivers;
use crate::layout::drivers::placing::placing_scratch::PlacingScratch;
use crate::layout::engine::LayoutEngine;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::layout_scratch::{ReplayOrigin, RestoreTarget};
use crate::layout::node_measure::{ContentMeasure, NodeMeasure};
use crate::layout::plane_input::PlaneInput;
use crate::layout::plane_layout::PlaneLayout;
use crate::layout::text::text_shape_input::TextShapeInput;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::placed_child::PlacedChild;
use crate::primitives::layout::sizing::SizeSpec;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::text::system::{RunBinding, RunMeasure, TextRunSlot};
use glam::{BVec2, Vec2};
use std::mem;

/// One layer's measure/arrange walk, built per plane by [`LayoutEngine::run`]. `engine` and `out`
/// stay private behind the accessors.
#[derive(Debug)]
pub(crate) struct LayoutPass<'a> {
    engine: &'a mut LayoutEngine,
    input: PlaneInput<'a>,
    out: &'a mut PlaneLayout,
    /// Page position of the inner box whose children are placed. Drivers place in local
    /// coordinates; [`Self::arrange`] adds this once.
    origin: Vec2,
}

/// Where a node arranged into `slot`, in the inner box at page position `origin`, renders. Shared
/// by [`LayoutPass::arrange`] and a translated replay, which keeps the replay bit-exact.
#[inline]
fn place(origin: Vec2, slot: Rect, margin: Spacing) -> Rect {
    Rect {
        min: origin + slot.min,
        size: slot.size,
    }
    .deflated_by(margin)
}

impl<'a> LayoutPass<'a> {
    pub(super) const fn new(
        engine: &'a mut LayoutEngine,
        input: PlaneInput<'a>,
        out: &'a mut PlaneLayout,
    ) -> Self {
        Self {
            engine,
            input,
            out,
            origin: Vec2::ZERO,
        }
    }

    #[inline]
    pub(super) const fn tree(&self) -> &'a Tree {
        self.input.tree
    }

    /// `node`'s box and what it measured to, as a parent places it.
    #[inline]
    pub(super) fn placed(&self, node: NodeId) -> PlacedChild<'a> {
        let tree = self.input.tree;
        PlacedChild {
            layout: &tree.records.layout()[node.idx()],
            bounds: tree.bounds(node),
            measured: Measured {
                size: self.desired(node),
                floor: self.floor(node),
            }
            .with_width_kept(),
            rigid: BVec2::FALSE,
        }
    }
}

impl LayoutPass<'_> {
    #[inline]
    pub(super) fn desired(&self, node: NodeId) -> Size {
        self.engine.scratch.measure.desired[node.idx()]
    }

    #[inline]
    pub(super) fn floor(&self, node: NodeId) -> Size {
        self.engine.scratch.measure.floor[node.idx()]
    }

    #[inline]
    pub(super) fn count_place_call(&mut self, node: NodeId) {
        let widget = self.input.tree.records.widget_id()[node.idx()];
        self.engine.scratch.counters.place_called(widget);
    }

    #[inline]
    pub(super) fn count_measure_call(&mut self, node: NodeId) {
        let widget = self.input.tree.records.widget_id()[node.idx()];
        self.engine.scratch.counters.measure_called(widget);
    }

    #[inline]
    pub(super) const fn placing(&self) -> &PlacingScratch {
        &self.engine.scratch.placing
    }

    #[inline]
    pub(super) const fn placing_mut(&mut self) -> &mut PlacingScratch {
        &mut self.engine.scratch.placing
    }

    /// Content extent of a scroll viewport, written by `viewport::measure` and read by
    /// `Placing::arrange` for a layout beside it.
    #[inline]
    pub(super) fn scroll_content(&self, node: NodeId) -> Size {
        self.out.scroll_content[node.idx()]
    }

    #[inline]
    pub(super) fn set_scroll_content(&mut self, node: NodeId, content: Size) {
        self.out.scroll_content[node.idx()] = content;
    }

    /// Anchor this node and every descendant at a zero-size rect at `anchor`, what a collapsed
    /// subtree gets.
    #[inline]
    pub(super) fn zero_subtree(&mut self, node: NodeId, anchor: Vec2) {
        let start = node.idx();
        self.engine.scratch.local[start] = anchor;
        let end = self.input.tree.subtree_end_of(start);
        collapse(&mut self.out.rect[start..end], self.origin + anchor);
    }

    /// Take `node` away with all in it, as a collapsed subtree, at the corner of its parent's inner
    /// box: a child its panel puts nowhere. To be called in tree order, as [`Self::arrange`] is.
    pub(super) fn put_nowhere(&mut self, node: NodeId) {
        self.zero_subtree(node, Vec2::ZERO);
        let end = self.input.tree.subtree_end_of(node.idx()) as u32;
        self.out.nowhere.push(Span::new(node.0, end - node.0));
    }

    /// Whether `node`, arranged by now, is in a subtree put nowhere.
    pub(super) fn is_nowhere(&self, node: NodeId) -> bool {
        self.out.nowhere.holds(node.idx())
    }

    #[inline]
    pub(super) fn rect(&self, node: NodeId) -> Rect {
        self.out.rect[node.idx()]
    }

    /// Outer intrinsic on `axis` under content-sizing `req`.
    #[inline]
    pub(super) fn intrinsic(&mut self, node: NodeId, axis: Axis, req: LenReq) -> f32 {
        self.intrinsic_pass().single(node, axis, req)
    }

    /// Both content sizes on `axis`.
    #[inline]
    pub(super) fn intrinsic_range(&mut self, node: NodeId, axis: Axis) -> IntrinsicRange {
        self.intrinsic_pass().range(node, axis)
    }

    #[inline]
    const fn intrinsic_pass(&mut self) -> IntrinsicPass<'_> {
        IntrinsicPass::new(self.engine, self.input)
    }

    /// The least this node takes on each axis without breaking a rigid descendant (Fixed widget,
    /// explicit `min_size`, longest unbreakable word). The lower bound `AxisSlot::resolve` clamps
    /// Hug/Fill to. Zero on a Fixed axis, which is not asked about, so a Fixed leaf triggers no
    /// subtree walk.
    fn intrinsic_min(&mut self, node: NodeId, size: SizeSpec) -> Size {
        let asked = !size.fixed_axes();
        let Some(query) = IntrinsicQuery::min_content(asked) else {
            return Size::ZERO;
        };
        let mut pass = self.intrinsic_pass();
        let sizes = pass.query(node, query);
        let least = Size::new(
            sizes.get(Axis::X, LenReq::MinContent),
            sizes.get(Axis::Y, LenReq::MinContent),
        );
        least.select(asked, Size::ZERO)
    }

    /// Bottom-up measure dispatcher; drivers call back here to recurse. Stores each node's
    /// resolved size and floor.
    ///
    /// `available` is margin-inclusive, so a node a negative margin pulls out past its own size is
    /// offered an extent under zero, no lower than that margin. Refused: an offer floored at zero,
    /// which hands such a node the room its margin takes back, and its row overflows by it.
    pub(super) fn measure(&mut self, node: NodeId, available: Size) -> NodeMeasure {
        let tree = self.input.tree;
        let layout = &tree.records.layout()[node.idx()];
        let least = layout.least_offer();
        for axis in [Axis::X, Axis::Y] {
            debug_assert!(
                axis.main(available) >= axis.main(least),
                "{available:?} leaves less than nothing inside the margin {:?}",
                layout.margin
            );
        }
        self.engine.scratch.measure.available[node.idx()] = available;
        // `is_collapsed`, not `!is_visible`: a `Hidden` node keeps its slot, so its extent is still
        // measured. The container-text pass in `LayoutEngine::run` is the opposite: its runs are
        // paint-only.
        if layout.meta.visibility().is_collapsed() {
            self.engine
                .scratch
                .measure
                .set_measured(node.idx(), NodeMeasure::ZERO);
            return NodeMeasure::ZERO;
        }

        if !layout.meta.is_leaf() {
            if let Some(measured) = self.restore(node, available) {
                return measured;
            }
            // `shape_text_runs` trims the rows of a panel that has text, and never sees this one.
            if !tree.container_text.contains(node.idx()) {
                let widget_id = tree.records.widget_id()[node.idx()];
                self.engine.text.trim_rows(widget_id, 0);
            }
        }

        let intrinsic_min = self.intrinsic_min(node, layout.size);

        let slot = NodeSlot::new(layout, tree.bounds(node), available, intrinsic_min);
        let content = drivers::measure(self, node, layout.meta, slot.inner_avail());
        let measured = slot.resolve(content);

        self.engine
            .scratch
            .measure
            .set_measured(node.idx(), measured);

        measured
    }

    /// Last frame's measure of the subtree at `node`, where the same `WidgetId` and subtree hash
    /// hold under `available`; its `desired` and text shapes are restored with it. The offer check
    /// guards a parent resize, since `Hug` and `Fill` read their offer.
    ///
    /// Never inlined, so that a level of nesting costs [`Self::measure`] none of its stack.
    #[inline(never)]
    fn restore(&mut self, node: NodeId, available: Size) -> Option<NodeMeasure> {
        let tree = self.input.tree;
        let key = SubtreeKey {
            widget_id: tree.records.widget_id()[node.idx()],
            subtree_hash: tree.rollups.layout_subtree[node.idx()],
            available,
        };
        let hit = self.engine.cache.try_lookup(key)?;
        self.engine.scratch.counters.cache_hit(key.widget_id);
        let cur_start = node.idx();
        let cur_end = cur_start + hit.rows.len();
        // The subtree hash includes child count, so a mismatch means a broken rollup.
        debug_assert_eq!(cur_end, tree.subtree_end_of(cur_start));
        self.engine.scratch.restore_after_cache_hit(
            &hit,
            RestoreTarget {
                subtree: cur_start..cur_end,
                plane: self.out,
            },
        );
        let root = hit.root;
        self.engine.cache.restores.edit(|count| *count += 1);
        // Recorded under this offer, not the one restored with the subtree: one captured
        // under a stale offer would miss every later lookup.
        self.engine.scratch.measure.available[cur_start] = available;
        Some(root)
    }

    /// A leaf's size: its text, shaped in the offered width.
    pub(super) fn measure_leaf(&mut self, node: NodeId, inner_avail: Size) -> ContentMeasure {
        let runs = TextShapeInput::on_leaf(self.tree(), self.input.interned_text, node);
        self.shape_text_runs(node, inner_avail.w, runs)
    }

    /// Top-down arrange dispatcher. `slot` is the margin-inclusive rect the parent reserved. A
    /// collapsed subtree is zeroed here at its slot, so drivers needn't mention it; only `Placing`,
    /// whose layout knows none, tests for it.
    pub(super) fn arrange(&mut self, node: NodeId, slot: Rect) {
        let tree = self.input.tree;
        let layout = &tree.records.layout()[node.idx()];
        if layout.meta.visibility().is_collapsed() {
            self.zero_subtree(node, slot.min);
            return;
        }
        self.engine.scratch.local[node.idx()] = slot.min;
        let rendered = place(self.origin, slot, layout.margin);
        if layout.meta.is_leaf() {
            self.out.rect[node.idx()] = rendered;
            return;
        }
        let slot_pure = drivers::outside_input(tree, self.out, layout.meta.layout()).is_none();
        if slot_pure && let Some(base) = self.replay_base(node, rendered) {
            self.replay_arranged(node, base, rendered);
            return;
        }
        self.out.rect[node.idx()] = rendered;
        let inner = layout.inner_rect(rendered);
        let parent = mem::replace(&mut self.origin, inner.min);
        drivers::arrange(self, node, layout.meta, inner.size);
        self.origin = parent;
    }

    /// The arena row [`Self::replay_arranged`] copies `node` from: one of a measure-cache hit, whose
    /// size `rendered` has kept, as a new size redistributes `Fill` children. Keyed by `WidgetId`,
    /// so a subtree that moved still replays. One in a subtree put nowhere was not arranged, so it
    /// has none.
    #[inline]
    fn replay_base(&self, node: NodeId, rendered: Rect) -> Option<NonMaxU32> {
        let base = self.engine.scratch.arrange_src[node.idx()]?;
        (self.engine.cache.arranged_size(base.idx())? == rendered.size).then_some(base)
    }

    /// Replay a measure-cache-hit subtree's arranged rects instead of re-running the drivers, from
    /// the arena rows at `base`, which [`Self::replay_base`] found. Sound because arrange's only
    /// output is `out.rect`, `out.nowhere` and the slot origins, and the measure hit proves
    /// authoring and `desired` identical, so arrange is a pure function of the slot. That holds for
    /// drivers whose arrange stays inside their subtree; the caller gates on
    /// [`drivers::outside_input`].
    ///
    /// - **Unchanged** rendered rect: a straight `copy_from_slice`.
    /// - **Translated** (same size, moved origin): each rect is rebuilt from its slot origin with
    ///   the same adds [`Self::arrange`] makes, so it lands bit for bit where a cold arrange does.
    ///
    /// Never inlined, as [`Self::restore`].
    #[inline(never)]
    fn replay_arranged(&mut self, node: NodeId, base: NonMaxU32, rendered: Rect) {
        let tree = self.input.tree;
        let start = node.idx();
        let end = tree.subtree_end_of(start);
        let engine = &mut *self.engine;
        let ArrangedRows {
            rects,
            locals,
            nowhere,
        } = engine.cache.arranged(base.idx(), end - start);
        // The root's own origin is this frame's.
        engine.scratch.local[start + 1..end].copy_from_slice(&locals[1..]);
        self.out.nowhere.extend_moved(nowhere, base.idx(), start);
        let dst = &mut self.out.rect[start..end];
        if rendered.min == rects[0].min {
            engine.scratch.counters.arrange_copied();
            dst.copy_from_slice(rects);
            return;
        }
        engine.scratch.counters.arrange_translated();
        let layouts = tree.records.layout();
        let origins = &mut engine.scratch.replay_origins;
        origins.clear();
        origins.push(ReplayOrigin {
            end,
            origin: layouts[start].inner_rect(rendered).min,
        });
        dst[0] = rendered;
        let mut gone_rows = nowhere.iter().map(|gone| gone.start as usize).peekable();
        let mut i = start + 1;
        while i < end {
            while origins.last().is_some_and(|open| i >= open.end) {
                origins.pop();
            }
            let parent = origins
                .last()
                .expect("the replay root encloses every node")
                .origin;
            let layout = layouts[i];
            let local = locals[i - start];
            let sub_end = tree.subtree_end_of(i);
            let gone = gone_rows.next_if_eq(&(base.idx() + i - start)).is_some();
            if gone || layout.meta.visibility().is_collapsed() {
                collapse(&mut dst[i - start..sub_end - start], parent + local);
                i = sub_end;
                continue;
            }
            // The size is last frame's, unchanged by a translation; `place` gives the corner.
            let size = rects[i - start].size;
            let placed = Rect {
                min: place(parent, Rect { min: local, size }, layout.margin).min,
                size,
            };
            dst[i - start] = placed;
            if sub_end > i + 1 {
                origins.push(ReplayOrigin {
                    end: sub_end,
                    origin: layout.inner_rect(placed).min,
                });
            }
            i += 1;
        }
    }

    /// Copy last frame's container runs of `node` forward instead of shaping them again; `false`
    /// means shape them. Sound for a node of a measure-hit subtree arranged at the width the runs
    /// were shaped against: the hit proves their text and style unchanged, and width is the one
    /// other input.
    pub(super) fn replay_container_text(&mut self, node: NodeId) -> bool {
        let Some(row) = self.engine.scratch.arrange_src[node.idx()] else {
            return false;
        };
        let Some(cached) = self.engine.cache.container_text(row.idx()) else {
            return false;
        };
        if cached.width.to_bits() != self.out.rect[node.idx()].size.w.to_bits() {
            return false;
        }
        let start = self.out.text_shapes.len() as u32;
        self.out.text_shapes.extend_from_slice(cached.shapes);
        self.out.text_spans[node.idx()] = Span::new(start, cached.shapes.len() as u32);
        self.engine.scratch.counters.container_text_replayed();
        true
    }

    /// Shape every text run `runs` yields for `node`, append them to the frame's flat buffer and
    /// stamp the covering span. Returns the largest run's content size, its height as the floor,
    /// and the widths every run answers the same under.
    pub(super) fn shape_text_runs<'t>(
        &mut self,
        node: NodeId,
        available_w: f32,
        runs: impl Iterator<Item = TextShapeInput<'t>>,
    ) -> ContentMeasure {
        let widget_id = self.input.tree.records.widget_id()[node.idx()];
        let span_start = self.out.text_shapes.len() as u32;
        let mut size = Size::ZERO;
        let mut stable_from_w = 0.0f32;
        for text in runs {
            let run = self.shape_text(widget_id, &text, available_w);
            size = size.max(text.wrap.content_size(run.shaped.extent.size));
            stable_from_w = stable_from_w.max(run.stable_from_w);
        }
        let span_len = self.out.text_shapes.len() as u32 - span_start;
        self.out.text_spans[node.idx()] = Span {
            start: span_start,
            len: span_len,
        };
        // Only this node knows the count it just recorded, so it drops the reuse rows above it.
        if let Ok(count) = u16::try_from(span_len) {
            self.engine.text.trim_rows(widget_id, count);
        }
        ContentMeasure {
            size,
            floor: Size::new(0.0, size.h),
            stable_from: Size::new(stable_from_w, 0.0),
        }
    }

    fn shape_text(
        &mut self,
        widget_id: WidgetId,
        text: &TextShapeInput<'_>,
        available_w: f32,
    ) -> RunMeasure {
        let slot = TextRunSlot {
            widget_id,
            ordinal: text.ordinal,
        };

        let run = self.engine.text.measure(
            slot,
            text.shape_request(),
            RunBinding {
                wrap: text.wrap,
                halign: text.halign,
                available_width: available_w.is_finite().then_some(available_w),
            },
        );
        self.out.text_shapes.push(run.shaped);
        run
    }
}

/// Zeroes `rects`, each placed at `min`.
fn collapse(rects: &mut [Rect], min: Vec2) {
    rects.fill(Rect {
        min,
        size: Size::ZERO,
    });
}
