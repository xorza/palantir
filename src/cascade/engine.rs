//! The cascade walk: [`CascadeEngine`] and its scratch. The module root holds the retained
//! product, this file the machinery that fills it.

use crate::cascade::Cascade;
use crate::cascade::cascade_input_hash::CascadeInputHash;
use crate::cascade::cascade_key::{CascadeKey, CascadeReuse};
use crate::cascade::cascade_source::CascadeSource;
use crate::cascade::counters::CascadeCounters;
use crate::cascade::paint::Paint;
use crate::cascade::paint_rect::{self, PaintRectCtx};
use crate::cascade::plane_cascade::PlaneCascade;
use crate::cascade::rows::arrow_group_row::ArrowGroupRow;
use crate::cascade::rows::entry_row::EntryRow;
use crate::cascade::rows::focus_row::FocusRow;
use crate::cascade::rows::hit_row::HitRow;
use crate::cascade::rows::root_row::RootRow;
use crate::cascade::rows::scope_row::ScopeRow;
use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::common::non_max::NonMaxU32;
use crate::common::tracy;
use crate::layout::drivers;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::math::float_hash;
use crate::scene::forest::Forest;
use crate::scene::layer::Layer;
use crate::scene::node::inherited::Inherited;
use crate::scene::plane::Plane;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;
use std::hash::Hasher as _;

#[derive(Clone, Copy, Debug)]
struct NodeRows {
    node: usize,
    root: bool,
    visible_rect: Rect,
    transform: TranslateScale,
    disabled: bool,
    invisible: bool,
}

impl NodeRows {
    const fn entry(self) -> EntryRow {
        EntryRow {
            rect: self.visible_rect,
            transform: self.transform,
            disabled: self.disabled,
            invisible: self.invisible,
        }
    }
}

/// Where one tree's walk puts its per-node rows; a trait so each walk is monomorphized with the
/// other's branches folded away.
trait RowSink {
    /// Whether the walk repairs a retained cascade in place: only then may it skip a node whose
    /// inputs held, with its subtree (`layout`'s module doc, "A subtree's rects follow from its
    /// node"), and it must bail on a paint span that changed length.
    const INCREMENTAL: bool;

    fn emit(&mut self, tree: &Tree, plane_cascade: &mut PlaneCascade, rows: NodeRows);
}

#[derive(Debug)]
struct TreeSink<'a> {
    entries: &'a mut Vec<EntryRow>,
    hits: &'a mut Vec<HitRow>,
    scopes: &'a mut Vec<ScopeRow>,
    focus_rows: &'a mut Vec<FocusRow>,
    roots: &'a mut Vec<RootRow>,
    arrow_groups: &'a mut Vec<ArrowGroupRow>,
    plane: Plane,
    root: Option<WidgetId>,
    /// The slot in `tree.roots` of the next root the walk meets, as roots are recorded in
    /// pre-order.
    next_root: usize,
}

