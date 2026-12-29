//! What [`Tree::compute_rollups`](crate::scene::tree::Tree) read on the previous pass, so the next
//! one hashes only the nodes that changed.

#[cfg(debug_assertions)]
use crate::common::bit_set::BitSet;
use crate::common::content_hash::ContentHash;
use crate::primitives::layout::track::Track;
use crate::scene::node::bounds_extras::BoundsExtras;
use crate::scene::node::panel_extras::PanelExtras;
use crate::scene::tree::Tree;
use crate::scene::tree::grid_def::GridDef;
use crate::scene::tree::node_record::NodeRecords;
use crate::scene::tree::resolved_scrollbars_def::ResolvedScrollbarsDef;
#[cfg(debug_assertions)]
use crate::scene::tree::subtree_rollups::SubtreeRollups;
use crate::shape::paint::chrome_row::ChromeRow;
use std::mem;
use std::ops::Range;

/// The last pass's recorded columns, swapped out of the tree at `Tree::pre_record` so the buffers
/// trade places and neither allocates once warm. Each column is compared as the rollups read it
/// (shapes and chrome by hash, the rest field by field).
#[derive(Debug, Default)]
pub(super) struct RollupInputs {
    records: NodeRecords,
    bounds_table: Vec<BoundsExtras>,
    panel_table: Vec<PanelExtras>,
    chrome_table: Vec<ChromeRow>,
    shape_hashes: Vec<ContentHash>,
    grid_tracks: Vec<Track>,
    grid_defs: Vec<GridDef>,
    scrollbar_defs: Vec<ResolvedScrollbarsDef>,
    rolled: bool,
    /// Whether the tree's rollups were computed from the columns it holds now; set by
    /// `Tree::post_record` and handed to [`Self::rolled`] by the next [`Self::take_from`], so a
    /// pass that never reached it leaves nothing to keep.
    cur_rolled: bool,
}

/// A tree's recorded columns the rollups read, which [`RollupInputs::take_from`] trades for the
/// last pass's.
#[derive(Debug)]
pub(super) struct RecordedCols<'a> {
    pub(super) records: &'a mut NodeRecords,
    pub(super) bounds_table: &'a mut Vec<BoundsExtras>,
    pub(super) panel_table: &'a mut Vec<PanelExtras>,
    pub(super) chrome_table: &'a mut Vec<ChromeRow>,
    pub(super) shape_hashes: &'a mut Vec<ContentHash>,
    pub(super) grid_tracks: &'a mut Vec<Track>,
    pub(super) grid_defs: &'a mut Vec<GridDef>,
    pub(super) scrollbar_defs: &'a mut Vec<ResolvedScrollbarsDef>,
}

/// What changed in the inputs of the rollups from one pass to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RollupChange {
    Nothing,
    /// Panels, chrome or shapes of some nodes; the nodes and what else they hold are the same.
    Values,
    /// Anything else, or no pass to compare with.
    Structure,
}

impl RollupInputs {
    pub(super) fn take_from(&mut self, tree: RecordedCols<'_>) {
        let RecordedCols {
            records,
            bounds_table,
            panel_table,
            chrome_table,
            shape_hashes,
            grid_tracks,
            grid_defs,
            scrollbar_defs,
        } = tree;
        mem::swap(&mut self.records, records);
        mem::swap(&mut self.bounds_table, bounds_table);
        mem::swap(&mut self.panel_table, panel_table);
        mem::swap(&mut self.chrome_table, chrome_table);
        mem::swap(&mut self.shape_hashes, shape_hashes);
        mem::swap(&mut self.grid_tracks, grid_tracks);
        mem::swap(&mut self.grid_defs, grid_defs);
        mem::swap(&mut self.scrollbar_defs, scrollbar_defs);
        records.clear();
        bounds_table.clear();
        panel_table.clear();
        chrome_table.clear();
        shape_hashes.clear();
        grid_tracks.clear();
        grid_defs.clear();
        scrollbar_defs.clear();
        self.rolled = mem::replace(&mut self.cur_rolled, false);
    }

    pub(super) const fn note_rolled(&mut self) {
        self.cur_rolled = true;
    }

