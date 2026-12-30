//! Per-plane arena tree: SoA `records` column, sparse side tables, flat shape buffer, and
//! subtree-rollup hashes for cross-frame caches.
//!
//! Noop filtering happens at this tier: `RecordStore::record` drops a draw that paints nothing,
//! and `Tree::open_node` drops `Chrome::is_noop` chrome rows (policy in
//! `paint_sink`).

pub(crate) mod backdrop_entry;
pub(crate) mod extras_idx;
mod grid_def;
pub(crate) mod iter;
pub(crate) mod node_id;
pub(crate) mod node_record;
pub(crate) mod paint_animations;
pub(crate) mod placings;
pub(crate) mod recording_scratch;
mod rollup_inputs;
mod rollup_pass;
pub(crate) mod root_slot;
mod subtree_end;
mod subtree_rollups;
mod tree_fingerprint;

use crate::common::bit_set::BitSet;
use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::panels::layout::Layout;
use crate::panels::measured_children::ChildSettings;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::layout_mode::{GridDefId, LayoutMode, PlacingId};
use crate::primitives::layout::track::Track;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::scene::node::inherited::Inherited;
use crate::scene::node::node_cols::NodeCols;
use crate::scene::node::panel_extras::PanelExtras;
use crate::scene::tree::backdrop_entry::BackdropEntry;
use crate::scene::tree::extras_idx::ExtrasIdx;
use crate::scene::tree::grid_def::GridDef;
use crate::scene::tree::iter::{Child, ChildIter, TreeItems};
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::node_record::{NodeRecord, NodeRecords};
use crate::scene::tree::paint_animations::PaintAnimations;
use crate::scene::tree::placings::{PlacingViewport, Placings};
use crate::scene::tree::recording_scratch::{OpenFrame, RecordingScratch};
#[cfg(debug_assertions)]
use crate::scene::tree::rollup_inputs::RollupCheck;
use crate::scene::tree::rollup_inputs::{RecordedCols, RollupChange, RollupInputs};
use crate::scene::tree::rollup_pass::RollupPass;
use crate::scene::tree::root_slot::RootSlot;
use crate::scene::tree::subtree_end::SubtreeEnd;
use crate::scene::tree::subtree_rollups::SubtreeRollups;
use crate::scene::tree::tree_fingerprint::TreeFingerprint;
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::shapes::Shapes;

/// A single plane's arena. Planes share no storage, so `Recorder::layer` records straight into its
/// destination tree. `records` is in pre-order paint order; reverse iteration is topmost-first.
#[derive(Debug, Default)]
pub struct Tree {
    pub records: NodeRecords,

    pub bounds_table: Vec<BoundsExtras>,
    pub panel_table: Vec<PanelExtras>,
    /// One row per node with chrome or `ClipMode::Rounded`; a rounded clip keeps its row even for
    /// a noop paint so the encoder can read `chrome.radius`.
    pub chrome_table: Vec<ChromeRow>,
    /// The focus ring's stroke for the one chrome row that flags it ([`ChromeRow::ring`]).
    pub focus_ring: LoweredRing,

    pub shapes: Shapes,

    pub(crate) grid_tracks: Vec<Track>,
    pub(crate) grid_defs: Vec<GridDef>,
    /// Side table for [`LayoutMode::Placed`].
    pub(crate) placings: Placings,

    pub roots: Vec<RootSlot>,

    /// Sparse shape-keyed paint animations, cleared in `pre_record`; sampling is a pure function
    /// of `now`, so no timestamps are stored.
    pub paint_animations: PaintAnimations,
    /// The backdrops recorded this frame, in shape order; cleared in `pre_record`.
    pub backdrops: Vec<BackdropEntry>,

    pub rollups: SubtreeRollups,
    pub fingerprint: TreeFingerprint,
    /// Non-leaf owners of direct text shapes that paint; layout shapes their text after arrange.
    pub(crate) container_text: BitSet,
    last_inputs: RollupInputs,
    #[cfg(debug_assertions)]
    rollup_check: RollupCheck,
}

/// What paints behind a node [`Forest::open_node`](crate::scene::forest::Forest::open_node)
/// opens: its chrome, borrowed so a widget doesn't re-copy it, and the focus ring over it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeChrome<'a> {
    pub(crate) chrome: Option<&'a Chrome>,
    /// `LoweredRing::NONE` unless the node shows keyboard focus.
    pub(crate) ring: LoweredRing,
}

