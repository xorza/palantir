//! [`Recorded`]: what one pass recorded of the nodes of a plane, and what changed in it since the
//! last one.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::panels::child_data::ChildData;
use crate::panels::settings_tables::{ChildAt, SettingsTables};
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::input::key_scope::KeyScope;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::node_settings::NodeSettings;
use crate::scene::tree::layout_def::LayoutDef;
use crate::scene::tree::node_chords::NodeChords;
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::node_record::NodeRecords;
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::paint_animation::PaintAnimation;
use std::hash::Hash as _;
use std::mem;
use std::ops::Range;

/// All that [`SubtreeRollups`](crate::scene::tree::subtree_rollups::SubtreeRollups) are made from,
/// but for the shapes, whose hashes stand for them. A tree holds two, this pass's and the last
/// one's, which trade places as a pass opens, so neither allocates once warm. Refused: the shapes
/// here too, 144 bytes a record of which the next pass compares the hash alone.
#[derive(Debug, Default)]
pub struct Recorded {
    pub nodes: NodeRecords,
    pub bounds: Vec<BoundsExtras>,
    pub transforms: Vec<TranslateScale>,
    /// One row per node with chrome or `ClipMode::Rounded`; a rounded clip keeps its row even for
    /// a noop paint so the encoder can read `chrome.radius`.
    pub chrome: Vec<ChromeRow>,
    /// Per-shape authoring hash, parallel to `Tree::shapes`. Keys the per-shape damage diff.
    pub shape_hashes: Vec<ContentHash>,
    /// What [`NodeLayout::Stored`](crate::primitives::layout::node_layout::NodeLayout::Stored)
    /// points into.
    pub(crate) layout_defs: Vec<LayoutDef>,
    /// The nodes whose layout reads the content of a viewport, in tree order: few, where a look at
    /// each node of the plane would find them.
    pub(crate) beside_viewport: Vec<NodeId>,
    /// What a panel recorded its children with.
    pub(crate) child_data: ChildData,
    /// The chords input scopes name, in tree order.
    pub(super) chords: Vec<NodeChords>,
    /// Whether the tree's rollups were made from these columns, which a pass that never reached
    /// `Tree::post_record` leaves unset.
    pub(super) rolled: bool,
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

impl Recorded {
    /// Capacity kept.
    pub(super) fn clear(&mut self) {
        let Self {
            nodes,
            bounds,
            transforms,
            chrome,
            shape_hashes,
            layout_defs,
            beside_viewport,
            child_data,
            chords,
            rolled,
        } = self;
        nodes.clear();
        bounds.clear();
        transforms.clear();
        chrome.clear();
        shape_hashes.clear();
        layout_defs.clear();
        beside_viewport.clear();
        child_data.clear();
        chords.clear();
        *rolled = false;
    }

    /// Where the layout of its parent finds what `id` was set to in [`Self::settings_tables`].
    #[inline]
    pub(crate) const fn child_at(&self, id: NodeId) -> ChildAt {
        let extras = self.nodes.extras()[id.idx()];
        ChildAt {
            node_idx: id.0,
            bounds_idx: extras.bounds,
            data_idx: extras.child_data,
        }
    }

    #[inline]
    pub(crate) fn settings_tables(&self) -> SettingsTables<'_> {
        SettingsTables {
            layouts: self.nodes.layout(),
            bounds: &self.bounds,
            child_data: &self.child_data,
        }
    }

