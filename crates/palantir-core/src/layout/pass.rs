//! [`LayoutPass`]: what one plane's measure and arrange read and write, and the recursion over it.

use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::common::tracy;
use crate::layout::axis_slot::NodeSlot;
use crate::layout::cache::measure_snapshot::{ArrangedRows, SubtreeKey};
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::layout_scratch::{LayoutScratch, ReplayOrigin};
use crate::layout::node_measure::{ContentMeasure, NodeMeasure};
use crate::layout::panel_run::PanelRun;
use crate::layout::plane_layout::PlaneLayout;
use crate::layout::viewport;
use crate::panels::place_ctx::PlaceRoom;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::placed_child::PlacedChild;
use crate::primitives::layout::sizing::SizeSpec;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::root_slot::RootSlot;
use crate::text::recorded_run::RecordedRun;
use glam::{BVec2, Vec2};
use std::mem;

/// The measure and arrange of one plane: it asks for content sizes, and writes the plane's output.
#[derive(Debug)]
pub(crate) struct LayoutPass<'a> {
    intrinsics: IntrinsicPass<'a>,
    out: &'a mut PlaneLayout,
    /// Page position of the inner box whose children are placed. A layout places in local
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
    pub(super) const fn new(intrinsics: IntrinsicPass<'a>, out: &'a mut PlaneLayout) -> Self {
        Self {
            intrinsics,
            out,
            origin: Vec2::ZERO,
        }
    }

    #[inline]
    pub(super) const fn tree(&self) -> &'a Tree {
        self.intrinsics.tree
    }

    /// The content sizes of any node of the plane.
    #[inline]
    pub(super) const fn intrinsics(&mut self) -> &mut IntrinsicPass<'a> {
        &mut self.intrinsics
    }

    /// Lays out the subtree at `root` on `surface`, and answers the slot it was arranged into.
    pub(super) fn lay_out_root(&mut self, root: &RootSlot, surface: Rect) -> Rect {
        let node = root.first_node;
        let available = root.available(surface);
        // Per root, so the zone budget stays flat.
        {
            tracy::zone!("Layout::measure");
            self.measure(node, available);
        }
        let size = self.placed(node).arrange_size(available);
        // Overlay policies need the current measured body, not a retained response rect.
        let slot = Rect {
            min: root.origin(size, surface),
            size,
        };
        {
            tracy::zone!("Layout::arrange");
            self.arrange(node, slot);
        }
        slot
    }

    /// Shapes the text of the plane's containers. It adds to no size, and its wrap width exists only
    /// once they are arranged.
    pub(super) fn shape_container_text(&mut self) {
        let tree = self.intrinsics.tree;
        let layouts = tree.cur.nodes.layout();
        for idx in tree.rollups.container_text.ones() {
            let node = NodeId(idx as u32);
            if self.out.nowhere.holds(idx) {
                continue;
            }
            if self.holds_container_text(node) {
                self.intrinsics.scratch.counters.container_text_replayed();
                continue;
            }
            // The inner box `arrange` places children in.
            let available_w = layouts[idx].inner_rect(self.out.rect[idx]).size.w;
            let runs = tree.container_text_runs(node, self.intrinsics.interned_text);
            self.shape_text_runs(node, available_w, runs);
        }
    }

    /// `node`'s box and what it measured to, as a parent places it.
    #[inline]
    fn placed(&self, node: NodeId) -> PlacedChild<'a> {
        let tree = self.intrinsics.tree;
        PlacedChild {
            settings: tree.cur.settings(node),
            measured: self.measured(node),
            rigid: BVec2::FALSE,
        }
    }
}

