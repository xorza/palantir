//! Per-plane arena tree: SoA `records` column, sparse side tables, flat shape buffer, and
//! subtree-rollup hashes for cross-frame caches.
//!
//! Noop filtering happens at this tier: `RecordStore::record` drops a draw that paints nothing,
//! and `Tree::open_node` drops `Chrome::is_noop` chrome rows (policy in
//! `paint_sink`).

pub(crate) mod backdrop_entry;
pub(crate) mod extras_idx;
pub(crate) mod iter;
pub(crate) mod layout_def;
mod node_chords;
pub(crate) mod node_id;
pub(crate) mod node_record;
pub(crate) mod paint_animations;
pub(crate) mod recorded;
mod rollup_pass;
pub(crate) mod root_slot;
mod subtree_end;
mod subtree_rollups;
mod tree_fingerprint;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::non_max::NonMaxU32;
use crate::common::span::Span;
use crate::common::type_slots::TypeSlots;
use crate::panels::layout::Layout;
use crate::panels::layout_store::{EntryOf, LayoutStore};
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::node_layout::LayoutId;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::interned_text::InternedText;
use crate::scene::node::inherited::Inherited;
use crate::scene::node::node_cols::NodeCols;
use crate::scene::record_stack::{OpenFrame, RecordStack};
use crate::scene::tree::backdrop_entry::BackdropEntry;
use crate::scene::tree::extras_idx::ExtrasIdx;
use crate::scene::tree::iter::{Child, ChildIter, TreeItem, TreeItems};
use crate::scene::tree::layout_def::{LayoutDef, StoredLayout, ViewportAt};
use crate::scene::tree::node_chords::NodeChords;
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::node_record::NodeRecord;
use crate::scene::tree::paint_animations::PaintAnimations;
use crate::scene::tree::recorded::{Recorded, RollupChange};
use crate::scene::tree::rollup_pass::RollupPass;
use crate::scene::tree::root_slot::RootSlot;
use crate::scene::tree::subtree_end::SubtreeEnd;
use crate::scene::tree::subtree_rollups::SubtreeRollups;
use crate::scene::tree::tree_fingerprint::TreeFingerprint;
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::text::key::TextShapeKey;
use crate::text::recorded_run::{RecordedRun, TextRunSlot};
use crate::text::request::TextShapeRequest;
use std::mem;
use std::ops::Range;

/// A single plane's arena. Planes share no storage, so `Recorder::layer` records straight into its
/// destination tree. `cur.nodes` is in pre-order paint order; reverse iteration is topmost-first.
#[derive(Debug, Default)]
pub struct Tree {
    pub cur: Recorded,
    last: Recorded,
    /// The focus ring, where a node of this tree shows keyboard focus.
    pub focus_ring: Option<FocusRing>,

    /// Each node owns a span, interleaved with its children's; what varies in length lives in the
    /// record store.
    pub shapes: Vec<ShapeRecord>,
    /// Beside [`Self::shapes`], how many text runs were recorded before each: a run is numbered as
    /// it is recorded, so those of a subtree are one slice of
    /// [`PlaneLayout::runs`](crate::layout::plane_layout::PlaneLayout).
    runs_before: Vec<u32>,
    run_count: u32,

    /// The layouts [`Recorded::layout_defs`] point into, at most one store a type of layout in the
    /// program. Refused: the layouts as bytes in one buffer, which takes unsafe code to read as
    /// their type again.
    layouts: TypeSlots<dyn LayoutStore>,

    pub roots: Vec<RootSlot>,

    /// Sparse shape-keyed paint animations, cleared in `pre_record`; sampling is a pure function
    /// of `now`, so no timestamps are stored.
    pub paint_animations: PaintAnimations,
    /// The backdrops recorded this frame, in shape order; cleared in `pre_record`.
    pub backdrops: Vec<BackdropEntry>,

    pub rollups: SubtreeRollups,
    pub fingerprint: TreeFingerprint,
    /// Where [`Self::assert_rollups_hold`] keeps the rollups while it makes them again.
    #[cfg(debug_assertions)]
    kept_rollups: SubtreeRollups,
}

/// The focus ring and the one node it draws over, whose chrome row's corners it follows and whose
/// hash takes it in.
#[derive(Clone, Copy, Debug)]
pub struct FocusRing {
    pub node: NodeId,
    pub ring: LoweredRing,
}

/// What paints behind a node [`Forest::open_node`](crate::scene::forest::Forest::open_node)
/// opens: its chrome, borrowed so a widget doesn't re-copy it, and the focus ring over it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeChrome<'a> {
    pub(crate) chrome: Option<&'a Chrome>,
    /// `None` unless the node shows keyboard focus.
    pub(crate) ring: Option<LoweredRing>,
}

