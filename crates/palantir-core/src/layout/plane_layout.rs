//! One plane's layout output.

use std::hash::{Hash as _, Hasher as _};
use std::iter;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::layout::inside_stamp::InsideStamp;
use crate::layout::measure_cols::MeasureCols;
use crate::layout::nowhere::Nowhere;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::math::float_hash::FloatHash;
use crate::scene::tree::Tree;
use crate::text::shaped_text::ShapedText;

/// Per-layer layout output: the SoA columns, indexed by `NodeId.0`, that the encoder and hit index
/// read after layout. Intermediate scratch lives on `LayoutScratch`; capacity is reused across
/// frames via `resize_for`.
#[derive(Debug, Default)]
pub struct PlaneLayout {
    pub rect: Vec<Rect>,
    /// Per node, what the rects and the text inside it follow from beside its authoring and its own
    /// rect.
    pub(crate) inside: Vec<InsideStamp>,
    pub scroll_content: Vec<Size>,
    /// Per node, the least extent its content leaves it on each axis, margin-inclusive: what a
    /// grid's `Hug` or `Fill` track around it does not go below.
    pub(crate) content_floors: Vec<Size>,
    /// Each text run of the plane as it was shaped, in record order; `None` for one that was not,
    /// as its node is gone. A leaf's are shaped as it is measured, a container's once it is
    /// arranged, at its final inner width.
    ///
    /// A container that paints nothing may hold runs of an earlier width: nothing reads them, and
    /// it shapes them again when it shows.
    pub runs: Vec<Option<ShapedText>>,
    /// The subtrees a panel put nowhere: gone as collapsed ones are, which their rects of no size do
    /// not say, as a text paints past its box.
    pub nowhere: Nowhere,
    /// [`Self::output_hash`], taken once the rects are final, so a run that
    /// keeps its output keeps it too.
    output_hash: ContentHash,
}

impl PlaneLayout {
    /// Destructured so a column added to `PlaneLayout` cannot be left un-resized.
    pub(super) fn resize_for(&mut self, tree: &Tree) {
        let n = tree.cur.nodes.len();
        let Self {
            rect,
            scroll_content,
            runs,
            nowhere,
            // Written again by `finish` once the rects are.
            inside: _,
            content_floors: _,
            output_hash: _,
        } = self;
        rect.clear();
        rect.resize(n, Rect::ZERO);
        scroll_content.clear();
        scroll_content.resize(n, Size::ZERO);
        runs.clear();
        runs.resize(tree.run_count(), None);
        nowhere.clear();
    }

    /// The text the shape `shape_idx` of `tree` was shaped to.
    ///
    /// # Panics
    ///
    /// Panics where it was not, as its node is gone.
    #[inline]
    pub fn shaped(&self, tree: &Tree, shape_idx: u32) -> ShapedText {
        self.runs[tree.run_at(shape_idx)].expect("the text of a node that paints is shaped")
    }

    /// The content of the viewport beside a node laid out by `layout`, which that reads from outside
    /// the node's subtree; `None` where the layout stands beside none.
    #[inline]
    pub(super) fn content_beside(&self, tree: &Tree, layout: NodeLayout) -> Option<Size> {
        let NodeLayout::Stored(id) = layout else {
            return None;
        };
        let viewport = tree.layout_def(id).viewport?;
        Some(self.scroll_content[viewport.idx()])
    }

    /// Summary of the arranged rects and their stamps for the cascade key (`CascadeKey::new`): a
    /// cascade built against others is neither skipped nor repaired in place.
    pub const fn output_hash(&self) -> ContentHash {
        self.output_hash
    }

    /// Fills [`Self::inside`] and [`Self::content_floors`] from what `measure` left of `tree` and
    /// hashes the stamps with the final rects: the one writer of all three, which
    /// `LayoutEngine::run` calls once a plane's rects are final.
    ///
    /// The rects under `FloatHash`'s visual canonicalization, the tolerance the cascade's per-node check
    /// (`CascadeInputHash::finish`) reads each rect under: a shift that check reads as held would
    /// only run a cascade that keeps every row.
    pub(super) fn finish(&mut self, tree: &Tree, measure: &MeasureCols) {
        debug_assert_eq!(measure.len(), self.rect.len());
        self.inside.clear();
        self.inside.extend(
            iter::zip(&measure.stable_from, &measure.available)
                .map(|(&stable_from, &available)| InsideStamp::new(stable_from, available)),
        );
        for &node in &tree.cur.beside_viewport {
            let layout = tree.cur.nodes.layout()[node.idx()].meta.layout();
            let outside = self
                .content_beside(tree, layout)
                .expect("the layout of a listed node stands beside a viewport");
            self.inside[node.idx()].add_read(outside);
        }
        self.content_floors.clear();
        self.content_floors
            .extend(
                iter::zip(&measure.intrinsics, &measure.floor).map(|(intrinsics, floor)| {
                    // Not asked for at a fixed width, which is the floor then.
                    let min_content = intrinsics.get(Axis::X, LenReq::MinContent);
                    let w = if min_content.is_nan() {
                        floor.w
                    } else {
                        min_content
                    };
                    Size::new(w, floor.h)
                }),
            );
        self.output_hash = self.hash_output();
    }