impl Tree {
    /// Push `record`, recorded in `frame`, into the shape buffer, and list it among the backdrop
    /// readers when it reads one and its node paints. Returns its index.
    pub(crate) fn push_shape(&mut self, record: ShapeRecord, frame: &OpenFrame) -> u32 {
        let reads_backdrop = record.reads_backdrop();
        let shape_idx = self.shapes.push(record);
        if reads_backdrop && !frame.inherited.invisible {
            self.backdrops.push(BackdropEntry {
                node: frame.node,
                shape_idx,
                row: frame.paint_rows,
            });
        }
        shape_idx
    }

    /// Exclusive pre-order end for node `i`, grid flag stripped. This and the next three take
    /// flat indices, not [`NodeId`]s, since callers walk the pre-order array.
    #[inline]
    pub(crate) const fn subtree_end_of(&self, i: usize) -> usize {
        self.records.subtree_end()[i].end() as usize
    }

    #[inline]
    pub(crate) const fn has_children(&self, i: usize) -> bool {
        self.records.subtree_end()[i].has_children(i)
    }

    #[inline]
    pub(crate) fn parent_of(&self, i: usize) -> Option<NodeId> {
        let parent = self.records.parent()[i];
        (parent != NodeId::NONE).then_some(parent)
    }

    #[inline]
    pub(crate) const fn subtree_has_grid(&self, i: usize) -> bool {
        self.records.subtree_end()[i].has_grid()
    }

    /// Ready the tree for a record pass: the columns the rollups read are swapped out as the last
    /// pass's, the per-pass rows cleared, and the rollups kept for `post_record`.
    pub(crate) fn pre_record(&mut self) {
        let Self {
            records,
            bounds_table,
            panel_table,
            chrome_table,
            focus_ring,
            shapes:
                Shapes {
                    records: shape_records,
                    hashes: shape_hashes,
                },
            grid_tracks,
            grid_defs,
            placings,
            roots,
            paint_animations,
            backdrops,
            rollups: _,
            fingerprint: _,
            container_text: _,
            last_inputs,
            #[cfg(debug_assertions)]
                rollup_check: _,
        } = self;
        last_inputs.take_from(RecordedCols {
            records,
            bounds_table,
            panel_table,
            chrome_table,
            shape_hashes,
            grid_tracks,
            grid_defs,
            placing_defs: &mut placings.defs,
        });
        placings.clear_layouts();
        *focus_ring = LoweredRing::NONE;
        shape_records.clear();
        paint_animations.clear();
        backdrops.clear();
        roots.clear();
    }

    pub(crate) fn post_record(&mut self) {
        debug_assert!(
            self.paint_animations
                .entries
                .last()
                .is_none_or(|entry| entry.shape_idx < self.shapes.records.len() as u32),
            "paint animation shape index exceeds shapes.records",
        );
        let n = self.records.len();
        self.fingerprint.paint_counts =
            paint_counts(self.shapes.records.len(), self.chrome_table.len(), n);
        let change = self.last_inputs.change_to(self);
        self.compute_rollups(change);
        #[cfg(debug_assertions)]
        if change != RollupChange::Structure {
            self.assert_rollups_hold();
        }
        self.last_inputs.note_rolled();
    }

    #[cfg(debug_assertions)]
    fn assert_rollups_hold(&mut self) {
        let mut check = std::mem::take(&mut self.rollup_check);
        std::mem::swap(&mut check.rollups, &mut self.rollups);
        std::mem::swap(&mut check.container_text, &mut self.container_text);
        let cascade_static = self.fingerprint.cascade_static;
        self.compute_rollups(RollupChange::Structure);
        assert_eq!(self.rollups.node, check.rollups.node, "kept node hashes");
        assert_eq!(
            self.rollups.subtree, check.rollups.subtree,
            "kept subtree hashes"
        );
        assert_eq!(
            self.rollups.layout_subtree, check.rollups.layout_subtree,
            "kept layout subtree hashes",
        );
        // By bits set: `clear` keeps a bit set's length, so equal owner sets can differ.
        assert!(
            self.container_text.ones().eq(check.container_text.ones()),
            "kept container text",
        );
        assert_eq!(
            self.fingerprint.cascade_static, cascade_static,
            "kept cascade static"
        );
        self.rollup_check = check;
    }