impl Tree {
    /// Push `record`, recorded in `frame`, into the shape buffer, and list it among the backdrop
    /// readers when it reads one and its node paints.
    pub(crate) fn push_shape(&mut self, record: ShapeRecord, frame: &OpenFrame) {
        let reads_backdrop = record.reads_backdrop();
        let shape_idx = self.shapes.len() as u32;
        self.runs_before.push(self.run_count);
        self.run_count += u32::from(matches!(record, ShapeRecord::Text { .. }));
        self.cur.shape_hashes.push(record.content_hash());
        self.shapes.push(record);
        if reads_backdrop && !frame.inherited.invisible {
            self.backdrops.push(BackdropEntry {
                node: frame.node,
                shape_idx,
                row: frame.paint_rows,
            });
        }
    }

    /// Exclusive pre-order end for node `i`. This and the next three take
    /// flat indices, not [`NodeId`]s, since callers walk the pre-order array.
    #[inline]
    pub(crate) const fn subtree_end_of(&self, i: usize) -> usize {
        self.cur.nodes.subtree_end()[i].end() as usize
    }

    #[inline]
    pub(crate) const fn has_children(&self, i: usize) -> bool {
        self.cur.nodes.subtree_end()[i].has_children(i)
    }

    #[inline]
    pub fn parent_of(&self, i: usize) -> Option<NodeId> {
        let parent = self.cur.nodes.parent()[i];
        (parent != NodeId::NONE).then_some(parent)
    }

    /// Ready the tree for a record pass: what the last one recorded steps back, the per-pass rows
    /// clear, and the rollups stay for `post_record`.
    pub(crate) fn pre_record(&mut self) {
        let Self {
            cur,
            last,
            focus_ring,
            shapes,
            runs_before,
            run_count,
            layouts,
            roots,
            paint_animations,
            backdrops,
            rollups: _,
            fingerprint: _,
            #[cfg(debug_assertions)]
                kept_rollups: _,
        } = self;
        mem::swap(cur, last);
        cur.clear();
        for store in layouts.iter_mut() {
            store.clear();
        }
        *focus_ring = None;
        shapes.clear();
        runs_before.clear();
        *run_count = 0;
        paint_animations.clear();
        backdrops.clear();
        roots.clear();
    }

    pub(crate) fn post_record(&mut self) {
        debug_assert!(
            self.paint_animations
                .entries
                .last()
                .is_none_or(|entry| entry.shape_idx < self.shapes.len() as u32),
            "paint animation shape index exceeds the shapes",
        );
        let n = self.cur.nodes.len();
        self.fingerprint.paint_counts = paint_counts(self.shapes.len(), self.cur.chrome.len(), n);
        let change = self.cur.change_from(&self.last);
        self.compute_rollups(change);
        #[cfg(debug_assertions)]
        if change != RollupChange::Structure {
            self.assert_rollups_hold();
        }
        self.cur.rolled = true;
    }

    #[cfg(debug_assertions)]
    fn assert_rollups_hold(&mut self) {
        mem::swap(&mut self.kept_rollups, &mut self.rollups);
        let cascade_static = self.fingerprint.cascade_static;
        self.compute_rollups(RollupChange::Structure);
        let (made, kept) = (&self.rollups, &self.kept_rollups);
        assert_eq!(made.node, kept.node, "kept node hashes");
        assert_eq!(made.subtree, kept.subtree, "kept subtree hashes");
        assert_eq!(
            made.layout_subtree, kept.layout_subtree,
            "kept layout subtree hashes",
        );
        // By bits set: `clear` keeps a bit set's length, so equal owner sets can differ.
        assert!(
            made.container_text.ones().eq(kept.container_text.ones()),
            "kept container text",
        );
        assert_eq!(
            self.fingerprint.cascade_static, cascade_static,
            "kept cascade static"
        );
    }

