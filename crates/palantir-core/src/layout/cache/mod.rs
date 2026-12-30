//! Cross-frame measure cache with one whole-tree snapshot per frame. Measure
//! reads only the previous snapshot; the completed layout is materialized once
//! in pre-order, so each node, word a panel kept and shaped text run is retained
//! once.
//!
//! The snapshot is a copy of the engine's columns, taken on a frame that
//! rebuilds it. Refused: measure and arrange writing the snapshot columns in
//! place, which moves every reader of `FrameLayout` onto forest-wide columns to save
//! the copy, about 1 % of a resizing frame (2026-10-28, `sample` on
//! `integration/frame/cpu/resizing`).

pub(crate) mod measure_snapshot;
mod node_arenas;

use crate::common::content_hash::ContentHash;
use crate::common::counters::BenchOnly;
use crate::common::span::Span;
use crate::layout::cache::measure_snapshot::{MeasureSnapshot, SubtreeDesc, SubtreeKey};
use crate::layout::cache::node_arenas::NodeArenas;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::kept_pool::KeptPool;
use crate::layout::measure_cols::{MeasureCols, UNMEASURED, same_offer};
use crate::layout::node_measure::NodeMeasure;
use crate::layout::node_runs::NodeRuns;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::scene::tree::Tree;
use crate::text::shaped_text::ShapedText;
use glam::Vec2;
use std::mem;
use std::ops::Range;

/// Last frame's measure of one subtree, as a hit restores it: the arena rows it takes, each
/// column of which holds the subtree's nodes in pre-order.
#[derive(Debug)]
pub(super) struct CachedSubtree<'a> {
    pub(super) root: NodeMeasure,
    pub(super) rows: Range<usize>,
    pub(super) measure: &'a MeasureCols,
    pub(super) scroll_content: &'a [Size],
    pub(super) text: NodeRuns<'a, ShapedText>,
    pub(super) kept: NodeRuns<'a, u32>,
}

/// A container's paint-only runs as last frame shaped them, and the width it was arranged to.
#[derive(Clone, Copy, Debug)]
pub(super) struct CachedContainerText<'a> {
    pub(super) width: f32,
    pub(super) shapes: &'a [ShapedText],
}

/// A subtree's arrange as last frame captured it: each node's rect and its
/// slot origin in its parent's inner box, with the rows of the subtrees in it put nowhere.
#[derive(Debug)]
pub(super) struct ArrangedRows<'a> {
    pub(super) rects: &'a [Rect],
    pub(super) locals: &'a [Vec2],
    pub(super) nowhere: &'a [Span],
}

/// The engine's columns for one laid-out tree, as [`MeasureCache::capture_tree`] appends them:
/// what measure left, the plane's output, each node's slot origin, and what the panels kept.
#[derive(Clone, Copy, Debug)]
pub(super) struct CaptureTreeInput<'a> {
    pub(super) measure: &'a MeasureCols,
    pub(super) layout: &'a PlaneLayout,
    pub(super) local: &'a [Vec2],
    pub(super) kept: &'a KeptPool,
}

#[derive(Debug, Default)]
pub struct MeasureCache {
    pub prev: MeasureSnapshot,
    pub cur: MeasureSnapshot,
    /// By node of the tree captured last, the text shapes of its subtree in `cur`.
    text_bounds: Vec<Span>,
    /// By node of the tree captured last, the words its subtree kept in `cur`.
    kept_bounds: Vec<Span>,
    /// Snapshot-map rebuilds so far, so a test can prove the reuse gate in [`Self::end_frame`]
    /// fires and busts. Accumulates; readers take a delta.
    pub snapshot_rebuilds: BenchOnly<u32>,
    /// Subtrees measure restored from the snapshot so far, for a bench to tell its arms apart; a
    /// test reads which in `LayoutCounters::cache_hits`.
    pub restores: BenchOnly<u32>,
}

impl MeasureCache {
    pub(super) fn begin_frame(&mut self) {
        self.cur.clear_capture();
    }