    fn hash_output(&self) -> ContentHash {
        // A hasher a column, as the lanes of xxHash: in one, each word waits for the word before it.
        let [mut mins, mut sizes, mut stamps] = [const { Hasher::new() }; 3];
        for (rect, stamp) in iter::zip(&self.rect, &self.inside) {
            rect.min.hash_visual(&mut mins);
            rect.size.hash_visual(&mut sizes);
            stamp.hash(&mut stamps);
        }
        let mut h = Hasher::new();
        h.write_usize(self.rect.len());
        for column in [mins, sizes, stamps] {
            h.write_u64(column.finish());
        }
        ContentHash::finish(&h)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::size::Size;
    use crate::scene::tree::Tree;
    use crate::scene::tree::iter::TreeItem;
    use crate::scene::tree::node_id::NodeId;
    use crate::shape::record::ShapeRecord;
    use crate::text::shaped_text::ShapedText;

    impl PlaneLayout {
        /// The texts `node` of `tree` holds itself, as they were shaped, in record order. None of a
        /// container that paints nothing, whose [`Self::runs`] may be of an earlier width.
        pub fn node_texts(&self, tree: &Tree, node: NodeId) -> Vec<ShapedText> {
            let idx = node.idx();
            let is_leaf = tree.cur.nodes.layout()[idx].meta.is_leaf();
            let paints = tree.rollups.container_text.contains(idx) && !self.nowhere.holds(idx);
            if !is_leaf && !paints {
                return Vec::new();
            }
            tree.tree_items(node)
                .filter_map(|item| match item {
                    TreeItem::ShapeRecord(idx, ShapeRecord::Text { .. }) => {
                        self.runs[tree.run_at(idx)]
                    }
                    _ => None,
                })
                .collect()
        }

        pub fn content_floors(&self) -> &[Size] {
            &self.content_floors
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::inside_stamp::InsideStamp;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::panels::layout::test_internals::Nowhere;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::align::Align;
    use crate::primitives::layout::node_layout::NodeLayout;
    use crate::primitives::layout::offer;
    use crate::scene::tree::Tree;
    use crate::scene::tree::layout_def::ViewportAt;
    use crate::scene::tree::node_id::NodeId;

    /// A node's place, its size and the offer it was measured at each change the hash alone, and so
    /// does which node has which: the cascade reads a kept hash as a layout kept whole.
    #[test]
    fn the_output_hash_tells_each_column_and_its_order() {
        let hash = |nodes: &[(Rect, f32)]| {
            let stamp = |offer| {
                let only = Size::new(offer::AT_OFFER_ONLY, offer::AT_OFFER_ONLY);
                InsideStamp::new(only, Size::new(offer, offer))
            };
            let plane = PlaneLayout {
                rect: nodes.iter().map(|&(rect, _)| rect).collect(),
                inside: nodes.iter().map(|&(_, offer)| stamp(offer)).collect(),
                ..PlaneLayout::default()
            };
            plane.hash_output()
        };
        let at = |x: f32, w: f32| Rect::new(x, 0.0, w, 10.0);
        let base = [(at(0.0, 50.0), 100.0), (at(60.0, 30.0), 200.0)];
        assert_eq!(hash(&base), hash(&base));
        for (label, nodes) in [
            ("moved", [(at(0.0, 50.0), 100.0), (at(61.0, 30.0), 200.0)]),
            ("resized", [(at(0.0, 50.0), 100.0), (at(60.0, 31.0), 200.0)]),
            ("offer", [(at(0.0, 50.0), 100.0), (at(60.0, 30.0), 201.0)]),
            (
                "places swapped",
                [(at(60.0, 50.0), 100.0), (at(0.0, 30.0), 200.0)],
            ),
            (
                "sizes swapped",
                [(at(0.0, 30.0), 100.0), (at(60.0, 50.0), 200.0)],
            ),
            (
                "offers swapped",
                [(at(0.0, 50.0), 200.0), (at(60.0, 30.0), 100.0)],
            ),
        ] {
            assert_ne!(hash(&nodes), hash(&base), "{label}");
        }
        assert_ne!(hash(&base[..1]), hash(&base), "a node fewer");
    }

    /// A layout beside a viewport reads the content of that, node 1 here, and is the sole
    /// one to: a layout beside none answers `None`, as what core runs for itself does.
    #[test]
    fn only_a_layout_beside_a_viewport_reads_outside_its_subtree() {
        let mut tree = Tree::default();
        let viewport = ViewportAt {
            id: WidgetId::from_hash("viewport"),
            node: NodeId(1),
        };
        let beside = tree.push_layout(Some(viewport), Nowhere, []);
        let alone = tree.push_layout(None, Nowhere, []);
        let content = Size::new(30.0, 70.0);
        let plane = PlaneLayout {
            scroll_content: vec![Size::ZERO, content],
            ..PlaneLayout::default()
        };
        for (layout, want) in [
            (NodeLayout::Leaf, None),
            (NodeLayout::Layers(Align::default()), None),
            (NodeLayout::Stored(alone), None),
            (NodeLayout::Stored(beside), Some(content)),
        ] {
            assert_eq!(plane.content_beside(&tree, layout), want, "{layout:?}");
        }
    }
}
