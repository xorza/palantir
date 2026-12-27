//! Per-plane arena tree: SoA `records` column, sparse side tables, flat shape buffer, and
//! subtree-rollup hashes for cross-frame caches.
//!
//! Noop filtering happens at this tier: `RecordStore::record` drops a draw that paints nothing,
//! and `Tree::open_node` drops `Chrome::is_noop` chrome rows (policy in
//! [`paint_sink`](crate::renderer::frontend::paint_sink)).

pub(crate) mod backdrop_entry;
pub(crate) mod extras_idx;
mod grid_def;
pub(crate) mod iter;
pub(crate) mod node_id;
pub(crate) mod node_record;
pub(crate) mod paint_animations;
pub(crate) mod recording_scratch;
pub(crate) mod resolved_scrollbars_def;
mod rollup_inputs;
pub(crate) mod root_slot;
mod subtree_end;
mod subtree_rollups;
mod tree_fingerprint;

use crate::common::bit_set::BitSet;
use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::layout_mode::{GridDefId, LayoutMode, ScrollbarsDefId};
use crate::primitives::layout::track::Track;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::scene::node::bounds_extras::BoundsExtras;
use crate::scene::node::inherited::Inherited;
use crate::scene::node::node_cols::NodeCols;
use crate::scene::node::node_flags::NodeFlags;
use crate::scene::node::panel_extras::PanelExtras;
use crate::scene::tree::backdrop_entry::BackdropEntry;
use crate::scene::tree::extras_idx::ExtrasIdx;
use crate::scene::tree::grid_def::GridDef;
use crate::scene::tree::iter::{Child, ChildIter, TreeItem, TreeItems};
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::node_record::{NodeRecord, NodeRecords};
use crate::scene::tree::paint_animations::PaintAnimations;
use crate::scene::tree::recording_scratch::{OpenFrame, RecordingScratch};
use crate::scene::tree::resolved_scrollbars_def::ResolvedScrollbarsDef;
#[cfg(debug_assertions)]
use crate::scene::tree::rollup_inputs::RollupCheck;
use crate::scene::tree::rollup_inputs::{RecordedCols, RollupInputs};
use crate::scene::tree::root_slot::RootSlot;
use crate::scene::tree::subtree_end::SubtreeEnd;
use crate::scene::tree::subtree_rollups::SubtreeRollups;
use crate::scene::tree::tree_fingerprint::TreeFingerprint;
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::shapes::Shapes;
use std::hash::{Hash, Hasher as _};