    /// Bring the rollups up to date after `change`: none of them, the changed nodes' and their
    /// ancestors', or all.
    fn compute_rollups(&mut self, change: RollupChange) {
        let n = self.cur.nodes.len();
        if change == RollupChange::Structure {
            self.rollups.reset_for(n);
        }
        let mut pass = RollupPass {
            cur: &self.cur,
            shapes: &self.shapes,
            rollups: &mut self.rollups,
        };
        match change {
            RollupChange::Nothing => {}
            RollupChange::Values => {
                for i in self.cur.changed_nodes(&self.last) {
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

    /// The refusal of a child in a [`Leaf`](crate::widget::Leaf).
    pub(crate) const LEAF_TAKES_NO_CHILD: &str = "a widget is recorded into a `Leaf`, which holds \
         shapes alone";

    pub(crate) fn push_layout<L: Layout>(
        &mut self,
        viewport: Option<ViewportAt>,
        layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>,
    ) -> LayoutId {
        if viewport.is_some() {
            let next = NodeId(self.cur.nodes.len() as u32);
            self.cur.beside_viewport.push(next);
        }
        let def = LayoutDef::store(&mut self.layouts, viewport, layout, list);
        let id = LayoutId::from_idx(self.cur.layout_defs.len());
        self.cur.layout_defs.push(def);
        id
    }

    #[inline]
    pub(crate) fn layout_def(&self, id: LayoutId) -> &LayoutDef {
        &self.cur.layout_defs[id.idx()]
    }

    #[inline]
    pub(crate) fn stored_layout(&self, id: LayoutId) -> StoredLayout<'_> {
        self.layout_def(id).layout(&self.layouts)
    }

    /// Push a node's columns under the open node (or as a new root if none is open) and make it
    /// the tip. A root takes what [`RecordStack::root`] gives.
    ///
    /// A node with no chrome and no ring downgrades `ClipMode::Rounded` to `Rect`. With chrome,
    /// `Rounded` keeps the row even if `Chrome::is_noop`, so the encoder can read `chrome.radius`.
    ///
    /// # Panics
    ///
    /// With a leaf open, which lays out no child ([`Self::LEAF_TAKES_NO_CHILD`]).
    #[inline]
    #[track_caller]
    pub(super) fn open_node(
        &mut self,
        stack: &mut RecordStack,
        mut cols: NodeCols,
        node_chrome: NodeChrome<'_>,
        store: &mut RecordStore,
    ) -> NodeId {
        let NodeChrome { chrome, ring } = node_chrome;
        // A ring with no chrome rides an empty one.
        let chrome = chrome.or_else(|| ring.map(|_| &Chrome::NONE));
        let new_id = NodeId(self.cur.nodes.len() as u32);

        let parent_frame = stack.parent().copied();
        assert!(
            !parent_frame.is_some_and(|parent| parent.leaf),
            "{}",
            Self::LEAF_TAKES_NO_CHILD,
        );

        if parent_frame.is_none() {
            let pending = stack.root();
            self.roots.push(RootSlot {
                first_node: new_id,
                placement: pending.map(|pending| pending.placement),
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

        let mut node_extras = ExtrasIdx {
            child_data: parent_frame.and_then(|parent| parent.child_data),
            ..ExtrasIdx::default()
        };
        if !cols.bounds.is_default() {
            node_extras.bounds = Some(NonMaxU32::from_idx(self.cur.bounds.len()));
            self.cur.bounds.push(cols.bounds);
        }
        if !cols.transform.is_identity() {
            node_extras.transform = Some(NonMaxU32::from_idx(self.cur.transforms.len()));
            self.cur.transforms.push(cols.transform);
        }
        if let Some(chrome) = chrome {
            // A border paints inside the arranged rect, so `padding` grows by it here, and the
            // `LayoutCore` hash invalidates `MeasureCache` when it shifts.
            cols.layout.padding = chrome.content_inset(cols.layout.padding);
            // Mirrors the noop gate of `RecordStore::record`.
            let needs_chrome_row = !chrome.is_noop()
                || ring.is_some()
                || matches!(cols.attrs.clip_mode(), ClipMode::Rounded);
            if needs_chrome_row {
                if let Some(ring) = ring {
                    self.focus_ring = Some(FocusRing { node: new_id, ring });
                }
                node_extras.chrome = Some(NonMaxU32::from_idx(self.cur.chrome.len()));
                self.cur.chrome.push(store.lower_chrome(chrome, ring));
            }
        }
        if !cols.chords.is_empty() {
            cols.attrs.set_has_chords(true);
            self.cur.chords.push(NodeChords {
                node: new_id,
                chords: cols.chords,
            });
        }
        self.cur.nodes.push(NodeRecord {
            widget_id: cols.widget_id,
            shape_span: Span::new(self.shapes.len() as u32, 0),
            subtree_end: SubtreeEnd::new_open(new_id.0),
            parent: parent_frame.map_or(NodeId::NONE, |f| f.node),
            layout: cols.layout,
            attrs: cols.attrs,
            extras: node_extras,
        });
        let inherited = parent_frame
            .map_or(Inherited::ROOT, |f| f.inherited)
            .child(cols.attrs, cols.layout.meta.visibility());
        // The child adds one marker row to the parent's paint span.
        if let Some(parent) = stack.parent_mut() {
            parent.paint_rows += 1;
        }
        stack.push(OpenFrame {
            node: new_id,
            inherited,
            paint_rows: u32::from(node_extras.chrome.is_some()),
            child_data: None,
            leaf: cols.layout.meta.is_leaf(),
        });
        new_id
    }

    pub(super) fn close_node(&mut self, stack: &mut RecordStack) {
        let popped = stack.pop().expect("close_node called with no open node");
        let closing = popped.node;

        let i = closing.idx();
        let shapes_len = self.shapes.len() as u32;
        let shapes = &mut self.cur.nodes.cols_mut().shape_span[i];
        shapes.len = shapes_len - shapes.start;

        // The paint-row stream is counted at record time (`OpenFrame::paint_rows`) and re-derived
        // at cascade time by `compute_paint_rect`; nothing ties the two, so compare them here.
        debug_assert_eq!(
            popped.paint_rows,
            u32::from(self.chrome(closing).is_some())
                + TreeItems::new(&self.cur.nodes, &self.shapes, closing).count() as u32,
            "paint-row count drifted from the cascade's row stream at node {i}",
        );

        let child_end = self.cur.nodes.subtree_end()[i];

        if let Some(parent) = stack.parent().map(|f| f.node) {
            let parent_idx = parent.idx();
            self.cur.nodes.cols_mut().subtree_end[parent_idx].merge_child(child_end);
        }
    }

    pub const fn children(&self, parent: NodeId) -> ChildIter<'_> {
        ChildIter::new(&self.cur.nodes, parent)
    }

    pub(crate) fn active_children(&self, parent: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(parent).filter_map(Child::active)
    }

    /// This node's direct shapes interleaved with its immediate children, in record order.
    /// `RollupPass` and `close_node` use `TreeItems::new`, holding a `&mut` on a field.
    pub fn tree_items(&self, node: NodeId) -> TreeItems<'_> {
        TreeItems::new(&self.cur.nodes, &self.shapes, node)
    }

    /// How many text runs were recorded before the shape `shape_idx`, which may be the end of a
    /// span: the run of that shape, where it is a text.
    #[inline]
    pub(crate) fn run_at(&self, shape_idx: u32) -> usize {
        self.runs_before
            .get(shape_idx as usize)
            .copied()
            .unwrap_or(self.run_count) as usize
    }

    #[inline]
    pub(crate) const fn run_count(&self) -> usize {
        self.run_count as usize
    }

    /// The runs of the subtree at `node`.
    pub(crate) fn subtree_runs(&self, node: NodeId) -> Range<usize> {
        let shapes = self.cur.nodes.shape_span()[node.idx()];
        self.run_at(shapes.start)..self.run_at(shapes.start + shapes.len)
    }

    /// The texts of the leaf `node`, in record order: all its shapes are its own, so they are one
    /// slice, which is read for less than [`Self::container_text_runs`] walks.
    pub(crate) fn leaf_text_runs<'a>(
        &'a self,
        node: NodeId,
        interned_text: InternedText<'a>,
    ) -> impl Iterator<Item = RecordedRun<'a>> {
        debug_assert!(
            !self.has_children(node.idx()),
            "the shapes of {node:?} are not all its own"
        );
        let span = self.cur.nodes.shape_span()[node.idx()];
        let shapes = (span.start..).zip(&self.shapes[span.range()]);
        self.text_runs_of(node, shapes, interned_text)
    }

    /// The texts `node` holds itself among its children, in record order.
    pub(crate) fn container_text_runs<'a>(
        &'a self,
        node: NodeId,
        interned_text: InternedText<'a>,
    ) -> impl Iterator<Item = RecordedRun<'a>> {
        let shapes = self.tree_items(node).filter_map(|item| match item {
            TreeItem::ShapeRecord(idx, shape) => Some((idx, shape)),
            TreeItem::Child(_) => None,
        });
        self.text_runs_of(node, shapes, interned_text)
    }