    /// Bring the rollups up to date after `change`: none of them, the changed nodes' and their
    /// ancestors', or all.
    fn compute_rollups(&mut self, change: RollupChange) {
        let n = self.records.len();
        if change == RollupChange::Structure {
            self.rollups.reset_for(n);
            self.container_text.clear();
            self.container_text.grow(n);
        }
        let SubtreeRollups {
            node,
            subtree,
            layout_subtree,
        } = &mut self.rollups;
        let mut pass = RollupPass {
            records: &self.records,
            shapes: &self.shapes,
            bounds_table: &self.bounds_table,
            panel_table: &self.panel_table,
            chrome_table: &self.chrome_table,
            grid_tracks: &self.grid_tracks,
            grid_defs: &self.grid_defs,
            placing_defs: &self.placings.defs,
            node,
            subtree,
            layout_subtree,
            container_text: &mut self.container_text,
        };
        match change {
            RollupChange::Nothing => {}
            RollupChange::Values => {
                let changed = self.last_inputs.changed_nodes(
                    &self.records,
                    &self.panel_table,
                    &self.chrome_table,
                    &self.shapes.hashes,
                );
                for i in changed {
                    pass.roll_up(i);
                }
            }
            RollupChange::Structure => {
                let mut cascade_static = Hasher::new();
                for i in (0..n).rev() {
                    pass.hash_cascade_static(i, &mut cascade_static);
                    pass.roll_up(i);
                }
                self.fingerprint.cascade_static = ContentHash::finish(&cascade_static);
            }
        }
    }

    pub(crate) fn push_placing<L: Layout>(
        &mut self,
        viewport: Option<PlacingViewport>,
        layout: L,
    ) -> PlacingId {
        self.placings.push(viewport, layout)
    }

    pub(crate) fn push_grid_def(&mut self, rows: &[Track], cols: &[Track]) -> GridDefId {
        let id = GridDefId::from_idx(self.grid_defs.len());
        self.grid_tracks.reserve(rows.len() + cols.len());
        let row_start = self.grid_tracks.len();
        self.grid_tracks.extend_from_slice(rows);
        let col_start = self.grid_tracks.len();
        self.grid_tracks.extend_from_slice(cols);
        self.grid_defs.push(GridDef {
            rows: Span::try_from(row_start..col_start).unwrap(),
            cols: Span::try_from(col_start..self.grid_tracks.len()).unwrap(),
            spans_rows: false,
            spans_cols: false,
        });
        id
    }

