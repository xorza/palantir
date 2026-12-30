//! One plane's layout output.

use std::hash::{Hash as _, Hasher as _};
use std::iter;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::layout::measure_cols::MeasureCols;
use crate::layout::nowhere::Nowhere;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::offer::OfferClass;
use crate::primitives::math::float_hash::FloatHash;
use crate::scene::tree::Tree;
use crate::text::shaped_text::ShapedText;

/// Per-layer layout output: the SoA columns, indexed by `NodeId.0`, that the encoder and hit index
/// read after layout. Intermediate scratch lives on `LayoutScratch`; capacity is reused across
/// frames via `resize_for`.
#[derive(Debug, Default)]
pub struct PlaneLayout {
    pub rect: Vec<Rect>,
    /// Per node, the class of the offer it was measured at: what the rects and the text inside it
    /// follow from beside its authoring and its own rect.
    pub(crate) offer_classes: Vec<OfferClass>,
    pub scroll_content: Vec<Size>,
    /// Per node, the least extent its content leaves it on each axis, margin-inclusive: what a
    /// grid's `Hug` or `Fill` track around it does not go below.
    pub(crate) content_floors: Vec<Size>,
    /// Flat per-frame buffer of shaped text runs, indexed via `text_spans[node]`. Leaf text appends
    /// during measure (it drives desired size); container text after arrange, against its final padded
    /// width.
    pub text_shapes: Vec<ShapedText>,
    /// Per-node `Span` into `text_shapes`; empty for nodes that didn't shape text. Same length as `rect`.
    pub text_spans: Vec<Span>,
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
        let n = tree.records.len();
        let Self {
            rect,
            scroll_content,
            text_shapes,
            text_spans,
            nowhere,
            // Written again by `finish` once the rects are.
            offer_classes: _,
            content_floors: _,
            output_hash: _,
        } = self;
        rect.clear();
        rect.resize(n, Rect::ZERO);
        scroll_content.clear();
        scroll_content.resize(n, Size::ZERO);
        // Flat, not per-node: spans index into it.
        text_shapes.clear();
        text_spans.clear();
        text_spans.resize(n, Span::default());
        nowhere.clear();
    }

    /// Summary of the arranged rects and offer classes for the cascade key (`CascadeKey::new`): a
    /// cascade built against others is neither skipped nor repaired in place.
    pub const fn output_hash(&self) -> ContentHash {
        self.output_hash
    }

    /// Fills [`Self::offer_classes`] and [`Self::content_floors`] from what `measure` left and
    /// hashes the classes with the final rects: the one writer of all three, which
    /// `LayoutEngine::run` calls once a plane's rects are final.
    ///
    /// The rects under `FloatHash`'s visual canonicalization, the tolerance the cascade's per-node check
    /// (`CascadeInputHash::finish`) reads each rect under: a shift that check reads as held would
    /// only run a cascade that keeps every row.
    pub(super) fn finish(&mut self, measure: &MeasureCols) {
        debug_assert_eq!(measure.len(), self.rect.len());
        self.offer_classes.clear();
        self.offer_classes.extend(
            iter::zip(&measure.stable_from, &measure.available)
                .map(|(&stable_from, &available)| OfferClass::new(stable_from, available)),
        );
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
        // A hasher a column, as the lanes of xxHash: in one, each word waits for the word before it.
        let [mut mins, mut sizes, mut classes] = [const { Hasher::new() }; 3];
        for (rect, class) in iter::zip(&self.rect, &self.offer_classes) {
            rect.min.hash_visual(&mut mins);
            rect.size.hash_visual(&mut sizes);
            class.hash(&mut classes);
        }
        let mut h = Hasher::new();
        h.write_usize(self.rect.len());
        for column in [mins, sizes, classes] {
            h.write_u64(column.finish());
        }
        self.output_hash = ContentHash::finish(&h);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::size::Size;

    impl PlaneLayout {
        pub fn content_floors(&self) -> &[Size] {
            &self.content_floors
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::measure_cols::MeasureCols;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::size::Size;

    /// A node's place, its size and the offer it was measured at each change the hash alone, and so
    /// does which node has which: the cascade reads a kept hash as a layout kept whole.
    #[test]
    fn the_output_hash_tells_each_column_and_its_order() {
        let hash = |nodes: &[(Rect, f32)]| {
            let mut measure = MeasureCols::default();
            measure.resize_for(nodes.len());
            for (available, &(_, offer)) in measure.available.iter_mut().zip(nodes) {
                *available = Size::new(offer, offer);
            }
            let mut plane = PlaneLayout {
                rect: nodes.iter().map(|&(rect, _)| rect).collect(),
                ..PlaneLayout::default()
            };
            plane.finish(&measure);
            plane.output_hash()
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
}
