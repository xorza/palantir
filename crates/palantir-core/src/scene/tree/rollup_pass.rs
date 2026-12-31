//! [`RollupPass`]: the authoring hashes of one node at a time, over a tree's recorded columns.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::visibility::Visibility;
use crate::scene::node::node_flags::NodeFlags;
use crate::scene::tree::iter::{TreeItem, TreeItems};
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::recorded::Recorded;
use crate::scene::tree::subtree_rollups::SubtreeRollups;
use crate::shape::record::ShapeRecord;
use std::hash::{Hash, Hasher as _};

/// What one pass recorded, and what is rolled up from it.
#[derive(Debug)]
pub(super) struct RollupPass<'a> {
    pub(super) cur: &'a Recorded,
    pub(super) shapes: &'a [ShapeRecord],
    pub(super) rollups: &'a mut SubtreeRollups,
}

impl RollupPass<'_> {
    /// Hash what the cascade's structural tables are built from of node `i`: identity, nesting,
    /// flag word, visibility, Tab key and chords. The word says which of the last two follow: its
    /// last bit a Tab key, a flag the chords.
    #[inline]
    pub(super) fn hash_cascade_static(&self, i: usize, hasher: &mut Hasher) {
        const {
            assert!(
                (Visibility::Collapsed as u8) < 4,
                "visibility outgrows its 2-bit field",
            );
            assert!(
                NodeFlags::WIDTH <= 26,
                "the flag word outgrows its 26-bit field"
            );
        }
        let records = &self.cur.nodes;
        let tab_idx = records.extras()[i]
            .bounds
            .map_or(0, |s| self.cur.bounds[s.idx()].tab_idx);
        records.widget_id()[i].hash(hasher);
        hasher.write_u64(
            Word::new()
                .u32(records.subtree_end()[i].end())
                .u26(records.attrs()[i].bits())
                .u2(records.layout()[i].meta.visibility() as u8)
                .bit(tab_idx != 0)
                .get(),
        );
        if tab_idx != 0 {
            hasher.write_u16(tab_idx.cast_unsigned());
        }
        if records.attrs()[i].has_chords() {
            let keys = self.cur.key_scope(NodeId(i as u32));
            keys.named_chords().hash(hasher);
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
        let records = &self.cur.nodes;
        let widget_ids = records.widget_id();
        let settings = self.cur.settings(NodeId(i as u32));
        let core = settings.core;
        let extras = records.extras()[i];
        let mut layout_hasher = Hasher::new();
        let mut paint_hasher = Hasher::new();
        let child_data = extras
            .child_data
            .map(|row| self.cur.child_data.rows[row.idx()].hash);
        settings.hash_layout(child_data, &mut layout_hasher);
        // The transform moves no rect, so it rides the paint half and the measure cache keeps
        // hitting under a pan; it still dirties `node_hash` (pinned by
        // `self_transform_change_flips_node_hash`).
        let transform = extras.transform.map(|s| self.cur.transforms[s.idx()]);
        // Layout reads no flag of a node, so a widget that goes disabled keeps its ancestors'
        // measure. The word says which optional payloads follow, so no stream reads as another's.
        let chrome = extras.chrome.map(|s| self.cur.chrome[s.idx()].hash);
        paint_hasher.write_u64(
            Word::new()
                .u32(records.attrs()[i].bits())
                .bit(chrome.is_some())
                .bit(transform.is_some())
                .get(),
        );
        if let Some(hash) = chrome {
            hash.hash(&mut paint_hasher);
        }
        if let Some(transform) = transform {
            transform.hash_paint(&mut paint_hasher);
        }

        // Walk direct shapes and child markers in record order via `TreeItems`, as the encoder
        // does. A child marker carries the child's `WidgetId` behind a `0xFF` separator, so a
        // reorder flips the hash. Re-keying a child also flips the parent chain, a one-frame cache
        // miss accepted as rare.
        let mut subtree_hasher = Hasher::new();
        let mut layout_subtree_hasher = Hasher::new();
        let mut has_children = false;
        let mut has_direct_text = false;
        for item in TreeItems::new(records, self.shapes, NodeId(i as u32)) {
            match item {
                TreeItem::ShapeRecord(idx, shape) => {
                    self.cur.shape_hashes[idx as usize].hash(&mut paint_hasher);
                    if shape.hash_layout_inputs(&mut layout_hasher) {
                        has_direct_text = true;
                    }
                }
                TreeItem::Child(c) => {
                    for hasher in [&mut layout_hasher, &mut paint_hasher] {
                        hasher.write_u8(0xFF);
                        widget_ids[c.id.idx()].hash(hasher);
                    }
                    self.rollups.subtree[c.id.idx()].hash(&mut subtree_hasher);
                    self.rollups.layout_subtree[c.id.idx()].hash(&mut layout_subtree_hasher);
                    has_children = true;
                }
            }
        }
        // A container run is paint-only, so a node that paints nothing, and every node under it,
        // has no run to shape. A hidden leaf still shapes, as the run gives its slot extent
        // (`LayoutPass::measure` tests `is_collapsed`). Descendants' bits are set by now.
        if core.meta.visibility().is_visible() {
            self.rollups
                .container_text
                .set(i, has_direct_text && !core.meta.is_leaf());
        } else {
            self.rollups
                .container_text
                .remove_range(i..records.subtree_end()[i].end() as usize);
        }
        // `NodeSettings::hash_layout` leaves out which layout is stored, as an id is an index of
        // one frame.
        if let NodeLayout::Stored(id) = core.meta.layout() {
            self.cur.layout_defs[id.idx()].hash.hash(&mut layout_hasher);
        }
        let layout_hash = ContentHash::finish(&layout_hasher);
        layout_hash.hash(&mut paint_hasher);
        let node_hash = ContentHash::finish(&paint_hasher);
        self.rollups.node[i] = node_hash;

        // A childless subtree is the node alone: its hash is the rollup.
        if has_children {
            node_hash.hash(&mut subtree_hasher);
            layout_hash.hash(&mut layout_subtree_hasher);
            self.rollups.subtree[i] = ContentHash::finish(&subtree_hasher);
            self.rollups.layout_subtree[i] = ContentHash::finish(&layout_subtree_hasher);
        } else {
            self.rollups.subtree[i] = node_hash;
            self.rollups.layout_subtree[i] = layout_hash;
        }
    }
}