    /// Push a node's columns under the open node (or as a new root if none is open) and make it
    /// the tip. Roots stamp `scratch.pending` onto the new `RootSlot`.
    ///
    /// A node with no chrome and no ring downgrades `ClipMode::Rounded` to `Rect`. With chrome,
    /// `Rounded` keeps the row even if `Chrome::is_noop`, so the encoder can read `chrome.radius`.
    #[inline]
    pub(super) fn open_node(
        &mut self,
        scratch: &mut RecordingScratch,
        mut cols: NodeCols,
        node_chrome: NodeChrome<'_>,
        store: &mut RecordStore,
    ) -> NodeId {
        let NodeChrome { chrome, ring } = node_chrome;
        // A ring with no chrome rides an empty one.
        let chrome = chrome.or_else(|| (!ring.is_noop()).then_some(&Chrome::NONE));
        // Overflow is guarded in `SubtreeEnd::new_open` (31-bit arena ceiling).
        let new_id = NodeId(self.records.len() as u32);

        let parent_frame = scratch.open_frames.last().copied();

        if parent_frame.is_none() {
            let pending = scratch.pending;
            self.roots.push(RootSlot {
                first_node: new_id,
                placement: pending.map(|pending| pending.placement),
                layer: pending.map_or(Layer::Main, |pending| pending.layer),
            });
            // The whole overlay takes what the scope it was raised from holds: disabled, or gone
            // with its layout, paint and hits.
            let inherited = pending.map_or(Inherited::ROOT, |pending| pending.inherited);
            if inherited.disabled {
                cols.attrs.set_disabled(true);
            }
            if inherited.invisible {
                cols.layout.meta = cols.layout.meta.with_visibility(Visibility::Collapsed);
            }
        }
        // A rounded clip with no radius is a plain scissor; only here are the request and the
        // chrome both visible.
        if cols.attrs.clip_mode() == ClipMode::Rounded
            && chrome.is_none_or(|chrome| chrome.corners.is_approx_zero())
        {
            cols.attrs.set_clip(ClipMode::Rect);
        }
        // Decoded once; `meta` is immutable past `cols` except `padding`.
        let mode = LayoutMode::from(cols.layout.meta);
        match mode {
            LayoutMode::Grid(id) => debug_assert!(
                id.idx() < self.grid_defs.len(),
                "LayoutMode::Grid id {id:?} references no grid_def — only Grid::show should push grid nodes",
            ),
            LayoutMode::Placed(id) => self
                .placings
                .def(id)
                .check_parent(parent_frame.map(|f| f.node)),
            _ => {}
        }

        let mut node_extras = ExtrasIdx::default();
        if !cols.bounds.is_default() {
            node_extras.bounds = Some(NonMaxU32::from_idx(self.bounds_table.len()));
            self.bounds_table.push(cols.bounds);
            // A spanning cell is never the default one, so a node of default bounds skips this.
            if let Some(def) = parent_frame.and_then(|f| f.grid) {
                let cell = cols.bounds.grid;
                let def = &mut self.grid_defs[def.idx()];
                def.spans_rows |= cell.row_span().get() > 1;
                def.spans_cols |= cell.col_span().get() > 1;
            }
        }
        if !cols.panel.is_default() {
            node_extras.panel = Some(NonMaxU32::from_idx(self.panel_table.len()));
            self.panel_table.push(cols.panel);
        }
        if let Some(chrome) = chrome {
            // A border paints inside the arranged rect, so `padding` grows by it here, and the
            // `LayoutCore` hash invalidates `MeasureCache` when it shifts.
            cols.layout.padding = chrome.content_inset(cols.layout.padding);
            // Mirrors the noop gate of `RecordStore::record`.
            let needs_chrome_row = !chrome.is_noop()
                || !ring.is_noop()
                || matches!(cols.attrs.clip_mode(), ClipMode::Rounded);
            if needs_chrome_row {
                let row = store.lower_chrome(chrome, ring);
                if row.ring {
                    self.focus_ring = ring;
                }
                node_extras.chrome = Some(NonMaxU32::from_idx(self.chrome_table.len()));
                self.chrome_table.push(row);
            }
        }
        // Stamp the self-Grid bit now so `close_node` skips a `layout[i].meta` read.
        let init_end = SubtreeEnd::new_open(new_id.0, matches!(mode, LayoutMode::Grid(_)));
        self.records.push(NodeRecord {
            widget_id: cols.widget_id,
            shape_span: Span::new(self.shapes.records.len() as u32, 0),
            subtree_end: init_end,
            parent: parent_frame.map_or(NodeId::NONE, |f| f.node),
            layout: cols.layout,
            attrs: cols.attrs,
            extras: node_extras,
        });
        let inherited = parent_frame
            .map_or(Inherited::ROOT, |f| f.inherited)
            .child(cols.attrs, cols.layout.meta.visibility());
        // The child adds one marker row to the parent's paint span.
        if let Some(parent) = scratch.open_frames.last_mut() {
            parent.paint_rows += 1;
        }
        scratch.open_frames.push(OpenFrame {
            node: new_id,
            grid: match mode {
                LayoutMode::Grid(def) => Some(def),
                _ => None,
            },
            inherited,
            paint_rows: u32::from(node_extras.chrome.is_some()),
        });
        new_id
    }

    pub(super) fn close_node(&mut self, scratch: &mut RecordingScratch) {
        let popped = scratch
            .open_frames
            .pop()
            .expect("close_node called with no open node");
        let closing = popped.node;

        let i = closing.idx();
        let shapes_len = self.shapes.records.len() as u32;
        let shapes = &mut self.records.cols_mut().shape_span[i];
        shapes.len = shapes_len - shapes.start;

        // The paint-row stream is counted at record time (`OpenFrame::paint_rows`) and re-derived
        // at cascade time by `compute_paint_rect`; nothing ties the two, so compare them here.
        debug_assert_eq!(
            popped.paint_rows,
            u32::from(self.chrome(closing).is_some())
                + TreeItems::new(&self.records, &self.shapes.records, closing).count() as u32,
            "paint-row count drifted from the cascade's row stream at node {i}",
        );

        // `subtree_end[i]` already says whether the subtree contains a Grid: self-Grid stamped at
        // open, descendants merged up at close.
        let child_end = self.records.subtree_end()[i];

        if let Some(parent) = scratch.open_frames.last().map(|f| f.node) {
            let parent_idx = parent.idx();
            self.records.cols_mut().subtree_end[parent_idx].merge_child(child_end);
        }
    }

