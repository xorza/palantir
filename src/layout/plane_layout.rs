//! One plane's layout output.

use std::hash::{Hash as _, Hasher as _};
use std::iter;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::layout::intrinsic::len_req::LenReq;
use crate::layout::measure_cols::MeasureCols;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::offer::OfferClass;
use crate::primitives::math::float_hash::FloatHash;
use crate::scene::tree::Tree;
use crate::text::shaped_text::ShapedText;

/// Per-layer layout output: the SoA columns, indexed by `NodeId.0`, that the encoder and hit index
/// read after layout. Intermediate scratch lives on `LayoutScratch`; capacity is reused across
/// frames via `resize_for`.
#[derive(Debug, Default)]
pub(crate) struct PlaneLayout {
    pub(crate) rect: Vec<Rect>,
    /// Per node, the class of the offer it was measured at: what the rects and the text inside it
    /// follow from beside its authoring and its own rect.
    pub(crate) offer_classes: Vec<OfferClass>,
    pub(crate) scroll_content: Vec<Size>,
    /// Per node, the least extent its content leaves it on each axis, margin-inclusive: what a
    /// grid's `Hug` or `Fill` track around it does not go below.
    pub(crate) content_floors: Vec<Size>,
    /// Flat per-frame buffer of shaped text runs, indexed via `text_spans[node]`. Leaf text appends
    /// during measure (it drives desired size); container text after arrange, against its final padded
    /// width.
    pub(crate) text_shapes: Vec<ShapedText>,
    /// Per-node `Span` into `text_shapes`; empty for nodes that didn't shape text. Same length as `rect`.
    pub(crate) text_spans: Vec<Span>,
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
    }

    /// Summary of the arranged rects and offer classes for the cascade key (`CascadeKey::new`): a
    /// cascade built against others is neither skipped nor repaired in place.
    pub(crate) const fn output_hash(&self) -> ContentHash {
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
                    // A width no grid asked for is not worked out.
                    let min_content = intrinsics[LenReq::MinContent.slot(Axis::X)];
                    let w = if min_content.is_nan() {
                        floor.w
                    } else {
                        min_content
                    };
                    Size::new(w, floor.h)
                }),
            );
        let mut h = Hasher::new();
        h.write_usize(self.rect.len());
        for (rect, class) in iter::zip(&self.rect, &self.offer_classes) {
            rect.hash_visual(&mut h);
            class.hash(&mut h);
        }
        self.output_hash = ContentHash::finish(&h);
    }
}