    #[inline]
    pub(crate) fn settings(&self, id: NodeId) -> NodeSettings<'_> {
        self.settings_tables().settings(self.child_at(id))
    }

    /// The keys the input scope of `id` takes: none where it is no scope.
    #[inline]
    pub(crate) fn key_scope(&self, id: NodeId) -> KeyScope {
        let attrs = self.nodes.attrs()[id.idx()];
        let keys = KeyScope::new(attrs.key_filter());
        if !attrs.has_chords() {
            return keys;
        }
        let row = self
            .chords
            .binary_search_by_key(&id.0, |row| row.node.0)
            .expect("a node flagged with chords has a row of them");
        keys.with_chords(self.chords[row].chords)
    }

    /// Folds `animation` into shape `idx`'s hash, so starting, stopping or changing an animation
    /// reads as a change to every hash-keyed gate.
    pub(crate) fn fold_paint_animation(&mut self, idx: u32, animation: &PaintAnimation) {
        let slot = &mut self.shape_hashes[idx as usize];
        let mut h = Hasher::new();
        slot.hash(&mut h);
        animation.hash_static(&mut h);
        *slot = ContentHash::finish(&h);
    }

    /// What changed since `last`. Each column is compared as the rollups read it: shapes and
    /// chrome by hash, the rest field by field.
    pub(super) fn change_from(&self, last: &Self) -> RollupChange {
        let same_structure = last.rolled
            && self.nodes.len() == last.nodes.len()
            && self.shape_hashes.len() == last.shape_hashes.len()
            && same_bytes(self.nodes.widget_id(), last.nodes.widget_id())
            && same_bytes(self.nodes.subtree_end(), last.nodes.subtree_end())
            && same_bytes(self.nodes.shape_span(), last.nodes.shape_span())
            && same_bytes(self.nodes.attrs(), last.nodes.attrs())
            && same_bytes(self.nodes.extras(), last.nodes.extras())
            && same_bytes(self.nodes.layout(), last.nodes.layout())
            && all_alike(&self.bounds, &last.bounds, PartialEq::eq)
            && all_alike(&self.layout_defs, &last.layout_defs, PartialEq::eq)
            && all_alike(&self.child_data.rows, &last.child_data.rows, PartialEq::eq)
            && self.chords == last.chords;
        if !same_structure {
            return RollupChange::Structure;
        }
        let same_values = same_bytes(&self.shape_hashes, &last.shape_hashes)
            && all_alike(&self.transforms, &last.transforms, PartialEq::eq)
            && all_alike(&self.chrome, &last.chrome, |a, b| a.hash == b.hash);
        if same_values {
            RollupChange::Nothing
        } else {
            RollupChange::Values
        }
    }

    /// The nodes whose rollups a [`RollupChange::Values`] since `last` moved.
    pub(super) const fn changed_nodes<'a>(&'a self, last: &'a Self) -> ChangedNodes<'a> {
        ChangedNodes {
            now: self,
            last,
            next: self.nodes.len(),
            nearest: self.nodes.len(),
            shapes_end: self.shape_hashes.len(),
        }
    }
}

/// The nodes a change of values reaches, each after its children: those whose transform, chrome
/// or shapes changed, and their ancestors.
///
/// Openings cut the shapes into runs, and a run belongs to the node it opens with or to ancestors
/// of it, which record on once their children close. So a change in a run counts for the node that
/// opens it: at worst that node is rolled up to the hash it had, and the owner, an ancestor, is
/// always reached.
#[derive(Debug)]
pub(super) struct ChangedNodes<'a> {
    now: &'a Recorded,
    last: &'a Recorded,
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
        let (now, last) = (self.now, self.last);
        let extras = now.nodes.extras()[i];
        extras
            .chrome
            .is_some_and(|s| now.chrome[s.idx()].hash != last.chrome[s.idx()].hash)
            || extras
                .transform
                .is_some_and(|s| now.transforms[s.idx()] != last.transforms[s.idx()])
            || now.shape_hashes[shapes.clone()] != last.shape_hashes[shapes]
    }
}