    pub const fn children(&self, parent: NodeId) -> ChildIter<'_> {
        ChildIter::new(&self.records, parent)
    }

    pub(crate) fn active_children(&self, parent: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(parent).filter_map(Child::active)
    }

    /// This node's direct shapes interleaved with its immediate children, in record order.
    /// `RollupPass` and `close_node` use `TreeItems::new`, holding a `&mut` on a field.
    pub fn tree_items(&self, node: NodeId) -> TreeItems<'_> {
        TreeItems::new(&self.records, &self.shapes.records, node)
    }

    /// This node's raw transform: `None` for non-panel nodes and identity. Use
    /// [`Self::anchored_transform`].
    #[inline]
    fn transform_of(&self, id: NodeId) -> Option<TranslateScale> {
        self.records.extras()[id.idx()]
            .panel
            .map(|s| self.panel_table[s.idx()].transform)
            .filter(|t| !t.is_identity())
    }

    /// This node's transform, anchored so its scale pivots about the panel's own origin instead of
    /// the plane's `(0, 0)`; `rect` is the arranged rect. Cascade and encoder must both use this,
    /// or a scaled panel's body drifts from its damage rect.
    #[inline]
    pub fn anchored_transform(&self, id: NodeId, rect: Rect) -> Option<TranslateScale> {
        self.transform_of(id).map(|t| t.anchored_at(rect.min))
    }

    /// The corners of `id`'s rounded clip, on its [`LayoutCore::inner_rect`] mask, `rect` being the
    /// arranged rect; `None` for a node that clips otherwise or not at all. The encoder cuts by
    /// them and the cascade hashes them, so what paints and what damage compares are one shape.
    ///
    /// [`LayoutCore::inner_rect`]: crate::primitives::layout::layout_core::LayoutCore::inner_rect
    #[inline]
    pub fn rounded_corners(&self, id: NodeId, rect: Rect) -> Option<Corners> {
        if self.records.attrs()[id.idx()].clip_mode() != ClipMode::Rounded {
            return None;
        }
        let painted = self
            .chrome(id)
            .expect("ClipMode::Rounded without chrome row — open_node invariant violated")
            .corners;
        let padding = self.records.layout()[id.idx()].padding;
        Some(painted.deflated_by(rect.size, padding))
    }

    #[inline]
    pub fn bounds(&self, id: NodeId) -> &BoundsExtras {
        self.records.extras()[id.idx()]
            .bounds
            .map_or(&BoundsExtras::DEFAULT, |s| &self.bounds_table[s.idx()])
    }

    /// What `id` was set to, as the layout of its parent reads it.
    #[inline]
    pub(crate) fn child_settings(&self, id: NodeId) -> ChildSettings<'_> {
        ChildSettings {
            core: &self.records.layout()[id.idx()],
            bounds: self.bounds(id),
        }
    }

    #[inline]
    pub fn panel(&self, id: NodeId) -> &PanelExtras {
        self.records.extras()[id.idx()]
            .panel
            .map_or(&PanelExtras::DEFAULT, |s| &self.panel_table[s.idx()])
    }

    pub fn chrome(&self, id: NodeId) -> Option<&ChromeRow> {
        self.records.extras()[id.idx()]
            .chrome
            .map(|s| &self.chrome_table[s.idx()])
    }
}

fn paint_counts(shapes: usize, chrome_rows: usize, nodes: usize) -> ContentHash {
    ContentHash::of((shapes, chrome_rows, nodes))
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::scene::tree::iter::TreeItem;
    use crate::scene::tree::*;

    impl Tree {
        /// Direct shapes of `node`, including parent-pushed sub-rects between children.
        pub fn shapes_of(&self, node: NodeId) -> impl Iterator<Item = &ShapeRecord> + '_ {
            self.tree_items(node).filter_map(|item| match item {
                TreeItem::ShapeRecord(_, s) => Some(s),
                TreeItem::Child(_) => None,
            })
        }
    }
}