    fn text_runs_of<'a>(
        &'a self,
        node: NodeId,
        shapes: impl Iterator<Item = (u32, &'a ShapeRecord)>,
        interned_text: InternedText<'a>,
    ) -> impl Iterator<Item = RecordedRun<'a>> {
        let widget_id = self.cur.nodes.widget_id()[node.idx()];
        // Apart from what is made of each: as one closure it is a call for each run, which cost a
        // grid 5 % of its layout.
        let texts = shapes.filter_map(|(shape_idx, shape)| match shape {
            ShapeRecord::Text {
                text,
                font,
                wrap,
                align,
                ..
            } => Some((shape_idx, text, *font, *wrap, *align)),
            _ => None,
        });
        texts
            .enumerate()
            .map(move |(ordinal, (shape_idx, text, font, wrap, align))| {
                // The hash was kept as the text was recorded, so its bytes are not read again.
                let key = TextShapeKey::unbounded(text.hash, font);
                RecordedRun {
                    idx: self.run_at(shape_idx) as u32,
                    slot: TextRunSlot {
                        widget_id,
                        ordinal: checked_text_ordinal(ordinal),
                    },
                    request: TextShapeRequest::for_key(interned_text.resolve(text.span), key)
                        .expect("a recorded text run has bytes: the record drops an empty one"),
                    wrap,
                    halign: align.halign(),
                }
            })
    }

    /// This node's raw transform: `None` for the identity. Use
    /// [`Self::anchored_transform`].
    #[inline]
    pub(crate) fn transform_of(&self, id: NodeId) -> Option<TranslateScale> {
        self.cur.nodes.extras()[id.idx()]
            .transform
            .map(|s| self.cur.transforms[s.idx()])
    }

    /// This node's transform, anchored so its scale pivots about the panel's own origin instead of
    /// the plane's `(0, 0)`; `rect` is the arranged rect. Cascade and encoder must both use this,
    /// or a scaled panel's body drifts from its damage rect.
    #[inline]
    pub fn anchored_transform(&self, id: NodeId, rect: Rect) -> Option<TranslateScale> {
        self.transform_of(id).map(|t| t.anchored_at(rect.min))
    }

    /// The transform `id`'s direct shapes and its descendants paint under:
    /// [`Self::anchored_transform`] inside `parent`, the one the node itself is under.
    #[inline]
    pub(crate) fn inner_transform(
        &self,
        id: NodeId,
        rect: Rect,
        parent: TranslateScale,
    ) -> TranslateScale {
        self.anchored_transform(id, rect)
            .map_or(parent, |own| parent.compose(own))
    }

    /// The corners of `id`'s rounded clip, on its [`LayoutCore::inner_rect`] mask, `rect` being the
    /// arranged rect; `None` for a node that clips otherwise or not at all. The encoder cuts by
    /// them and the cascade hashes them, so what paints and what damage compares are one shape.
    ///
    /// [`LayoutCore::inner_rect`]: crate::primitives::layout::layout_core::LayoutCore::inner_rect
    #[inline]
    pub fn rounded_corners(&self, id: NodeId, rect: Rect) -> Option<Corners> {
        if self.cur.nodes.attrs()[id.idx()].clip_mode() != ClipMode::Rounded {
            return None;
        }
        let painted = self
            .chrome(id)
            .expect("ClipMode::Rounded without chrome row — open_node invariant violated")
            .corners;
        let padding = self.cur.nodes.layout()[id.idx()].padding;
        Some(painted.deflated_by(rect.size, padding))
    }

    #[inline]
    pub fn bounds(&self, id: NodeId) -> &BoundsExtras {
        self.cur.settings(id).bounds
    }

    pub fn chrome(&self, id: NodeId) -> Option<&ChromeRow> {
        self.cur.nodes.extras()[id.idx()]
            .chrome
            .map(|s| &self.cur.chrome[s.idx()])
    }

    /// The focus ring over `id`, which then has a chrome row.
    pub fn ring_over(&self, id: NodeId) -> Option<LoweredRing> {
        self.focus_ring
            .filter(|ringed| ringed.node == id)
            .map(|ringed| ringed.ring)
    }
}

fn checked_text_ordinal(idx: usize) -> u16 {
    u16::try_from(idx).expect(
        "more than 65536 direct ShapeRecord::Text runs on one node; \
         widen the within-node ordinal width if this trips",
    )
}

fn paint_counts(shapes: usize, chrome_rows: usize, nodes: usize) -> ContentHash {
    ContentHash::of((shapes, chrome_rows, nodes))
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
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

#[cfg(test)]
mod tests {
    use crate::internals::panic_probe;
    use crate::scene::tree::checked_text_ordinal;

    #[test]
    fn text_ordinal_covers_the_u16_domain_and_rejects_the_next_run() {
        assert_eq!(checked_text_ordinal(0), 0);
        assert_eq!(checked_text_ordinal(usize::from(u16::MAX)), u16::MAX);
        panic_probe::assert_panics_with(
            "more than 65536 direct ShapeRecord::Text runs on one node",
            || checked_text_ordinal(usize::from(u16::MAX) + 1),
        );
    }
}