/// A single plane's arena. Planes share no storage, so `Recorder::layer` records straight into its
/// destination tree. `records` is in pre-order paint order; reverse iteration is topmost-first.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    pub(crate) records: NodeRecords,

    pub(crate) bounds_table: Vec<BoundsExtras>,
    pub(crate) panel_table: Vec<PanelExtras>,
    /// One row per node with chrome or `ClipMode::Rounded`; a rounded clip keeps its row even for
    /// a noop paint so the encoder can read `chrome.radius`.
    pub(crate) chrome_table: Vec<ChromeRow>,
    /// The focus ring's stroke for the one chrome row that flags it ([`ChromeRow::ring`]).
    pub(crate) focus_ring: LoweredRing,

    pub(crate) shapes: Shapes,

    pub(crate) grid_tracks: Vec<Track>,
    pub(crate) grid_defs: Vec<GridDef>,
    /// Side table for [`LayoutMode::Scrollbars`]; the def is too wide to pack.
    pub(crate) scrollbar_defs: Vec<ResolvedScrollbarsDef>,

    pub(crate) roots: Vec<RootSlot>,

    /// Sparse shape-keyed paint animations, cleared in `pre_record`; sampling is a pure function
    /// of `now`, so no timestamps are stored.
    pub(crate) paint_animations: PaintAnimations,
    /// The backdrops recorded this frame, in shape order; cleared in `pre_record`.
    pub(crate) backdrops: Vec<BackdropEntry>,

    pub(crate) rollups: SubtreeRollups,
    pub(crate) fingerprint: TreeFingerprint,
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
            scrollbar_defs,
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
            scrollbar_defs,
        });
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
        // Unchanged inputs keep their rollups: a compare instead of a hash per node.
        if self.last_inputs.hold_for(self) {
            #[cfg(debug_assertions)]
            self.assert_rollups_hold();
        } else {
            self.roll_up();
        }
        self.last_inputs.note_rolled();
    }

    fn roll_up(&mut self) {
        let n = self.records.len();
        self.rollups.reset_for(n);
        self.container_text.clear();
        self.container_text.grow(n);
        self.compute_rollups();
    }

    #[cfg(debug_assertions)]
    fn assert_rollups_hold(&mut self) {
        let mut check = std::mem::take(&mut self.rollup_check);
        std::mem::swap(&mut check.rollups, &mut self.rollups);
        std::mem::swap(&mut check.container_text, &mut self.container_text);
        let cascade_static = self.fingerprint.cascade_static;
        self.roll_up();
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

    /// Fused reverse-pre-order pass: computes the hash columns and discovers non-leaf
    /// direct-text owners.
    ///
    /// The full hash derives from the layout half (what measure and arrange read) plus chrome and
    /// shape paint hashes, so the measure cache (keyed on the layout half) and cascade/damage
    /// (keyed on the full one) cannot drift. An input layout might read goes in the layout half:
    /// an extra one costs a cache miss, a missing one is a stale layout.
    fn compute_rollups(&mut self) {
        let n = self.records.len();
        let layouts = self.records.layout();
        let attrs = self.records.attrs();
        let shape_hashes = self.shapes.hashes.as_slice();
        let widget_ids = self.records.widget_id();
        let subtree_ends = self.records.subtree_end();
        let extras = self.records.extras();
        let bounds_tab = self.bounds_table.as_slice();
        let panel_tab = self.panel_table.as_slice();
        let chrome_tab = self.chrome_table.as_slice();
        let grid_tracks = &self.grid_tracks;
        let grid_defs = &self.grid_defs;
        let scrollbar_defs = &self.scrollbar_defs;
        let SubtreeRollups {
            node,
            subtree,
            layout_subtree,
        } = &mut self.rollups;
        let container_text = &mut self.container_text;
        let cascade_static = &mut self.fingerprint.cascade_static;
        let node_out = node.as_mut_slice();
        let subtree_out = subtree.as_mut_slice();
        let layout_subtree_out = layout_subtree.as_mut_slice();
        let mut cascade_static_hasher = Hasher::new();

        for i in (0..n).rev() {
            let mut layout_hasher = Hasher::new();
            let mut paint_hasher = Hasher::new();
            layouts[i].hash_with_flags(attrs[i], &mut layout_hasher);
            let node_extras = extras[i];
            // A row that layout reads as defaults hashes as no row, so a node that gains one for
            // its transform or its Tab key keeps its ancestors' measure.
            let tab_idx = if let Some(s) = node_extras.bounds {
                let bounds = &bounds_tab[s.idx()];
                if !bounds.is_layout_default() {
                    bounds.hash_layout(&mut layout_hasher);
                }
                bounds.tab_idx
            } else {
                0
            };
            // The transform moves no rect, so it rides the paint half and the measure cache keeps
            // hitting under a pan; it still dirties `node_hash` (pinned by
            // `self_transform_change_flips_node_hash`).
            let panel = node_extras.panel.map(|s| &panel_tab[s.idx()]);
            if let Some(panel) = panel.filter(|panel| !panel.is_layout_default()) {
                panel.hash_layout(&mut layout_hasher);
            }
            let transformed = panel.filter(|p| !p.transform.is_identity());
            // What the cascade's structural tables are built from: identity, nesting, flag word,
            // visibility and Tab key. The word's last bit says whether a Tab key follows.
            const {
                assert!(
                    (Visibility::Collapsed as u8) < 4,
                    "visibility outgrows its 2-bit field",
                );
                assert!(
                    NodeFlags::WIDTH <= 24,
                    "the flag word outgrows its 24-bit field"
                );
            }
            widget_ids[i].hash(&mut cascade_static_hasher);
            cascade_static_hasher.write_u64(
                Word::new()
                    .u32(subtree_ends[i].end())
                    .u24(attrs[i].bits())
                    .u2(layouts[i].meta.visibility() as u8)
                    .bit(tab_idx != 0)
                    .get(),
            );
            if tab_idx != 0 {
                cascade_static_hasher.write_u16(tab_idx.cast_unsigned());
            }
            // A leading byte says which optional payloads follow, so no stream reads as another's.
            let chrome = node_extras.chrome.map(|s| chrome_tab[s.idx()].hash);
            paint_hasher
                .write_u8(u8::from(chrome.is_some()) | (u8::from(transformed.is_some()) << 1));
            if let Some(hash) = chrome {
                hash.hash(&mut paint_hasher);
            }
            if let Some(panel) = transformed {
                panel.hash_transform(&mut paint_hasher);
            }

            // Walk direct shapes and child markers in record order via `TreeItems`, as the
            // encoder does. A child marker carries the child's `WidgetId` behind a `0xFF`
            // separator, so a reorder flips the hash. Re-keying a child also flips the parent
            // chain, a one-frame cache miss accepted as rare. Children's finalized subtree
            // rollups fold in as they are yielded (visited earlier in reverse pre-order).
            let mut subtree_hasher = Hasher::new();
            let mut layout_subtree_hasher = Hasher::new();
            let mut has_children = false;
            let mut has_direct_text = false;
            for item in TreeItems::new(&self.records, &self.shapes.records, NodeId(i as u32)) {
                match item {
                    TreeItem::ShapeRecord(idx, shape) => {
                        shape_hashes[idx as usize].hash(&mut paint_hasher);
                        if shape.hash_layout_inputs(&mut layout_hasher) {
                            has_direct_text = true;
                        }
                    }
                    TreeItem::Child(c) => {
                        for hasher in [&mut layout_hasher, &mut paint_hasher] {
                            hasher.write_u8(0xFF);
                            widget_ids[c.id.idx()].hash(hasher);
                        }
                        subtree_out[c.id.idx()].hash(&mut subtree_hasher);
                        layout_subtree_out[c.id.idx()].hash(&mut layout_subtree_hasher);
                        has_children = true;
                    }
                }
            }
            let meta = layouts[i].meta;
            let mode = LayoutMode::from(meta);
            if has_direct_text && mode != LayoutMode::Leaf {
                container_text.insert(i);
            }
            // A container run is paint-only, so a node that paints nothing, and every node under
            // it, has no run to shape. A hidden leaf still shapes, as the run gives its slot
            // extent (`LayoutPass::measure` tests `is_collapsed`). Descendants' bits are already
            // set in reverse pre-order.
            if !meta.visibility().is_visible() {
                container_text.remove_range(i..subtree_ends[i].end() as usize);
            }
            // Each mode's payload, which `LayoutCore::hash_with_flags` leaves out; exhaustive, so a
            // new mode states what it hashes. A side-table id is a per-frame index, so its
            // definition is hashed, not the id.
            match mode {
                LayoutMode::Leaf | LayoutMode::ZStack | LayoutMode::Canvas => {}
                LayoutMode::Stack(axis) | LayoutMode::WrapStack(axis) => {
                    axis.hash(&mut layout_hasher);
                }
                LayoutMode::Scroll(axes) => axes.hash(&mut layout_hasher),
                LayoutMode::Grid(id) => {
                    grid_defs[usize::from(id)].hash_visual(grid_tracks, &mut layout_hasher);
                }
                LayoutMode::Scrollbars(id) => {
                    scrollbar_defs[usize::from(id)]
                        .def
                        .hash_visual(&mut layout_hasher);
                }
            }
            let layout_hash = ContentHash::finish(&layout_hasher);
            layout_hash.hash(&mut paint_hasher);
            let node_hash = ContentHash::finish(&paint_hasher);
            node_out[i] = node_hash;

            // A childless subtree is the node alone: its hash is the rollup.
            if has_children {
                node_hash.hash(&mut subtree_hasher);
                layout_hash.hash(&mut layout_subtree_hasher);
                subtree_out[i] = ContentHash::finish(&subtree_hasher);
                layout_subtree_out[i] = ContentHash::finish(&layout_subtree_hasher);
            } else {
                subtree_out[i] = node_hash;
                layout_subtree_out[i] = layout_hash;
            }
        }
        *cascade_static = ContentHash::finish(&cascade_static_hasher);
    }

    pub(crate) fn push_scrollbars_def(&mut self, def: ResolvedScrollbarsDef) -> ScrollbarsDefId {
        let id = ScrollbarsDefId::from_idx(self.scrollbar_defs.len());
        self.scrollbar_defs.push(def);
        id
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
                usize::from(id) < self.grid_defs.len(),
                "LayoutMode::Grid id {id:?} references no grid_def — only Grid::show should push grid nodes",
            ),
            LayoutMode::Scrollbars(id) => debug_assert!(
                usize::from(id) < self.scrollbar_defs.len(),
                "LayoutMode::Scrollbars id {id:?} references no scrollbar_def — only Widget::scrollbar_def installs one",
            ),
            _ => {}
        }

        let mut node_extras = ExtrasIdx::default();
        if !cols.bounds.is_default() {
            node_extras.bounds = Some(NonMaxU32::from_idx(self.bounds_table.len()));
            self.bounds_table.push(cols.bounds);
            // A spanning cell is never the default one, so a node of default bounds skips this.
            if let Some(def) = parent_frame.and_then(|f| f.grid) {
                let cell = cols.bounds.grid;
                let def = &mut self.grid_defs[usize::from(def)];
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
            cols.layout.padding = chrome.fold_padding(cols.layout.padding);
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

    pub(crate) const fn children(&self, parent: NodeId) -> ChildIter<'_> {
        ChildIter::new(&self.records, parent)
    }

    pub(crate) fn active_children(&self, parent: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(parent).filter_map(Child::active)
    }

    /// This node's direct shapes interleaved with its immediate children, in record order.
    /// `compute_rollups` and `close_node` use [`TreeItems::new`], holding a `&mut` on a field.
    pub(crate) fn tree_items(&self, node: NodeId) -> TreeItems<'_> {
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
    pub(crate) fn anchored_transform(&self, id: NodeId, rect: Rect) -> Option<TranslateScale> {
        self.transform_of(id).map(|t| t.anchored_at(rect.min))
    }

    /// The corners of `id`'s rounded clip, on its [`LayoutCore::inner_rect`] mask, `rect` being the
    /// arranged rect; `None` for a node that clips otherwise or not at all. The encoder cuts by
    /// them and the cascade hashes them, so what paints and what damage compares are one shape.
    ///
    /// [`LayoutCore::inner_rect`]: crate::scene::node::layout_core::LayoutCore::inner_rect
    #[inline]
    pub(crate) fn rounded_corners(&self, id: NodeId, rect: Rect) -> Option<Corners> {
        if self.records.attrs()[id.idx()].clip_mode() != ClipMode::Rounded {
            return None;
        }
        let painted = self
            .chrome(id)
            .expect("ClipMode::Rounded without chrome row — open_node invariant violated")
            .corners;
        let padding = self.records.layout()[id.idx()].padding;
        Some(painted.inner(rect.size, padding))
    }

    #[inline]
    pub(crate) fn bounds(&self, id: NodeId) -> &BoundsExtras {
        self.records.extras()[id.idx()]
            .bounds
            .map_or(&BoundsExtras::DEFAULT, |s| &self.bounds_table[s.idx()])
    }

    #[inline]
    pub(crate) fn panel(&self, id: NodeId) -> &PanelExtras {
        self.records.extras()[id.idx()]
            .panel
            .map_or(&PanelExtras::DEFAULT, |s| &self.panel_table[s.idx()])
    }

    pub(crate) fn chrome(&self, id: NodeId) -> Option<&ChromeRow> {
        self.records.extras()[id.idx()]
            .chrome
            .map(|s| &self.chrome_table[s.idx()])
    }
}

fn paint_counts(shapes: usize, chrome_rows: usize, nodes: usize) -> ContentHash {
    ContentHash::of((shapes, chrome_rows, nodes))
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::scene::tree::*;

    impl Tree {
        /// Direct shapes of `node`, including parent-pushed sub-rects between children.
        pub(crate) fn shapes_of(&self, node: NodeId) -> impl Iterator<Item = &ShapeRecord> + '_ {
            self.tree_items(node).filter_map(|item| match item {
                TreeItem::ShapeRecord(_, s) => Some(s),
                TreeItem::Child(_) => None,
            })
        }
    }
}

#[cfg(test)]
mod tests;
