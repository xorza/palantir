//! The transform in force during a compose pass, and its stack.

use crate::renderer::frontend::composer::physical_map::PhysicalMap;
use glam::Vec2;
use palantir_core::parts::{EdgeRounding, translate_scale};
use palantir_core::{Rect, TranslateScale};

/// The walk transform: the live product every draw is placed by, plus the ancestors a
/// `PopTransform` restores. The `Vec` is kept across frames for capacity.
#[derive(Debug, Default)]
pub(super) struct TransformStack {
    /// Ancestor products, innermost last.
    saved: Vec<TranslateScale>,
    cur: TranslateScale,
    /// The display's logical-to-physical factor, fixed for a pass.
    display_scale: f32,
    /// `cur` between physical px: its translation times `display_scale`, its scale as is. Kept in
    /// step with `cur` so a draw reads it instead of rebuilding it.
    physical: TranslateScale,
}

impl TransformStack {
    pub(super) fn clear(&mut self, display_scale: f32) {
        self.saved.clear();
        self.display_scale = display_scale;
        self.set(TranslateScale::IDENTITY);
    }

    const fn set(&mut self, cur: TranslateScale) {
        self.cur = cur;
        self.physical = translate_scale::in_units_of(cur, self.display_scale);
    }

    /// Physical px per owner-local unit under the live product.
    pub(super) const fn physical_scale(&self) -> f32 {
        self.physical.scale() * self.display_scale
    }

    /// `rect`, in logical px under the live product, in physical px: scaled by the display and the
    /// product, landed per `edges`, then moved by the product's translation exactly. So an edge is
    /// at most half a physical pixel off at any zoom, and a translation moves landed geometry by
    /// sub-pixel steps. Refused: landing before the product's scale, as Blink snaps layout and
    /// applies the transform after, which leaves an edge half the zoom off what is drawn to it;
    /// landing after the translation, which moves every animated one by whole pixels and holds slow
    /// motion still for frames.
    pub(super) fn physical_rect(&self, rect: Rect, edges: EdgeRounding) -> Rect {
        let landed = edges.scale(rect, self.physical_scale());
        Rect {
            min: landed.min + self.physical.translation(),
            size: landed.size,
        }
    }

    /// The map from an owner's local space, at `origin`, to physical px under the live product.
    pub(super) const fn physical_map(&self, origin: Vec2) -> PhysicalMap {
        PhysicalMap::new(self.cur, origin, self.display_scale)
    }

    pub(super) const fn cur(&self) -> TranslateScale {
        self.cur
    }

    pub(super) const fn scale(&self) -> f32 {
        self.cur.scale()
    }

    pub(super) const fn apply_rect(&self, rect: Rect) -> Rect {
        self.cur.apply_rect(rect)
    }

    pub(super) fn push(&mut self, t: TranslateScale) {
        self.saved.push(self.cur);
        self.set(self.cur.compose(t));
    }

    /// Panics on a `PopTransform` with no matching push (a malformed paint stream).
    pub(super) fn pop(&mut self) {
        let restored = self
            .saved
            .pop()
            .expect("PopTransform without matching PushTransform");
        self.set(restored);
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::renderer::frontend::composer::transform_stack::TransformStack;
    use palantir_core::suite_internals::heap;

    impl TransformStack {
        pub(crate) const fn scratch_bytes(&self) -> usize {
            let Self { saved, .. } = self;
            heap::vec_bytes(saved)
        }
    }
}