    /// Whether last frame's capture holds a node for each of `nodes`, the forest's: a capture
    /// that a font load or no frame emptied holds none.
    pub(super) fn holds_nodes(&self, nodes: usize) -> bool {
        self.prev.nodes.measure.len() == nodes
    }

    /// The size last frame arranged the node captured at `row` to; `None` where it arranged none,
    /// in a subtree put nowhere.
    #[inline]
    pub(super) fn arranged_size(&self, row: usize) -> Option<Size> {
        let NodeArenas { rect, nowhere, .. } = &self.prev.nodes;
        (!nowhere.holds(row)).then(|| rect[row].size)
    }

    /// Last frame's arrange of a subtree of `len` nodes whose capture starts at `base`, itself
    /// put somewhere.
    pub(super) fn arranged(&self, base: usize, len: usize) -> ArrangedRows<'_> {
        let nodes = base..base + len;
        let NodeArenas {
            rect,
            local,
            nowhere,
            ..
        } = &self.prev.nodes;
        ArrangedRows {
            nowhere: nowhere.within(nodes.clone()),
            rects: &rect[nodes.clone()],
            locals: &local[nodes],
        }
    }

    /// Last frame's measure of the subtree `key` names, if its authoring is
    /// unchanged and it holds under `key.available`: per axis, the offer it was
    /// measured at, bit for bit, or any finite offer past [`NodeMeasure::stable_from`].
    #[inline]
    pub(super) fn try_lookup(&self, key: SubtreeKey) -> Option<CachedSubtree<'_>> {
        let snap = self.prev.desc(key.widget_id)?;
        if snap.subtree_hash != key.subtree_hash {
            return None;
        }
        let available = key.available;
        let rows = snap.nodes.range();
        let measure = &self.prev.nodes.measure;
        let root = measure.measured(rows.start);
        let stable_from = root.stable_from;
        let holds = |measured_at: f32, offer: f32, from: f32| {
            measured_at.to_bits() == offer.to_bits() || (offer.is_finite() && offer >= from)
        };
        if !(holds(snap.available.w, available.w, stable_from.w)
            && holds(snap.available.h, available.h, stable_from.h))
        {
            return None;
        }
        Some(CachedSubtree {
            root,
            measure,
            scroll_content: &self.prev.nodes.scroll_content[rows.clone()],
            text: NodeRuns {
                spans: &self.prev.nodes.text_spans[rows.clone()],
                entries: &self.prev.text_shapes[snap.text_shapes.range()],
                base: snap.text_shapes.start,
            },
            kept: NodeRuns {
                spans: &self.prev.nodes.kept[rows.clone()],
                entries: &self.prev.kept[snap.kept.range()],
                base: snap.kept.start,
            },
            rows,
        })
    }

    /// Last frame's content sizes of `widget_id`'s subtree root; `None` unless its authoring is
    /// unchanged.
    #[inline]
    pub(super) fn root_intrinsics(
        &self,
        widget_id: WidgetId,
        subtree_hash: ContentHash,
    ) -> Option<&IntrinsicSizes> {
        let snap = self.prev.desc(widget_id)?;
        (snap.subtree_hash == subtree_hash)
            .then(|| &self.prev.nodes.measure.intrinsics[snap.nodes.start as usize])
    }

    pub(super) fn capture_tree(&mut self, tree: &Tree, input: CaptureTreeInput<'_>) {
        let CaptureTreeInput {
            measure,
            layout,
            local,
            kept,
        } = input;
        let PlaneLayout {
            rect,
            scroll_content,
            text_shapes,
            text_spans,
            nowhere,
            ..
        } = layout;
        let available = &measure.available;
        let node_count = tree.records.len();
        // Debug only: column-length agreement is an engine invariant, and this
        // runs once per plane per frame.
        debug_assert_eq!(measure.len(), node_count);
        debug_assert_eq!(rect.len(), node_count);
        debug_assert_eq!(local.len(), node_count);
        debug_assert_eq!(scroll_content.len(), node_count);
        debug_assert_eq!(text_spans.len(), node_count);

        let node_base = self.cur.nodes.measure.len() as u32;

        self.cur.nodes.rect.extend_from_slice(rect);
        self.cur.nodes.local.extend_from_slice(local);
        self.cur
            .nodes
            .nowhere
            .extend_moved(nowhere.as_slice(), 0, node_base as usize);
        // Filled by `capture_container_text` once the container pass has shaped them.
        let containers_len = self.cur.nodes.container_spans.len() + node_count;
        self.cur.nodes.container_spans.resize(containers_len, None);
        self.cur
            .nodes
            .scroll_content
            .extend_from_slice(scroll_content);
        let text = NodeRuns {
            spans: text_spans,
            entries: text_shapes,
            base: 0,
        };
        text.capture(
            tree,
            &mut self.cur.text_shapes,
            &mut self.cur.nodes.text_spans,
            &mut self.text_bounds,
        );
        kept.runs().capture(
            tree,
            &mut self.cur.kept,
            &mut self.cur.nodes.kept,
            &mut self.kept_bounds,
        );

        let layouts = tree.records.layout();
        for idx in 0..node_count {
            if LayoutMode::from(layouts[idx].meta) == LayoutMode::Leaf
                || same_offer(available[idx], UNMEASURED)
            {
                continue;
            }
            let end = tree.subtree_end_of(idx);
            let widget_id = tree.records.widget_id()[idx];
            self.cur.descs.push(SubtreeDesc {
                subtree_hash: tree.rollups.layout_subtree[idx],
                available: available[idx],
                nodes: Span::new(node_base + idx as u32, (end - idx) as u32),
                kept: self.kept_bounds[idx],
                text_shapes: self.text_bounds[idx],
            });
            self.cur.desc_widget_ids.push(widget_id);
        }

        // Copied for every plane, the first included: a swap for the first
        // would leave the engine's scratch columns empty while the
        // container-text pass still runs.
        self.cur.nodes.measure.extend_from(measure);
    }

    /// Append the container runs `layout` holds for `tree`, the tree [`Self::capture_tree`]
    /// captured last, once the container pass has shaped them. One put nowhere shaped none, so it
    /// keeps its `None`: no runs, and not the runs of a container that has none.
    pub(super) fn capture_container_text(&mut self, tree: &Tree, layout: &PlaneLayout) {
        let node_base = self.cur.nodes.measure.len() - tree.records.len();
        for idx in tree.container_text.ones() {
            if layout.nowhere.holds(idx) {
                continue;
            }
            let span = layout.text_spans[idx];
            let start = self.cur.text_shapes.len() as u32;
            self.cur
                .text_shapes
                .extend_from_slice(&layout.text_shapes[span.range()]);
            self.cur.nodes.container_spans[node_base + idx] = Some(Span::new(start, span.len));
        }
    }

    /// Last frame's container runs of the node at arena row `row`, with the width it was
    /// arranged to, which they were shaped against; `None` where last frame shaped none.
    pub(super) fn container_text(&self, row: usize) -> Option<CachedContainerText<'_>> {
        let nodes = &self.prev.nodes;
        let span = nodes.container_spans[row]?;
        Some(CachedContainerText {
            width: nodes.rect[row].size.w,
            shapes: &self.prev.text_shapes[span.range()],
        })
    }

    pub(super) fn end_frame(&mut self) {
        if self.cur.refresh_desc_by_id() {
            self.snapshot_rebuilds.edit(|count| *count += 1);
        }
        mem::swap(&mut self.prev, &mut self.cur);
    }

    /// Force a cold start: both buffers forget everything. A font load changes none of the
    /// inputs the other invalidations check (see `TextSystem::sync_fonts`).
    pub fn forget_all(&mut self) {
        self.prev.forget_all();
        self.cur.forget_all();
    }
}

/// What the measure-cache tests reach.
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::layout::cache::MeasureCache;
    use crate::primitives::geometry::size::Size;

    impl MeasureCache {
        /// Last frame's measured `desired` column.
        pub fn captured_desired(&self) -> &[Size] {
            &self.prev.nodes.measure.desired
        }

        /// Last frame's `available` column, what each node was offered.
        pub fn captured_available(&self) -> &[Size] {
            &self.prev.nodes.measure.available
        }
    }
}