impl RowSink for TreeSink<'_> {
    const INCREMENTAL: bool = false;

    #[inline]
    fn emit(&mut self, tree: &Tree, plane_cascade: &mut PlaneCascade, rows: NodeRows) {
        let idx = rows.node;
        let id = tree.records.widget_id()[idx];
        let attrs = tree.records.attrs()[idx];
        let plane = self.plane;
        if rows.root {
            let slot = &tree.roots[self.next_root];
            debug_assert_eq!(
                slot.first_node,
                NodeId(idx as u32),
                "roots are walked in their slots' order"
            );
            self.next_root += 1;
            self.root = Some(id);
            // An overlay nobody sees is not open: it traps no Tab and is no dialog.
            if !rows.invisible {
                self.roots.push(RootRow {
                    plane,
                    layer: slot.layer,
                    id,
                });
            }
        }
        let inert = plane.layer == Layer::Pointer;
        // Only `invisible` and the pointer layer remove a node from pointer routing.
        let keyboard_off = rows.disabled || rows.invisible || inert;
        // Disabling takes away what a widget may *do*, not what it occupies: it stays drawn and
        // under the pointer, so it keeps its declared sense; its response has the interaction half
        // cleared.
        let sense = if rows.invisible || inert {
            Sense::NONE
        } else {
            attrs.sense()
        };
        // Focus is the exception: a focused disabled widget would put the keyboard where no key is
        // answered.
        let focusable = !keyboard_off && attrs.is_focusable();
        if !keyboard_off && let Some(axis) = attrs.arrow_focus() {
            self.arrow_groups.push(ArrowGroupRow { id, axis });
        }
        if focusable {
            self.focus_rows.push(FocusRow {
                plane,
                root: self.root.expect("the walk's first node is a root"),
                id,
                idx: tree.bounds(NodeId(idx as u32)).tab_idx,
                stop: attrs.is_tab_stop(),
            });
        }
        plane_cascade.hit_rows[idx] = (sense != Sense::NONE || focusable).then(|| {
            self.hits.push(HitRow {
                rect: rows.visible_rect,
                widget_id: id,
                sense,
                focusable,
                disabled: rows.disabled,
            });
            NonMaxU32::from_idx(self.hits.len() - 1)
        });
        // A disabled overlay stands where it was, so it keeps the keys from the layers under it as
        // it keeps the pointer.
        let scope_off = rows.invisible || inert || (rows.disabled && !attrs.blocks_below());
        let filter = if scope_off {
            KeyFilter::NONE
        } else {
            attrs.key_filter()
        };
        if filter.is_scope() {
            self.scopes.push(ScopeRow {
                plane,
                id,
                filter,
                blocks_below: attrs.blocks_below(),
            });
        }
        self.entries.push(rows.entry());
    }
}

/// The rows a refresh rewrites in place: one plane's block of [`Cascade::entries`] and the hit
/// table; the key proved every other table unchanged. `INCREMENTAL` patches the plane's paint
/// arena in place; without it the walk lays the arena out afresh.
#[derive(Debug)]
struct TreePatch<'a, const INCREMENTAL: bool> {
    entries: &'a mut [EntryRow],
    hits: &'a mut [HitRow],
}

/// How [`CascadeEngine::refresh`] rewrites the paint arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refresh {
    /// In place, skipping each node whose inputs held, on each plane whose row counts held.
    Patch,
    Repack,
}

impl<const I: bool> RowSink for TreePatch<'_, I> {
    const INCREMENTAL: bool = I;

    /// The entry is rewritten whole, and of the hit row its rect, as the rest of it is structural.
    #[inline]
    fn emit(&mut self, _tree: &Tree, plane_cascade: &mut PlaneCascade, rows: NodeRows) {
        self.entries[rows.node] = rows.entry();
        if let Some(hit) = plane_cascade.hit_rows[rows.node] {
            self.hits[hit.idx()].rect = rows.visible_rect;
        }
    }
}

/// The values a node hands its descendants, the only inputs [`Self::prefix`] hashes.
#[derive(Clone, Copy, Debug)]
pub(super) struct CascadeCtx {
    pub(super) transform: TranslateScale,
    pub(super) clip: Option<Rect>,
    /// The rounded clips around the node, outer to inner, as one fold of each one's screen mask
    /// and corners: an arc moves with no rect moving, yet repaints what it cuts.
    pub(super) rounded: ContentHash,
    pub(super) inherited: Inherited,
}

impl CascadeCtx {
    pub(super) const ROOT: Self = Self {
        transform: TranslateScale::IDENTITY,
        clip: None,
        rounded: ContentHash::from_u64(0),
        inherited: Inherited::ROOT,
    };

    /// The ancestor-derived part of [`CascadeInputHash`], folded once per frame at push and cloned
    /// per descendant. Fed as words from registers: hashing a stored struct as bytes reads stores
    /// back across seams that can't be forwarded.
    #[inline]
    pub(super) fn prefix(self) -> Hasher {
        let (clip, clip_present) = match self.clip {
            Some(rect) => (rect.canon_lanes(), true),
            None => ([0; 4], false),
        };
        let translation = self.transform.translation();
        let mut h = Hasher::new();
        h.write_u64(
            Word::new()
                .u32(float_hash::canon_bits(translation.x))
                .u32(float_hash::canon_bits(translation.y))
                .get(),
        );
        h.write_u64(
            Word::new()
                .u32(float_hash::eq_bits(self.transform.scale()))
                .bit(clip_present)
                .bit(self.inherited.disabled)
                .bit(self.inherited.invisible)
                .get(),
        );
        h.write_u64(Word::new().u32(clip[0]).u32(clip[1]).get());
        h.write_u64(Word::new().u32(clip[2]).u32(clip[3]).get());
        h.write_u64(self.rounded.as_u64());
        h
    }