    /// What changed from the last pass to the one `tree` holds.
    pub(super) fn change_to(&self, tree: &Tree) -> RollupChange {
        let (now, last) = (&tree.records, &self.records);
        let same_structure = self.rolled
            && now.len() == last.len()
            && tree.shapes.hashes.len() == self.shape_hashes.len()
            && same_bytes(now.widget_id(), last.widget_id())
            && same_bytes(now.subtree_end(), last.subtree_end())
            && same_bytes(now.shape_span(), last.shape_span())
            && same_bytes(now.attrs(), last.attrs())
            && same_bytes(now.extras(), last.extras())
            && same_bytes(now.layout(), last.layout())
            && all_alike(&tree.bounds_table, &self.bounds_table, PartialEq::eq)
            && all_alike(&tree.grid_tracks, &self.grid_tracks, PartialEq::eq)
            && all_alike(&tree.grid_defs, &self.grid_defs, PartialEq::eq)
            && all_alike(&tree.scrollbar_defs, &self.scrollbar_defs, PartialEq::eq);
        if !same_structure {
            return RollupChange::Structure;
        }
        let same_values = same_bytes(&tree.shapes.hashes, &self.shape_hashes)
            && all_alike(&tree.panel_table, &self.panel_table, PartialEq::eq)
            && all_alike(&tree.chrome_table, &self.chrome_table, |a, b| {
                a.hash == b.hash
            });
        if same_values {
            RollupChange::Nothing
        } else {
            RollupChange::Values
        }
    }

    /// The nodes whose rollups a [`RollupChange::Values`] moved, given the columns it moved in.
    pub(super) const fn changed_nodes<'a>(
        &'a self,
        records: &'a NodeRecords,
        panel_table: &'a [PanelExtras],
        chrome_table: &'a [ChromeRow],
        shape_hashes: &'a [ContentHash],
    ) -> ChangedNodes<'a> {
        ChangedNodes {
            last: self,
            records,
            panel_table,
            chrome_table,
            shape_hashes,
            next: records.len(),
            nearest: records.len(),
            shapes_end: shape_hashes.len(),
        }
    }
}

/// The nodes a change of values reaches, each after its children: those whose panel, chrome or
/// shapes changed, and their ancestors.
///
/// Openings cut the shapes into runs, and a run belongs to the node it opens with or to ancestors
/// of it, which record on once their children close. So a change in a run counts for the node that
/// opens it: at worst that node is rolled up to the hash it had, and the owner, an ancestor, is
/// always reached.
#[derive(Debug)]
pub(super) struct ChangedNodes<'a> {
    last: &'a RollupInputs,
    records: &'a NodeRecords,
    panel_table: &'a [PanelExtras],
    chrome_table: &'a [ChromeRow],
    shape_hashes: &'a [ContentHash],
    /// One past the node to look at next: the walk is in reverse pre-order.
    next: usize,
    /// The node handed out last. No node between it and `next` changed, so a subtree that starts
    /// at `next` holds a change exactly when it reaches this one.
    nearest: usize,
    /// Where the run of shapes the next node opens ends.
    shapes_end: usize,
}

impl ChangedNodes<'_> {
    /// Whether node `i`'s own rows changed, or the `shapes` it opens.
    #[inline]
    fn changed(&self, i: usize, shapes: Range<usize>) -> bool {
        let extras = self.records.extras()[i];
        extras.chrome.is_some_and(|s| {
            self.chrome_table[s.idx()].hash != self.last.chrome_table[s.idx()].hash
        }) || extras
            .panel
            .is_some_and(|s| self.panel_table[s.idx()] != self.last.panel_table[s.idx()])
            || self.shape_hashes[shapes.clone()] != self.last.shape_hashes[shapes]
    }
}

impl Iterator for ChangedNodes<'_> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        while let Some(i) = self.next.checked_sub(1) {
            self.next = i;
            let shapes_start = self.records.shape_span()[i].start as usize;
            let shapes = shapes_start..mem::replace(&mut self.shapes_end, shapes_start);
            let subtree_end = self.records.subtree_end()[i].end() as usize;
            if self.nearest < subtree_end || self.changed(i, shapes) {
                self.nearest = i;
                return Some(i);
            }
        }
        None
    }
}

fn same_bytes<T: bytemuck::NoUninit>(now: &[T], last: &[T]) -> bool {
    bytemuck::cast_slice::<T, u8>(now) == bytemuck::cast_slice::<T, u8>(last)
}

/// Whether `alike` holds for every pair, folded branch-free so runs compare as vectors.
fn all_alike<T>(now: &[T], last: &[T], alike: impl Fn(&T, &T) -> bool) -> bool {
    const CHUNK: usize = 64;
    now.len() == last.len()
        && now
            .chunks(CHUNK)
            .zip(last.chunks(CHUNK))
            .all(|(a, b)| a.iter().zip(b).fold(true, |all, (x, y)| all & alike(x, y)))
}