impl LayoutPass<'_> {
    /// What `node` measured to, as a parent places by it.
    #[inline]
    pub(super) fn measured(&self, node: NodeId) -> Measured {
        let cols = &self.intrinsics.scratch.measure;
        Measured {
            size: cols.desired[node.idx()],
            floor: cols.floor[node.idx()],
        }
        .with_width_kept()
    }

    #[inline]
    pub(super) fn count_place_call(&mut self, node: NodeId) {
        let widget = self.intrinsics.tree.cur.nodes.widget_id()[node.idx()];
        self.intrinsics.scratch.counters.place_called(widget);
    }

    #[inline]
    pub(super) fn count_measure_call(&mut self, node: NodeId) {
        let widget = self.intrinsics.tree.cur.nodes.widget_id()[node.idx()];
        self.intrinsics.scratch.counters.measure_called(widget);
    }

    #[inline]
    pub(super) const fn scratch(&self) -> &LayoutScratch {
        self.intrinsics.scratch
    }

    #[inline]
    pub(super) const fn scratch_mut(&mut self) -> &mut LayoutScratch {
        self.intrinsics.scratch
    }

    /// Anchor this node and every descendant at a zero-size rect at `anchor`, what a collapsed
    /// subtree gets.
    #[inline]
    pub(super) fn zero_subtree(&mut self, node: NodeId, anchor: Vec2) {
        let start = node.idx();
        self.intrinsics.scratch.local[start] = anchor;
        let end = self.intrinsics.tree.subtree_end_of(start);
        collapse(&mut self.out.rect[start..end], self.origin + anchor);
    }

    /// Take `node` away with all in it, as a collapsed subtree, at the corner of its parent's inner
    /// box: a child its panel puts nowhere. To be called in tree order, as [`Self::arrange`] is.
    pub(super) fn put_nowhere(&mut self, node: NodeId) {
        self.zero_subtree(node, Vec2::ZERO);
        let end = self.intrinsics.tree.subtree_end_of(node.idx()) as u32;
        self.out.nowhere.push(Span::new(node.0, end - node.0));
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
        let sizes = self.intrinsics.query(node, query);
        let least = Size::new(
            sizes.get(Axis::X, LenReq::MinContent),
            sizes.get(Axis::Y, LenReq::MinContent),
        );
        least.select(asked, Size::ZERO)
    }

    /// Bottom-up; the layout of a panel calls back here to recurse. Stores each node's
    /// resolved size and floor.
    ///
    /// `available` is margin-inclusive, so a node a negative margin pulls out past its own size is
    /// offered an extent under zero, no lower than that margin. Refused: an offer floored at zero,
    /// which hands such a node the room its margin takes back, and its row overflows by it.
    pub(super) fn measure(&mut self, node: NodeId, available: Size) -> NodeMeasure {
        let tree = self.intrinsics.tree;
        let layout = &tree.cur.nodes.layout()[node.idx()];
        let least = layout.least_offer();
        for axis in [Axis::X, Axis::Y] {
            debug_assert!(
                axis.main(available) >= axis.main(least),
                "{available:?} leaves less than nothing inside the margin {:?}",
                layout.margin
            );
        }
        self.intrinsics.scratch.measure.available[node.idx()] = available;
        // `is_collapsed`, not `!is_visible`: a `Hidden` node keeps its slot, so its extent is still
        // measured. `Self::shape_container_text` is the opposite: its runs are paint-only.
        if layout.meta.visibility().is_collapsed() {
            self.intrinsics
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
            if !tree.rollups.container_text.contains(node.idx()) {
                let widget_id = tree.cur.nodes.widget_id()[node.idx()];
                self.intrinsics.text.trim_rows(widget_id, 0);
            }
        }

        let intrinsic_min = self.intrinsic_min(node, layout.size);

        let slot = NodeSlot::new(tree.cur.settings(node), available, intrinsic_min);
        let pans = layout.meta.pans();
        let room = viewport::room(pans, slot.inner_avail());
        let mut content = match PanelRun::new(tree, node) {
            Some(run) => run.measure(self, room),
            None => self.measure_leaf(node, room),
        };
        if pans.is_any() {
            self.out.scroll_content[node.idx()] = viewport::content(content.size);
            content = viewport::shown(pans, content);
        }
        let measured = slot.resolve(content);

        self.intrinsics
            .scratch
            .measure
            .set_measured(node.idx(), measured);

        measured
    }

    /// Last frame's measure of the subtree at `node`, where the same `WidgetId` and subtree hash
    /// hold under `available`; its `desired` and text runs are restored with it. The offer check
    /// guards a parent resize, since `Hug` and `Fill` read their offer.
    ///
    /// Never inlined, so that a level of nesting costs [`Self::measure`] none of its stack.
    #[inline(never)]
    fn restore(&mut self, node: NodeId, available: Size) -> Option<NodeMeasure> {
        let tree = self.intrinsics.tree;
        let key = SubtreeKey::of(tree, node);
        let hit = self.intrinsics.last.subtree(key)?;
        let root = hit.measured_in(available)?;
        // The subtree hash includes child count, so a mismatch means a broken rollup.
        debug_assert_eq!(
            node.idx() + hit.node_count(),
            tree.subtree_end_of(node.idx())
        );
        self.intrinsics.scratch.counters.cache_hit(key.widget_id);
        hit.restore(tree, node, self.intrinsics.scratch, self.out);
        // Recorded under this offer, not the one restored with the subtree: one captured
        // under a stale offer would miss every later lookup.
        self.intrinsics.scratch.measure.available[node.idx()] = available;
        Some(root)
    }

    /// A leaf's size: its text, shaped in the offered width.
    ///
    /// Never inlined, as [`Self::restore`].
    #[inline(never)]
    fn measure_leaf(&mut self, node: NodeId, inner_avail: Size) -> ContentMeasure {
        let IntrinsicPass {
            tree,
            interned_text,
            ..
        } = self.intrinsics;
        self.shape_text_runs(
            node,
            inner_avail.w,
            tree.leaf_text_runs(node, interned_text),
        )
    }

    /// Top-down. `slot` is the margin-inclusive rect the parent reserved. A collapsed subtree is
    /// zeroed here at its slot; [`PanelRun`] tests for one too, as a layout knows none.
    pub(super) fn arrange(&mut self, node: NodeId, slot: Rect) {
        let tree = self.intrinsics.tree;
        let layout = &tree.cur.nodes.layout()[node.idx()];
        if layout.meta.visibility().is_collapsed() {
            self.zero_subtree(node, slot.min);
            return;
        }
        self.intrinsics.scratch.local[node.idx()] = slot.min;
        let rendered = place(self.origin, slot, layout.margin);
        let Some(run) = PanelRun::new(tree, node) else {
            self.out.rect[node.idx()] = rendered;
            return;
        };
        // A layout that reads the content of the viewport beside it would replay stale rects.
        let slot_pure = self
            .out
            .content_beside(tree, layout.meta.layout())
            .is_none();
        if slot_pure && let Some(base) = self.replay_base(node, rendered) {
            self.replay_arranged(node, base, rendered);
            return;
        }
        self.out.rect[node.idx()] = rendered;
        let inner = layout.inner_rect(rendered);
        let parent = mem::replace(&mut self.origin, inner.min);
        run.arrange(self, inner.size);
        self.origin = parent;
    }

    /// The room the layout of `node` places in, where the node's inner box is of size `inner`.
    pub(super) fn place_room(&self, node: NodeId, inner: Size) -> PlaceRoom {
        let tree = self.intrinsics.tree;
        let meta = tree.cur.nodes.layout()[node.idx()].meta;
        let scrolled = self.out.scroll_content[node.idx()];
        PlaceRoom {
            size: viewport::inside(meta.pans(), inner, scrolled),
            content: self.out.content_beside(tree, meta.layout()),
        }
    }

    /// The arena row [`Self::replay_arranged`] copies `node` from: one of a measure-cache hit, whose
    /// size `rendered` has kept, as a new size redistributes `Fill` children. Keyed by `WidgetId`,
    /// so a subtree that moved still replays. One in a subtree put nowhere was not arranged, so it
    /// has none.
    #[inline]
    fn replay_base(&self, node: NodeId, rendered: Rect) -> Option<NonMaxU32> {
        let base = self.intrinsics.scratch.arrange_src[node.idx()]?;
        (self.intrinsics.last.arranged_size(base.idx())? == rendered.size).then_some(base)
    }

    /// Replay a measure-cache-hit subtree's arranged rects instead of running its layouts, from
    /// the arena rows at `base`, which [`Self::replay_base`] found. Sound because arrange's only
    /// output is `out.rect`, `out.nowhere` and the slot origins, and the measure hit proves
    /// authoring and `desired` identical, so arrange is a pure function of the slot. That holds for
    /// a layout that reads nothing outside its subtree; the caller gates on
    /// [`PlaneLayout::content_beside`].
    ///
    /// - **Unchanged** rendered rect: a straight `copy_from_slice`.
    /// - **Translated** (same size, moved origin): each rect is rebuilt from its slot origin with
    ///   the same adds [`Self::arrange`] makes, so it lands bit for bit where a cold arrange does.
    ///
    /// Never inlined, as [`Self::restore`].
    #[inline(never)]
    fn replay_arranged(&mut self, node: NodeId, base: NonMaxU32, rendered: Rect) {
        let tree = self.intrinsics.tree;
        let start = node.idx();
        let end = tree.subtree_end_of(start);
        let IntrinsicPass { last, scratch, .. } = &mut self.intrinsics;
        let ArrangedRows {
            rects,
            locals,
            nowhere,
        } = last.arranged(base.idx(), end - start);
        // The root's own origin is this frame's.
        scratch.local[start + 1..end].copy_from_slice(&locals[1..]);
        self.out.nowhere.extend_moved(nowhere, base.idx(), start);
        let dst = &mut self.out.rect[start..end];
        if rendered.min == rects[0].min {
            scratch.counters.arrange_copied();
            dst.copy_from_slice(rects);
            return;
        }
        scratch.counters.arrange_translated();
        let layouts = tree.cur.nodes.layout();
        let origins = &mut scratch.replay_origins;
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

    /// Whether the texts of the container `node` hold as [`Self::restore`] put them back: it is
    /// arranged at the width they were shaped at. The hit proves their text and style unchanged,
    /// and width is the one other input.
    fn holds_container_text(&self, node: NodeId) -> bool {
        let IntrinsicPass { last, scratch, .. } = &self.intrinsics;
        let Some(row) = scratch.arrange_src[node.idx()] else {
            return false;
        };
        let width = self.out.rect[node.idx()].size.w;
        last.container_text_width(row.idx())
            .is_some_and(|shaped_at| shaped_at.to_bits() == width.to_bits())
    }

    /// Shape the text `runs` of `node`. Returns the largest run's content size, its height as the
    /// floor, and the widths every run answers the same under.
    fn shape_text_runs<'t>(
        &mut self,
        node: NodeId,
        available_w: f32,
        runs: impl Iterator<Item = RecordedRun<'t>>,
    ) -> ContentMeasure {
        let IntrinsicPass { tree, text, .. } = &mut self.intrinsics;
        let widget_id = tree.cur.nodes.widget_id()[node.idx()];
        let offered = available_w.is_finite().then_some(available_w);
        let mut count = 0usize;
        let mut size = Size::ZERO;
        let mut stable_from_w = 0.0f32;
        for recorded in runs {
            let run = text.measure(&recorded, offered);
            self.out.runs[recorded.idx as usize] = Some(run.shaped);
            count += 1;
            size = size.max(run.size);
            stable_from_w = stable_from_w.max(run.stable_from_w);
        }
        // Only this node knows the count it just recorded, so it drops the reuse rows above it.
        if let Ok(count) = u16::try_from(count) {
            text.trim_rows(widget_id, count);
        }
        ContentMeasure {
            size,
            floor: Size::new(0.0, size.h),
            stable_from: Size::new(stable_from_w, 0.0),
        }
    }
}

/// Zeroes `rects`, each placed at `min`.
fn collapse(rects: &mut [Rect], min: Vec2) {
    rects.fill(Rect {
        min,
        size: Size::ZERO,
    });
}