    /// The fold [`Self::rounded`] hands a node's descendants: its own with a rounded clip of
    /// `corners` on `mask`, the node's screen mask, folded in last. `mask` is not cut by the clips
    /// around it, as the composer keeps it whole: a cut one hides that an arc inside them moved.
    fn rounded_within(self, mask: Rect, corners: Corners) -> ContentHash {
        let mut h = Hasher::new();
        h.write_u64(self.rounded.as_u64());
        let lanes = mask.canon_lanes();
        h.write_u64(Word::new().u32(lanes[0]).u32(lanes[1]).get());
        h.write_u64(Word::new().u32(lanes[2]).u32(lanes[3]).get());
        h.write_u64(corners.as_u64());
        ContentHash::finish(&h)
    }
}

/// One plane's read-only input to [`CascadeEngine::run_tree`].
#[derive(Clone, Copy, Debug)]
struct TreeSource<'a> {
    tree: &'a Tree,
    layout: &'a PlaneLayout,
    display_scale: f32,
}

#[derive(Debug)]
struct Frame {
    cascade: CascadeCtx,
    subtree_end: u32,
    node_idx: usize,
    subtree_paint_rect: Rect,
    /// [`CascadeCtx::prefix`] of `cascade`, cloned per descendant so it isn't hashed again.
    cascade_prefix: Hasher,
}

#[derive(Debug, Default)]
pub(crate) struct CascadeEngine {
    stack: Vec<Frame>,
    /// One node's rows on the incremental path, cleared per node, so the buffer never holds more
    /// than one node.
    paint_rows: Vec<Paint>,
    pub(crate) counters: CascadeCounters,
}

impl CascadeEngine {
    /// Brings the frozen cascade up to `source`'s key: an unchanged key skips, and a moved one
    /// keeps what [`CascadeKey::reuse`] says still holds.
    pub(crate) fn run(&mut self, source: CascadeSource<'_>, cascade: &mut Cascade) {
        tracy::zone!();
        let key = CascadeKey::new(source);
        let ran = cascade.key != Some(key);
        self.counters.note_ran(ran);
        if !ran {
            return;
        }
        match cascade
            .key
            .map_or(CascadeReuse::Nothing, |built| built.reuse(&key))
        {
            CascadeReuse::Nothing => self.rebuild(source, cascade),
            CascadeReuse::Structure => self.refresh(source, cascade, Refresh::Repack),
            CascadeReuse::Rows => self.refresh(source, cascade, Refresh::Patch),
        }
        seal(source.forest, key, cascade);
    }

    /// Rewrite `cascade`, whose structural tables hold, in place, plane by plane: patched while
    /// `how` and the plane's row counts allow, else repacked, as is a plane whose patch meets a
    /// paint span that changed length.
    fn refresh(&mut self, source: CascadeSource<'_>, cascade: &mut Cascade, how: Refresh) {
        debug_assert_retained_fits(source.forest, cascade);
        for (plane, tree) in source.forest.trees.iter_paint_order() {
            let n = tree.records.len();
            let tree_source = TreeSource {
                tree,
                layout: &source.layout[plane],
                display_scale: source.display.scale_factor(),
            };
            let plane_cascade = &mut cascade.planes[plane];
            let base = plane_cascade.entries_base as usize;
            let entries = &mut cascade.entries[base..base + n];
            let counts = tree.fingerprint.paint_counts;
            let patch = how == Refresh::Patch && plane_cascade.paint_counts == counts;
            plane_cascade.paint_counts = counts;
            if patch {
                self.stack.clear();
                let patched = self.run_tree(
                    tree_source,
                    plane_cascade,
                    &mut TreePatch::<true> {
                        entries: &mut *entries,
                        hits: &mut cascade.hits,
                    },
                );
                if patched {
                    continue;
                }
                self.counters.abandoned_incremental();
            }
            self.counters.repack();
            plane_cascade.paint_arena.reset_for(n);
            self.stack.clear();
            let complete = self.run_tree(
                tree_source,
                plane_cascade,
                &mut TreePatch::<false> {
                    entries,
                    hits: &mut cascade.hits,
                },
            );
            debug_assert!(complete, "a walk that skips nothing completes");
            plane_cascade
                .arena_hashes
                .copy_from_slice(&tree.rollups.subtree);
        }
    }