/// Where `Tree::assert_rollups_hold` keeps the rollups a pass kept while recomputing them.
#[cfg(debug_assertions)]
#[derive(Debug, Default)]
pub(super) struct RollupCheck {
    pub(super) rollups: SubtreeRollups,
    pub(super) container_text: BitSet,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::non_max::NonMaxU32;
    use crate::common::span::Span;
    use crate::primitives::color::rgba_f16::RgbaF16;
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::geometry::translate_scale::TranslateScale;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::layout_mode::LayoutMode;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::SizeSpec;
    use crate::scene::node::layout_core::LayoutCore;
    use crate::scene::node::node_flags::NodeFlags;
    use crate::scene::node::packed_layout_meta::PackedLayoutMeta;
    use crate::scene::scrollbars_def::ScrollbarsDef;
    use crate::scene::tree::extras_idx::ExtrasIdx;
    use crate::scene::tree::node_id::NodeId;
    use crate::scene::tree::node_record::NodeRecord;
    use crate::scene::tree::subtree_end::SubtreeEnd;
    use crate::shape::paint::lowered_border::LoweredBorder;
    use crate::shape::paint::lowered_brush::LoweredBrush;
    use crate::shape::paint::lowered_shadow::LoweredShadow;
    use glam::Vec2;

    /// Two empty passes record equal columns, so only the pairing decides: rollups hold once
    /// `post_record` noted them.
    #[test]
    fn rollups_hold_only_for_a_pass_that_rolled() {
        let mut tree = Tree::default();
        tree.pre_record();
        let change = tree.last_inputs.change_to(&tree);
        assert_eq!(change, RollupChange::Structure, "nothing rolled yet");
        tree.last_inputs.note_rolled();
        tree.pre_record();
        let change = tree.last_inputs.change_to(&tree);
        assert_eq!(change, RollupChange::Nothing, "the last pass rolled");
        tree.pre_record();
        let change = tree.last_inputs.change_to(&tree);
        assert_eq!(
            change,
            RollupChange::Structure,
            "the last pass never rolled"
        );
    }

    /// Records `root` over `inner` and `last`, `inner` over `first` and `second`, each node as `edit`
    /// leaves it. The shapes are, in order: `first`'s, `inner`'s after `first`, `inner`'s after
    /// `second`, `last`'s, `root`'s after `last`. A node's index is its row in the chrome and panel
    /// tables, and the bounds, track, grid and scrollbar tables hold one row each.
    fn record(tree: &mut Tree, edit: impl Fn(usize, &mut NodeRecord)) {
        for (id, (subtree_end, shapes)) in [(5, 0..5), (4, 0..3), (3, 0..1), (4, 2..2), (5, 3..4)]
            .into_iter()
            .enumerate()
        {
            let row = NonMaxU32::new(id as u32);
            let mut node = NodeRecord {
                widget_id: WidgetId::from_hash(id),
                shape_span: Span::new(shapes.start, shapes.end - shapes.start),
                subtree_end: end(id as u32, subtree_end),
                parent: NodeId::NONE,
                layout: LayoutCore {
                    size: SizeSpec::default(),
                    padding: Spacing::ZERO,
                    margin: Spacing::ZERO,
                    meta: PackedLayoutMeta::from(LayoutMode::Canvas),
                },
                attrs: NodeFlags::default(),
                extras: ExtrasIdx {
                    bounds: None,
                    panel: row,
                    chrome: row,
                },
            };
            edit(id, &mut node);
            tree.records.push(node);
            tree.panel_table.push(PanelExtras::DEFAULT);
            tree.chrome_table.push(ChromeRow {
                fill: LoweredBrush::Solid(RgbaF16::TRANSPARENT),
                border: LoweredBorder::NONE,
                corners: Corners::ZERO,
                shadow: LoweredShadow::default(),
                hash: ContentHash::of(id),
                ring: false,
            });
        }
        tree.shapes.hashes.extend((0..5).map(ContentHash::of));
        tree.bounds_table.push(BoundsExtras::DEFAULT);
        tree.grid_tracks.push(Track::HUG);
        tree.grid_defs.push(GridDef {
            rows: Span::new(0, 1),
            cols: Span::new(0, 1),
            spans_rows: false,
            spans_cols: false,
        });
        tree.scrollbar_defs.push(ResolvedScrollbarsDef {
            def: ScrollbarsDef {
                content: WidgetId::from_hash("content"),
                offset: Vec2::ZERO,
                zoom: 1.0,
                axes: ScrollAxes::VERTICAL,
                reserve: Spacing::ZERO,
                padding: Spacing::ZERO,
                bar_thickness: 8.0,
                min_thumb: 16.0,
            },
            content: NodeId(1),
        });
    }

