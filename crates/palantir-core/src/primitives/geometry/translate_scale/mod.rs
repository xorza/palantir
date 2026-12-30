//! The transform a node can carry: uniform scale plus translation, which layout and hit-test
//! paths can invert exactly.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::domain::{self, is_approx_zero, vec2};
use crate::primitives::math::float_hash::FloatHash;
use glam::Vec2;
use std::hash;

/// A 2D transform with uniform scale and translation, like `kurbo::TranslateScale`, used for
/// pan/zoom of `Panel` subtrees. Stricter than a full affine (no rotation, skew or non-uniform
/// scale), which keeps axis-aligned rects axis-aligned for scissor and hit-test math, and the
/// rounded-rect SDF shader unchanged. Mirroring is excluded: it needs a full affine and min/max
/// handling throughout layout, hit-testing and paint.
///
/// Translation is finite and scale positive and finite; what the operations compute saturates
/// there. `compose(p) = self(other(p))`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct TranslateScale {
    translation: Vec2,
    scale: f32,
}

impl TranslateScale {
    /// No translation, unit scale.
    pub const IDENTITY: Self = Self {
        translation: Vec2::ZERO,
        scale: 1.0,
    };

    /// True when this transform won't visibly move descendants: its scale is 1 and its translation
    /// within the UI epsilon of none, as animation or a lerp leaves it. The scale has no tolerance,
    /// as content far from the origin moves by its distance times it.
    #[inline]
    pub const fn is_identity(self) -> bool {
        self.scale == 1.0
            && is_approx_zero(self.translation.x)
            && is_approx_zero(self.translation.y)
    }

    /// Construct a validated transform. `translation` is an *offset* per axis, `scale` *positive*.
    ///
    /// # Panics
    ///
    /// Panics unless both translation axes are
    /// [offsets](crate::widget::domain::is_offset) and `scale` is
    /// [positive](crate::widget::domain::is_positive).
    #[track_caller]
    pub const fn new(translation: Vec2, scale: f32) -> Self {
        Self {
            translation: vec2::offset(translation),
            scale: domain::positive(scale),
        }
    }

    /// Build from the parts the operations below compute, which saturate: two finite scales can
    /// multiply past the largest `f32` or below the least, and a pivot can overflow a translation.
    /// Such a transform puts all it holds outside any window.
    const fn from_parts(translation: Vec2, scale: f32) -> Self {
        let translation = saturated(translation);
        let scale = scale.clamp(f32::MIN_POSITIVE, f32::MAX);
        debug_assert!(vec2::is_offset(translation), "{}", domain::OFFSET_RULE);
        debug_assert!(domain::is_positive(scale), "{}", domain::POSITIVE_RULE);
        Self { translation, scale }
    }