    fn rebuild(&mut self, source: CascadeSource<'_>, cascade: &mut Cascade) {
        self.counters.full_rebuild();
        let forest = source.forest;
        let total = forest.total_nodes();
        cascade.entries.clear();
        cascade.entries.reserve(total);
        cascade.hits.clear();
        cascade.scopes.clear();
        cascade.focus_rows.clear();
        cascade.roots.clear();
        cascade.arrow_groups.clear();
        cascade.planes.cover(&forest.trees);

        for (plane, tree) in forest.trees.iter_paint_order() {
            let n = tree.records.len();
            let entries_base = cascade.entries.len() as u32;
            let plane_cascade = &mut cascade.planes[plane];
            plane_cascade.reset_for(n, entries_base);
            self.stack.clear();
            let full_complete = self.run_tree(
                TreeSource {
                    tree,
                    layout: &source.layout[plane],
                    display_scale: source.display.scale_factor(),
                },
                &mut cascade.planes[plane],
                &mut TreeSink {
                    entries: &mut cascade.entries,
                    hits: &mut cascade.hits,
                    scopes: &mut cascade.scopes,
                    focus_rows: &mut cascade.focus_rows,
                    roots: &mut cascade.roots,
                    arrow_groups: &mut cascade.arrow_groups,
                    plane,
                    root: None,
                    next_root: 0,
                },
            );
            debug_assert!(full_complete);
            let plane_cascade = &mut cascade.planes[plane];
            plane_cascade
                .arena_hashes
                .copy_from_slice(&tree.rollups.subtree);
            plane_cascade.paint_counts = tree.fingerprint.paint_counts;
            debug_assert_eq!(
                cascade.entries.len() as u32 - entries_base,
                n as u32,
                "run_tree must emit one entry per recorded node",
            );
        }

        // `pre_record` clears `cur` before relayout can query the preceding responses. The buffers
        // swap every frame; hashbrown `clone_from` reallocates when bucket counts differ.
        cascade.resolved.clear();
        cascade.resolved.extend(forest.ids.resolved());
        cascade.by_id.clear();
        cascade.by_id.reserve(cascade.resolved.len());
        cascade.by_id.extend(
            cascade
                .resolved
                .iter()
                .filter_map(|row| Some((row.id, row.endpoint?))),
        );
    }
}

/// Stamp `cascade`, now built from `forest`, with `key`, and list its backdrops' keys.
fn seal(forest: &Forest, key: CascadeKey, cascade: &mut Cascade) {
    cascade.key = Some(key);
    let Cascade {
        planes,
        backdrop_keys,
        ..
    } = cascade;
    backdrop_keys.refill(
        forest
            .trees
            .iter_paint_order()
            .flat_map(|(plane, _)| planes[plane].backdrops.iter().map(|backdrop| backdrop.key)),
    );
}

/// A cascade whose key keeps its structure still has one entry per node and one arena column per
/// plane, in `forest`'s paint order.
fn debug_assert_retained_fits(forest: &Forest, cascade: &Cascade) {
    debug_assert_eq!(cascade.entries.len(), forest.total_nodes());
    let mut entries_base = 0u32;
    for (plane, tree) in forest.trees.iter_paint_order() {
        let n = tree.records.len();
        let plane_cascade = &cascade.planes[plane];
        debug_assert_eq!(plane_cascade.entries_base, entries_base);
        debug_assert_eq!(
            plane_cascade.arena_hashes.len(),
            n,
            "retained arena column outlived its plane",
        );
        entries_base += n as u32;
    }
}

#[inline]
const fn finalize_frame(stack: &mut [Frame], subtree_paint_rects: &mut [Rect], popped: &Frame) {
    subtree_paint_rects[popped.node_idx] = popped.subtree_paint_rect;
    if let Some(parent) = stack.last_mut() {
        parent.subtree_paint_rect = parent.subtree_paint_rect.union(popped.subtree_paint_rect);
    }
}

