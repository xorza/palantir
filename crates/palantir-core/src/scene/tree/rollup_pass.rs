//! [`RollupPass`]: the authoring hashes of one node at a time, over a tree's recorded columns.

use crate::common::bit_set::BitSet;
use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::track::Track;
use crate::primitives::layout::visibility::Visibility;
use crate::scene::node::bounds_extras::BoundsExtras;
use crate::scene::node::node_flags::NodeFlags;
use crate::scene::node::panel_extras::PanelExtras;
use crate::scene::tree::grid_def::GridDef;
use crate::scene::tree::iter::{TreeItem, TreeItems};
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::node_record::NodeRecords;
use crate::scene::tree::resolved_scrollbars_def::ResolvedScrollbarsDef;
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::shapes::Shapes;
use std::hash::{Hash, Hasher as _};

/// A tree's recorded columns, and what is rolled up from them.
#[derive(Debug)]
pub(super) struct RollupPass<'a> {
    pub(super) records: &'a NodeRecords,
    pub(super) shapes: &'a Shapes,
    pub(super) bounds_table: &'a [BoundsExtras],
    pub(super) panel_table: &'a [PanelExtras],
    pub(super) chrome_table: &'a [ChromeRow],
    pub(super) grid_tracks: &'a [Track],
    pub(super) grid_defs: &'a [GridDef],
    pub(super) scrollbar_defs: &'a [ResolvedScrollbarsDef],
    pub(super) node: &'a mut [ContentHash],
    pub(super) subtree: &'a mut [ContentHash],
    pub(super) layout_subtree: &'a mut [ContentHash],
    pub(super) container_text: &'a mut BitSet,
}