impl Iterator for ChangedNodes<'_> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        while let Some(i) = self.next.checked_sub(1) {
            self.next = i;
            let shapes_start = self.now.nodes.shape_span()[i].start as usize;
            let shapes = shapes_start..mem::replace(&mut self.shapes_end, shapes_start);
            let subtree_end = self.now.nodes.subtree_end()[i].end() as usize;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::non_max::NonMaxU32;
    use crate::common::span::Span;
    use crate::panels::layout::test_internals::Nowhere;
    use crate::primitives::color::rgba_f16::RgbaF16;
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::shortcut::Shortcut;
    use crate::primitives::layout::align::Align;
    use crate::primitives::layout::layout_core::LayoutCore;
    use crate::primitives::layout::node_layout::NodeLayout;
    use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::SizeSpec;
    use crate::primitives::layout::visibility::Visibility;
    use crate::scene::node::node_flags::NodeFlags;
    use crate::scene::tree::Tree;
    use crate::scene::tree::extras_idx::ExtrasIdx;
    use crate::scene::tree::node_record::NodeRecord;
    use crate::scene::tree::subtree_end::SubtreeEnd;
    use crate::shape::paint::lowered_border::LoweredBorder;
    use crate::shape::paint::lowered_brush::LoweredBrush;
    use crate::shape::paint::lowered_paint::LoweredPaint;
    use crate::shape::paint::lowered_shadow::LoweredShadow;

    /// Two empty passes record equal columns, so only the pairing decides: rollups hold once
    /// `post_record` noted them.
    #[test]
    fn rollups_hold_only_for_a_pass_that_rolled() {
        let mut tree = Tree::default();
        tree.pre_record();
        let change = tree.cur.change_from(&tree.last);
        assert_eq!(change, RollupChange::Structure, "nothing rolled yet");
        tree.cur.rolled = true;
        tree.pre_record();
        let change = tree.cur.change_from(&tree.last);
        assert_eq!(change, RollupChange::Nothing, "the last pass rolled");
        tree.pre_record();
        let change = tree.cur.change_from(&tree.last);
        assert_eq!(
            change,
            RollupChange::Structure,
            "the last pass never rolled"
        );
    }

    /// Records `root` over `inner` and `last`, `inner` over `first` and `second`, each node as `edit`
    /// leaves it. The shapes are, in order: `first`'s, `inner`'s after `first`, `inner`'s after
    /// `second`, `last`'s, `root`'s after `last`. A node's index is its row in the chrome and panel
    /// tables, and the bounds, layout and child data tables hold one row each.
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
                    meta: PackedLayoutMeta::new(
                        NodeLayout::Layers(Align::default()),
                        ScrollAxes::NONE,
                        Align::default(),
                        Visibility::Visible,
                    ),
                },
                attrs: NodeFlags::default(),
                extras: ExtrasIdx {
                    bounds: None,
                    transform: row,
                    chrome: row,
                    child_data: None,
                },
            };
            edit(id, &mut node);
            tree.cur.nodes.push(node);
            tree.cur.transforms.push(TranslateScale::IDENTITY);
            tree.cur.chrome.push(ChromeRow {
                paint: LoweredPaint {
                    fill: LoweredBrush::Solid(RgbaF16::TRANSPARENT),
                    border: LoweredBorder::NONE,
                    shadow: LoweredShadow::default(),
                },
                corners: Corners::ZERO,
                hash: ContentHash::of(id),
            });
        }
        tree.cur.shape_hashes.extend((0..5).map(ContentHash::of));
        tree.cur.bounds.push(BoundsExtras::DEFAULT);
        tree.push_layout(None, Nowhere, []);
        tree.cur.child_data.push(0_u32);
    }

    fn end(id: u32, end: u32) -> SubtreeEnd {
        let mut subtree = SubtreeEnd::new_open(id);
        subtree.merge_child(SubtreeEnd::new_open(end - 1));
        subtree
    }

    /// A tree that rolled one pass of [`record`] and holds the next, its nodes as `edit` leaves
    /// them.
    fn recorded_again(edit: impl Fn(usize, &mut NodeRecord)) -> Tree {
        let mut tree = Tree::default();
        record(&mut tree, |_, _| {});
        tree.cur.rolled = true;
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

        let reached = |transforms: &[usize], chrome: &[usize], shapes: &[usize]| {
            let mut tree = recorded_again(|_, _| {});
            for &i in transforms {
                tree.cur.transforms[i] = TranslateScale::from_scale(2.0);
            }
            for &i in chrome {
                tree.cur.chrome[i].hash = ContentHash::of("changed");
            }
            for &i in shapes {
                tree.cur.shape_hashes[i] = ContentHash::of("changed");
            }
            let nodes: Vec<usize> = tree.cur.changed_nodes(&tree.last).collect();
            (tree.cur.change_from(&tree.last), nodes)
        };
        assert_eq!(reached(&[], &[], &[]), (RollupChange::Nothing, vec![]));
        for (transforms, chrome, shapes, nodes) in [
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
                reached(transforms, chrome, shapes),
                (RollupChange::Values, nodes.to_vec()),
                "transforms {transforms:?}, chrome {chrome:?}, shapes {shapes:?}",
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
            let change = tree.cur.change_from(&tree.last);
            assert_eq!(change, RollupChange::Structure, "{label}");
        }

        let tables: [(&str, EditTree); 5] = [
            ("shape count", |tree| {
                tree.cur.shape_hashes.push(ContentHash::of(5));
            }),
            ("bounds", |tree| tree.cur.bounds[0].tab_idx = 1),
            ("stored layout", |tree| {
                tree.cur.layout_defs[0].hash = ContentHash::of("other");
            }),
            ("child data", |tree| {
                tree.cur.child_data.rows.clear();
                tree.cur.child_data.push(1_u32);
            }),
            ("chords", |tree| {
                const CHORDS: [Shortcut; 1] = [Shortcut::ctrl('D')];
                tree.cur.chords.push(NodeChords {
                    node: NodeId(2),
                    chords: &CHORDS,
                });
            }),
        ];
        for (label, edit) in tables {
            let mut tree = recorded_again(|_, _| {});
            edit(&mut tree);
            let change = tree.cur.change_from(&tree.last);
            assert_eq!(change, RollupChange::Structure, "{label}");
        }
    }
}