impl CascadeEngine {
    /// Walks one tree, writing its cascade columns. Returns whether it *completed*; only the
    /// incremental path returns `false`, when a node's repaired paint span changes length and the
    /// caller must repack the plane.
    ///
    /// **Incremental recompute.** A node whose [`CascadeInputHash`] (inherited state and own rect),
    /// offer class and subtree rollup all held keeps its rows; a moved transform or clip changes every child's
    /// prefix, so the change reaches exactly its subtree. A clean node is skipped with its
    /// subtree (`layout`'s module doc, "A subtree's rects follow from its node"). A length within
    /// the zero tolerance of [`float_hash::canon_bits`] reads as 0; a scale has no tolerance, as it
    /// multiplies lengths of any size.
    fn run_tree<S: RowSink>(
        &mut self,
        source: TreeSource<'_>,
        plane_cascade: &mut PlaneCascade,
        sink: &mut S,
    ) -> bool {
        let TreeSource {
            tree,
            layout,
            display_scale,
        } = source;
        let n = tree.records.len() as u32;
        let layout_col = tree.records.layout();
        let attrs_col = tree.records.attrs();
        let ends = tree.records.subtree_end();
        let subtree_hashes = tree.rollups.subtree.as_slice();
        let root_prefix = CascadeCtx::ROOT.prefix();

        let mut i: u32 = 0;
        while i < n {
            while let Some(popped) = self.stack.pop_if(|top| i >= top.subtree_end) {
                finalize_frame(
                    &mut self.stack,
                    &mut plane_cascade.subtree_paint_rects,
                    &popped,
                );
            }
            let top = self.stack.last();
            let parent = top.map_or(CascadeCtx::ROOT, |frame| frame.cascade);
            let parent_prefix = top.map_or(&root_prefix, |frame| &frame.cascade_prefix);

            let idx = i as usize;
            let id = NodeId(i);
            let attrs = attrs_col[idx];
            let layout_core = layout_col[idx];

            let inherited = parent.inherited.child(attrs, layout_core.meta.visibility());
            let Inherited {
                disabled,
                invisible,
            } = inherited;

            let layout_rect = layout.rect[idx];
            let subtree_end = ends[idx].end();
            let has_children = ends[idx].has_children(idx);
            let mode = LayoutMode::from(layout_core.meta);
            let outside = drivers::outside_input(tree, layout, id, mode);
            let cascade_input =
                CascadeInputHash::finish(parent_prefix, layout_rect, outside, invisible);
            let offer_class = layout.offer_classes[idx];
            let clean = S::INCREMENTAL
                && plane_cascade.cascade_inputs[idx] == cascade_input
                && plane_cascade.offer_classes[idx] == offer_class
                && plane_cascade.arena_hashes[idx] == subtree_hashes[idx];
            if clean {
                if let Some(parent_frame) = self.stack.last_mut() {
                    parent_frame.subtree_paint_rect = parent_frame
                        .subtree_paint_rect
                        .union(plane_cascade.subtree_paint_rects[idx]);
                }
                i = subtree_end;
                continue;
            }

            let screen_rect = parent.transform.apply_rect(layout_rect);
            let visible_rect = paint_rect::clip_screen(screen_rect, parent.clip);
            // The transform descendants inherit and direct shapes paint under
            // (`Panel::transform`): `parent ∘ self_anchored`. `compute_paint_rect` reuses it.
            let desc_transform = match tree.anchored_transform(id, layout_rect) {
                Some(t) => parent.transform.compose(t),
                None => parent.transform,
            };
            let clips = attrs.clip_mode().is_clip();
            // The encoder pushes this inner box as the clip mask before the body; clipping here
            // keeps shape damage and child clips matching what paints (else a TextEdit's tall text
            // shape damages past the editor on every scroll).
            let mask_screen = clips.then(|| {
                parent
                    .transform
                    .apply_rect(layout_core.inner_rect(layout_rect))
            });
            let shape_clip = match mask_screen {
                Some(mask) => Some(paint_rect::clip_screen(mask, parent.clip)),
                None => parent.clip,
            };
            let own_rounded = mask_screen.and_then(|mask| {
                let corners = tree.rounded_corners(id, layout_rect)?;
                Some(parent.rounded_within(mask, corners))
            });
            // Invisible nodes never paint; a `Rect::ZERO` rollup seed keeps a hidden subtree from
            // inflating the ancestor's `subtree_paint_rect` and defeating the cull.
            let ctx = PaintRectCtx {
                tree,
                layout,
                node: id,
                visible_rect,
                parent_transform: parent.transform,
                parent_clip: parent.clip,
                shape_clip,
                shape_transform: desc_transform,
                own_clip: own_rounded.unwrap_or_default(),
                display_scale,
                clips,
                has_children,
                invisible,
            };
            let paint_rect = if S::INCREMENTAL {
                self.counters.refreshed_node();
                let old_span = plane_cascade.paint_arena.node_spans[idx];
                self.paint_rows.clear();
                let paint = ctx.compute_paint_rect(&mut self.paint_rows);
                if old_span.len != paint.span.len {
                    return false;
                }
                plane_cascade.paint_arena.rows[old_span.range()].copy_from_slice(&self.paint_rows);
                paint.rect
            } else {
                let paint = ctx.compute_paint_rect(&mut plane_cascade.paint_arena.rows);
                plane_cascade.paint_arena.node_spans[idx] = paint.span;
                paint.rect
            };
            let subtree_seed = if invisible { Rect::ZERO } else { paint_rect };
            if S::INCREMENTAL {
                plane_cascade.arena_hashes[idx] = subtree_hashes[idx];
            } else {
                plane_cascade.subtree_ends[idx] = subtree_end;
            }
            plane_cascade.cascade_inputs[idx] = cascade_input;
            plane_cascade.offer_classes[idx] = offer_class;
            plane_cascade.shape_scales[idx] = desc_transform.scale();
            sink.emit(
                tree,
                plane_cascade,
                NodeRows {
                    node: idx,
                    root: self.stack.is_empty(),
                    visible_rect,
                    transform: parent.transform,
                    disabled,
                    invisible,
                },
            );
            plane_cascade.subtree_paint_rects[idx] = subtree_seed;

            if has_children {
                let cascade = CascadeCtx {
                    transform: desc_transform,
                    clip: shape_clip,
                    rounded: own_rounded.unwrap_or(parent.rounded),
                    inherited,
                };
                self.stack.push(Frame {
                    cascade,
                    subtree_end,
                    node_idx: idx,
                    subtree_paint_rect: subtree_seed,
                    cascade_prefix: cascade.prefix(),
                });
            } else if let Some(parent_frame) = self.stack.last_mut() {
                // Leaf: no frame; its slot holds the seed, folded into the parent. Skips a Frame
                // push/pop and prefix hashing.
                parent_frame.subtree_paint_rect =
                    parent_frame.subtree_paint_rect.union(subtree_seed);
            }
            i += 1;
        }
        while let Some(popped) = self.stack.pop() {
            finalize_frame(
                &mut self.stack,
                &mut plane_cascade.subtree_paint_rects,
                &popped,
            );
        }
        plane_cascade.list_backdrops(source.tree, source.layout, source.display_scale);
        true
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::Cascade;
    use crate::cascade::cascade_key::CascadeKey;
    use crate::cascade::cascade_source::CascadeSource;
    use crate::cascade::engine::{CascadeEngine, seal};

    impl CascadeEngine {
        /// Rebuilds every row from `source`, whatever the cascade holds.
        pub(crate) fn run_full(&mut self, source: CascadeSource<'_>, cascade: &mut Cascade) {
            self.rebuild(source, cascade);
            seal(source.forest, CascadeKey::new(source), cascade);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::engine::CascadeEngine;
    use crate::cascade::paint::Paint;
    use crate::internals::scratch_report;

    impl CascadeEngine {
        /// The last node's rows the incremental walk recomputed.
        pub(crate) fn paint_rows(&self) -> &[Paint] {
            &self.paint_rows
        }

        pub(crate) fn scratch_bytes(&self) -> usize {
            let Self {
                stack,
                paint_rows,
                counters: _,
            } = self;
            scratch_report::vec_bytes(stack) + scratch_report::vec_bytes(paint_rows)
        }
    }
}