    /// Move by `t`, at unit scale. `t`: an *offset* per axis.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `t` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub const fn from_translation(t: Vec2) -> Self {
        Self::new(t, 1.0)
    }

    /// Scale by `s` about the origin; see [`Self::anchored_at`] for a pivot. `s`: *positive*.
    ///
    /// # Panics
    ///
    /// Panics unless `s` is [positive](crate::widget::domain::is_positive).
    #[track_caller]
    pub const fn from_scale(s: f32) -> Self {
        Self::new(Vec2::ZERO, s)
    }

    /// The offset added after scaling.
    pub const fn translation(self) -> Vec2 {
        self.translation
    }

    /// The uniform scale factor, positive and finite.
    pub const fn scale(self) -> f32 {
        self.scale
    }

    /// Re-anchor `self` so its scale pivots about `origin` instead of (0, 0):
    ///
    /// ```text
    /// p ↦ (p - origin) * scale + origin + translation
    ///   = p * scale + (origin * (1 - scale) + translation)
    /// ```
    ///
    /// The cascade and encoder apply a node's `Panel::transform` this way: `layout_rect.min` is in
    /// absolute parent-frame coords, so a raw `self` would scale the node's own origin and drift
    /// at non-1.0 scale. Builds `from_parts`, as the cascade's per-node path.
    pub const fn anchored_at(self, origin: Vec2) -> Self {
        Self::from_parts(
            Vec2::new(
                origin.x * (1.0 - self.scale) + self.translation.x,
                origin.y * (1.0 - self.scale) + self.translation.y,
            ),
            self.scale,
        )
    }

    /// Apply `self` after `other`: `result(p) == self.apply_point(other.apply_point(p))`. Descend
    /// the tree with `parent_cumulative.compose(child_local)`; release builds pay only the
    /// arithmetic (see `from_parts`).
    pub const fn compose(self, other: Self) -> Self {
        Self::from_parts(
            Vec2::new(
                other.translation.x * self.scale + self.translation.x,
                other.translation.y * self.scale + self.translation.y,
            ),
            self.scale * other.scale,
        )
    }

    /// Map a point through this transform, saturated as the transform is, so two far points differ by
    /// a number. For a direction or offset, which
    /// translation does not apply to, use [`Self::apply_vector`].
    pub const fn apply_point(self, p: Vec2) -> Vec2 {
        saturated(Vec2::new(
            p.x * self.scale + self.translation.x,
            p.y * self.scale + self.translation.y,
        ))
    }

    /// Undo this transform for a point: the `q` that [`Self::apply_point`] maps to `p`.
    pub const fn inverse_point(self, p: Vec2) -> Vec2 {
        Vec2::new(
            (p.x - self.translation.x) / self.scale,
            (p.y - self.translation.y) / self.scale,
        )
    }

    /// Map a direction or offset through this transform: scaled, not translated.
    pub const fn apply_vector(self, v: Vec2) -> Vec2 {
        Vec2::new(v.x * self.scale, v.y * self.scale)
    }

    /// Undo this transform for a direction or offset (no translation): the `w` that
    /// [`Self::apply_vector`] maps to `v`.
    pub const fn inverse_vector(self, v: Vec2) -> Vec2 {
        Vec2::new(v.x / self.scale, v.y / self.scale)
    }

    /// [`Self::apply_point`] for a whole rect: origin and extent.
    pub const fn apply_rect(self, r: Rect) -> Rect {
        Rect {
            min: self.apply_point(r.min),
            size: Size::new(r.size.w * self.scale, r.size.h * self.scale),
        }
    }

    /// Feed what the pixels under it follow from: its translation under visual canonicalization, its
    /// scale exactly, as it multiplies distances. Callers feed nothing for the identity.
    #[inline]
    pub(crate) fn hash_paint<H: hash::Hasher>(self, h: &mut H) {
        self.translation().hash_visual(h);
        self.scale().hash_eq(h);
    }

    /// [`Self::hash_paint`] on its own, what a direct shape's paint row folds in.
    #[inline]
    pub(crate) fn paint_hash(self) -> ContentHash {
        let mut h = Hasher::new();
        self.hash_paint(&mut h);
        ContentHash::finish(&h)
    }
}

/// The same map between coordinates `factor` times as large, as from logical to physical px:
/// `result(p · factor) == transform.apply_point(p) · factor`. `factor`: *positive*.
pub const fn in_units_of(transform: TranslateScale, factor: f32) -> TranslateScale {
    debug_assert!(domain::is_positive(factor), "{}", domain::POSITIVE_RULE);
    TranslateScale::from_parts(
        Vec2::new(
            transform.translation.x * factor,
            transform.translation.y * factor,
        ),
        transform.scale,
    )
}

/// `v` within the finite `f32`s; a NaN stays one.
const fn saturated(v: Vec2) -> Vec2 {
    Vec2::new(
        v.x.clamp(-f32::MAX, f32::MAX),
        v.y.clamp(-f32::MAX, f32::MAX),
    )
}

impl Default for TranslateScale {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests;