impl RollupPass<'_> {
    /// Hash what the cascade's structural tables are built from of node `i`: identity, nesting,
    /// flag word, visibility and Tab key. The word's last bit says whether a Tab key follows.
    #[inline]
    pub(super) fn hash_cascade_static(&self, i: usize, hasher: &mut Hasher) {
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
        let records = self.records;
        let tab_idx = records.extras()[i]
            .bounds
            .map_or(0, |s| self.bounds_table[s.idx()].tab_idx);
        records.widget_id()[i].hash(hasher);
        hasher.write_u64(
            Word::new()
                .u32(records.subtree_end()[i].end())
                .u24(records.attrs()[i].bits())
                .u2(records.layout()[i].meta.visibility() as u8)
                .bit(tab_idx != 0)
                .get(),
        );
        if tab_idx != 0 {
            hasher.write_u16(tab_idx.cast_unsigned());
        }
    }

    /// Hash node `i` into its columns, and note whether it is a non-leaf owner of direct text. Its
    /// children are rolled up already, so a pass visits them first.
    ///
    /// The full hash derives from the layout half (what measure and arrange read) plus chrome and
    /// shape paint hashes, so the measure cache (keyed on the layout half) and cascade/damage
    /// (keyed on the full one) cannot drift. An input layout might read goes in the layout half:
    /// an extra one costs a cache miss, a missing one is a stale layout.
    // Each of its two loops keeps the columns in registers only with the body inside.
    #[inline(always)]
    pub(super) fn roll_up(&mut self, i: usize) {
        let records = self.records;
        let widget_ids = records.widget_id();
        let core = &records.layout()[i];
        let extras = records.extras()[i];
        let mut layout_hasher = Hasher::new();
        let mut paint_hasher = Hasher::new();
        core.hash_with_flags(records.attrs()[i], &mut layout_hasher);
        // A row that layout reads as defaults hashes as no row, so a node that gains one for its
        // transform or its Tab key keeps its ancestors' measure.
        let bounds = extras.bounds.map(|s| &self.bounds_table[s.idx()]);
        if let Some(bounds) = bounds.filter(|bounds| !bounds.is_layout_default()) {
            bounds.hash_layout(&mut layout_hasher);
        }
        // The transform moves no rect, so it rides the paint half and the measure cache keeps
        // hitting under a pan; it still dirties `node_hash` (pinned by
        // `self_transform_change_flips_node_hash`).
        let panel = extras.panel.map(|s| &self.panel_table[s.idx()]);
        if let Some(panel) = panel.filter(|panel| !panel.is_layout_default()) {
            panel.hash_layout(&mut layout_hasher);
        }
        let transformed = panel.filter(|panel| !panel.transform.is_identity());
        // A leading byte says which optional payloads follow, so no stream reads as another's.
        let chrome = extras.chrome.map(|s| self.chrome_table[s.idx()].hash);
        paint_hasher.write_u8(u8::from(chrome.is_some()) | (u8::from(transformed.is_some()) << 1));
        if let Some(hash) = chrome {
            hash.hash(&mut paint_hasher);
        }
        if let Some(panel) = transformed {
            panel.hash_transform(&mut paint_hasher);
        }

        // Walk direct shapes and child markers in record order via `TreeItems`, as the encoder
        // does. A child marker carries the child's `WidgetId` behind a `0xFF` separator, so a
        // reorder flips the hash. Re-keying a child also flips the parent chain, a one-frame cache
        // miss accepted as rare.
        let mut subtree_hasher = Hasher::new();
        let mut layout_subtree_hasher = Hasher::new();
        let mut has_children = false;
        let mut has_direct_text = false;
        for item in TreeItems::new(records, &self.shapes.records, NodeId(i as u32)) {
            match item {
                TreeItem::ShapeRecord(idx, shape) => {
                    self.shapes.hashes[idx as usize].hash(&mut paint_hasher);
                    if shape.hash_layout_inputs(&mut layout_hasher) {
                        has_direct_text = true;
                    }
                }
                TreeItem::Child(c) => {
                    for hasher in [&mut layout_hasher, &mut paint_hasher] {
                        hasher.write_u8(0xFF);
                        widget_ids[c.id.idx()].hash(hasher);
                    }
                    self.subtree[c.id.idx()].hash(&mut subtree_hasher);
                    self.layout_subtree[c.id.idx()].hash(&mut layout_subtree_hasher);
                    has_children = true;
                }
            }
        }
        let mode = LayoutMode::from(core.meta);
        // A container run is paint-only, so a node that paints nothing, and every node under it,
        // has no run to shape. A hidden leaf still shapes, as the run gives its slot extent
        // (`LayoutPass::measure` tests `is_collapsed`). Descendants' bits are set by now.
        if core.meta.visibility().is_visible() {
            self.container_text
                .set(i, has_direct_text && mode != LayoutMode::Leaf);
        } else {
            self.container_text
                .remove_range(i..records.subtree_end()[i].end() as usize);
        }
        // Each mode's payload, which `LayoutCore::hash_with_flags` leaves out; exhaustive, so a
        // new mode states what it hashes. A side-table id is a per-frame index, so its definition
        // is hashed, not the id.
        match mode {
            LayoutMode::Leaf | LayoutMode::ZStack | LayoutMode::Canvas => {}
            LayoutMode::Stack(axis) | LayoutMode::WrapStack(axis) => {
                axis.hash(&mut layout_hasher);
            }
            LayoutMode::Scroll(axes) => axes.hash(&mut layout_hasher),
            LayoutMode::Grid(id) => {
                self.grid_defs[id.idx()].hash_visual(self.grid_tracks, &mut layout_hasher);
            }
            LayoutMode::Scrollbars(id) => {
                self.scrollbar_defs[id.idx()]
                    .def
                    .hash_visual(&mut layout_hasher);
            }
        }
        let layout_hash = ContentHash::finish(&layout_hasher);
        layout_hash.hash(&mut paint_hasher);
        let node_hash = ContentHash::finish(&paint_hasher);
        self.node[i] = node_hash;

        // A childless subtree is the node alone: its hash is the rollup.
        if has_children {
            node_hash.hash(&mut subtree_hasher);
            layout_hash.hash(&mut layout_subtree_hasher);
            self.subtree[i] = ContentHash::finish(&subtree_hasher);
            self.layout_subtree[i] = ContentHash::finish(&layout_subtree_hasher);
        } else {
            self.subtree[i] = node_hash;
            self.layout_subtree[i] = layout_hash;
        }
    }
}