    fn end(id: u32, end: u32) -> SubtreeEnd {
        let mut subtree = SubtreeEnd::new_open(id, false);
        subtree.merge_child(SubtreeEnd::new_open(end - 1, false));
        subtree
    }

    /// A tree that rolled one pass of [`record`] and holds the next, its nodes as `edit` leaves
    /// them.
    fn recorded_again(edit: impl Fn(usize, &mut NodeRecord)) -> Tree {
        let mut tree = Tree::default();
        record(&mut tree, |_, _| {});
        tree.last_inputs.note_rolled();
        tree.pre_record();
        record(&mut tree, edit);
        tree
    }

    /// Exactly the changed nodes and their ancestors, each after its children. A shape a parent
    /// records after a child reaches the node opened before it too.
    #[test]
    fn a_change_of_values_reaches_the_nodes_above_it() {
        const ROOT: usize = 0;
        const INNER: usize = 1;
        const FIRST: usize = 2;
        const SECOND: usize = 3;
        const LAST: usize = 4;

        let reached = |panel: &[usize], chrome: &[usize], shapes: &[usize]| {
            let mut tree = recorded_again(|_, _| {});
            for &i in panel {
                tree.panel_table[i].transform = TranslateScale::from_scale(2.0);
            }
            for &i in chrome {
                tree.chrome_table[i].hash = ContentHash::of("changed");
            }
            for &i in shapes {
                tree.shapes.hashes[i] = ContentHash::of("changed");
            }
            let nodes: Vec<usize> = tree
                .last_inputs
                .changed_nodes(
                    &tree.records,
                    &tree.panel_table,
                    &tree.chrome_table,
                    &tree.shapes.hashes,
                )
                .collect();
            (tree.last_inputs.change_to(&tree), nodes)
        };
        assert_eq!(reached(&[], &[], &[]), (RollupChange::Nothing, vec![]));
        for (panel, chrome, shapes, nodes) in [
            (&[ROOT][..], &[][..], &[][..], &[ROOT][..]),
            (&[], &[INNER], &[], &[INNER, ROOT]),
            (&[SECOND], &[], &[], &[SECOND, INNER, ROOT]),
            (&[], &[], &[0], &[FIRST, INNER, ROOT]),
            (&[], &[], &[1], &[FIRST, INNER, ROOT]),
            (&[], &[], &[2], &[SECOND, INNER, ROOT]),
            (&[], &[], &[3], &[LAST, ROOT]),
            (&[], &[], &[4], &[LAST, ROOT]),
            (&[LAST], &[FIRST], &[2], &[LAST, SECOND, FIRST, INNER, ROOT]),
        ] {
            assert_eq!(
                reached(panel, chrome, shapes),
                (RollupChange::Values, nodes.to_vec()),
                "panels {panel:?}, chrome {chrome:?}, shapes {shapes:?}",
            );
        }
    }

    /// Whatever the walk over changed values does not look at makes it a change of structure.
    #[test]
    fn a_change_past_the_values_is_one_of_structure() {
        type EditNode = fn(&mut NodeRecord);
        type EditTree = fn(&mut Tree);

        let nodes: [(&str, EditNode); 6] = [
            ("widget id", |node| {
                node.widget_id = WidgetId::from_hash("other");
            }),
            ("subtree end", |node| node.subtree_end = end(2, 4)),
            ("shape span", |node| node.shape_span = Span::new(0, 2)),
            ("layout", |node| node.layout.padding = Spacing::all(1.0)),
            ("flags", |node| node.attrs.set_disabled(true)),
            ("extras", |node| node.extras.chrome = None),
        ];
        for (label, edit) in nodes {
            let tree = recorded_again(|id, node| {
                if id == 2 {
                    edit(node);
                }
            });
            let change = tree.last_inputs.change_to(&tree);
            assert_eq!(change, RollupChange::Structure, "{label}");
        }

        let tables: [(&str, EditTree); 5] = [
            ("shape count", |tree| {
                tree.shapes.hashes.push(ContentHash::of(5));
            }),
            ("bounds", |tree| tree.bounds_table[0].tab_idx = 1),
            ("track", |tree| {
                tree.grid_tracks[0] = Track::fixed(9.0);
            }),
            ("grid", |tree| tree.grid_defs[0].spans_rows = true),
            ("scrollbars", |tree| tree.scrollbar_defs[0].def.zoom = 2.0),
        ];
        for (label, edit) in tables {
            let mut tree = recorded_again(|_, _| {});
            edit(&mut tree);
            let change = tree.last_inputs.change_to(&tree);
            assert_eq!(change, RollupChange::Structure, "{label}");
        }
    }
}
