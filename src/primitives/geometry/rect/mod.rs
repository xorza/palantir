//! The logical-pixel rectangle every pass works in, plus the NaN-safe fold that derives one from points.

pub(crate) mod aabb;

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::math::domain::{self, vec2};
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::float_hash::canon_bits;
use crate::primitives::math::libm_ext::Libm;
use crate::primitives::math::nan::{self, NanCheck};
use crate::primitives::math::num::F32Px;
use core::f32::consts::FRAC_1_SQRT_2;
use glam::Vec2;
use std::hash;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
/// An axis-aligned rectangle in logical pixels, stored as origin + extent.
///
/// Half-open on both axes: [`Self::contains`] accepts the min edge and rejects the max, so adjacent
/// rects tile without double-hitting. `Hash` agrees with `==`, signed zeros aside.
#[must_use]
pub struct Rect {
    /// Top-left corner.
    pub min: Vec2,
    /// Extent from [`Self::min`].
    pub size: Size,
}

impl hash::Hash for Rect {
    #[inline]
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        self.hash_eq(state);
    }
}

/// Origin then extent, each packed by its own impl, so a rect and its `(Vec2, Size)` pair hash the same bytes.
impl FloatHash for Rect {
    #[inline]
    fn hash_eq<H: hash::Hasher>(&self, state: &mut H) {
        self.min.hash_eq(state);
        self.size.hash_eq(state);
    }

    #[inline]
    fn hash_visual<H: hash::Hasher>(&self, state: &mut H) {
        self.min.hash_visual(state);
        self.size.hash_visual(state);
    }
}

impl Rect {
    /// Panics unless every component is an [offset](crate::widget::domain::is_offset) (finite). A
    /// negative size is not refused: a shape reads it as none.
    #[inline]
    #[track_caller]
    pub(crate) const fn validate(self) {
        vec2::offset(self.min);
        domain::offset(self.size.w);
        domain::offset(self.size.h);
    }

    /// Origin at `(0, 0)` with zero extent.
    pub const ZERO: Self = Self {
        min: Vec2::ZERO,
        size: Size::ZERO,
    };

    /// The poisoned rect an [`Aabb`](aabb::Aabb) folds to after a NaN; [`Self::is_paint_empty`]
    /// reports it invisible.
    pub(crate) const NAN: Self = Self {
        min: Vec2::NAN,
        size: Size::new(f32::NAN, f32::NAN),
    };

    /// A rect from its top-left corner and extent.
    #[inline]
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            min: Vec2::new(x, y),
            size: Size::new(w, h),
        }
    }

    /// A rect from two corners. Total: a `max` below `min` on an axis gives a negative extent
    /// there, which paints nothing, and a NaN corner is carried into the size.
    #[inline]
    pub const fn from_min_max(min: Vec2, max: Vec2) -> Self {
        Self {
            min,
            size: Size::new(max.x - min.x, max.y - min.y),
        }
    }

    /// The rect of `size` about `center`, half of it to each side: the box a circle or an arc of
    /// radius `r` runs in is `Size::from(2.0 * r)` about its center.
    #[inline]
    pub const fn from_center_size(center: Vec2, size: Size) -> Self {
        Self {
            min: Vec2::new(center.x - size.w * 0.5, center.y - size.h * 0.5),
            size,
        }
    }

    /// The four canonical lanes [`FloatHash::hash_visual`] writes, for callers that hash them in
    /// one POD write.
    #[inline]
    pub(crate) const fn canon_lanes(self) -> [u32; 4] {
        [
            canon_bits(self.min.x),
            canon_bits(self.min.y),
            canon_bits(self.size.w),
            canon_bits(self.size.h),
        ]
    }

    /// Bottom-right corner, exclusive.
    #[inline]
    pub const fn max(self) -> Vec2 {
        Vec2::new(self.min.x + self.size.w, self.min.y + self.size.h)
    }
    /// Midpoint of the rect.
    #[inline]
    pub const fn center(self) -> Vec2 {
        Vec2::new(
            self.min.x + self.size.w * 0.5,
            self.min.y + self.size.h * 0.5,
        )
    }
    /// `width * height`.
    #[inline]
    pub const fn area(self) -> f32 {
        self.size.w * self.size.h
    }

    /// True when this rect paints no pixels: an axis is `<= EPS`, NaN or negative.
    #[inline]
    pub const fn is_paint_empty(self) -> bool {
        self.size.is_paint_empty() || nan::vec2_has_nan(self.min)
    }

    /// True if any of the four lanes is NaN. `const`; the [`NanCheck`] impl delegates here.
    ///
    /// [`NanCheck`]: crate::primitives::math::nan::NanCheck
    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        nan::vec2_has_nan(self.min) || self.size.has_nan()
    }

    /// Half-open containment: min edges inside, max edges outside.
    #[inline]
    pub const fn contains(self, p: Vec2) -> bool {
        let max = self.max();
        p.x >= self.min.x && p.y >= self.min.y && p.x < max.x && p.y < max.y
    }

    /// True when `self` fully encloses `other`; equal right edges count.
    #[inline]
    pub const fn contains_rect(self, other: Self) -> bool {
        let self_max = self.max();
        let other_max = other.max();
        other.min.x >= self.min.x
            && other.min.y >= self.min.y
            && other_max.x <= self_max.x
            && other_max.y <= self_max.y
    }

    /// Outset by `amount` on each side; unlike [`Self::deflated`], does not clamp.
    #[inline]
    pub const fn inflated(self, amount: f32) -> Self {
        Self {
            min: Vec2::new(self.min.x - amount, self.min.y - amount),
            size: Size::new(self.size.w + 2.0 * amount, self.size.h + 2.0 * amount),
        }
    }

    /// An owner-relative `local` rect placed on this owner rect: the owner itself for `None`,
    /// else `local` moved by the owner's origin.
    #[inline]
    pub(crate) fn resolve_local(self, local: Option<Self>) -> Self {
        match local {
            None => self,
            Some(local) => Self {
                min: self.min + local.min,
                size: local.size,
            },
        }
    }

    /// Inset by `amount` on each side, clamping the size at zero; the uniform case of
    /// [`Self::deflated_by`].
    #[inline]
    pub const fn deflated(self, amount: f32) -> Self {
        Self {
            min: Vec2::new(self.min.x + amount, self.min.y + amount),
            size: Size::new(
                (self.size.w - 2.0 * amount).max(0.0),
                (self.size.h - 2.0 * amount).max(0.0),
            ),
        }
    }

    /// Owner-local point a shape inside this rect spins about: its center, with `min` no part of it.
    #[inline]
    pub(crate) const fn spin_pivot(self) -> Vec2 {
        Vec2::new(self.size.w * 0.5, self.size.h * 0.5)
    }

    /// Distance from `pivot` to this rect's farthest corner: the radius of the disc it sweeps.
    #[inline]
    fn spun_radius(self, pivot: Vec2) -> f32 {
        (self.min - pivot)
            .abs()
            .max((self.max() - pivot).abs())
            .length()
    }

    /// The axis-aligned bound of this rect turned `angle` radians about `pivot`.
    #[inline]
    pub(crate) fn turned_cover(self, pivot: Vec2, angle: f32) -> Self {
        let (sin, cos) = angle.libm_sin_cos();
        let half = Vec2::new(self.size.w * 0.5, self.size.h * 0.5);
        let reach = Vec2::new(
            cos.abs() * half.x + sin.abs() * half.y,
            sin.abs() * half.x + cos.abs() * half.y,
        );
        let v = self.center() - pivot;
        let center = pivot + Vec2::new(cos * v.x - sin * v.y, sin * v.x + cos * v.y);
        Self::from_min_max(center - reach, center + reach)
    }

    /// The square this rect covers at every rotation about `pivot`; angle-free, so a cascade
    /// bound holds over every frame of a turning paint animation.
    #[inline]
    pub(crate) fn spun_cover(self, pivot: Vec2) -> Self {
        Self::from_center_size(pivot, Size::from(2.0 * self.spun_radius(pivot)))
    }

    /// Largest axis-aligned rect inside `self` when it bounds a rounded-rect paint with the given
    /// radii, fitted to `self` ([`Corners::fit_to`]); each side is inset by
    /// `max(adjacent_radii) * (1 - 1/√2)`. Refused: a fit in here, a second one for each rounded
    /// shape and clip of a frame.
    #[inline]
    pub(crate) fn inscribed_for_corners(self, corners: Corners) -> Self {
        // `1 - 1/√2 ≈ 0.2929`: inward offset to a quarter arc's 45° point per unit radius.
        const KAPPA: f32 = 1.0 - FRAC_1_SQRT_2;

        if corners.is_approx_zero() {
            return self;
        }
        let [tl, tr, br, bl] = corners.to_array();
        // Each radius rounds to f16, by at most one part in 2048.
        let fitted = |a: f32, b: f32, side: f32| a + b <= side * (1.0 + 1.0 / 2048.0) + domain::EPS;
        debug_assert!(fitted(tl, tr, self.size.w), "{corners:?} on {self:?}");
        debug_assert!(fitted(bl, br, self.size.w), "{corners:?} on {self:?}");
        debug_assert!(fitted(tl, bl, self.size.h), "{corners:?} on {self:?}");
        debug_assert!(fitted(tr, br, self.size.h), "{corners:?} on {self:?}");
        let top = tl.max(tr) * KAPPA;
        let bottom = bl.max(br) * KAPPA;
        let left = tl.max(bl) * KAPPA;
        let right = tr.max(br) * KAPPA;
        Self {
            min: Vec2::new(self.min.x + left, self.min.y + top),
            size: Size::new(self.size.w - left - right, self.size.h - top - bottom),
        }
    }

    /// Outset by `s` on each side; undoes a non-clamped [`Self::deflated_by`].
    #[inline]
    pub fn inflated_by(self, s: Spacing) -> Self {
        let [l, t, r, b] = s.to_array();
        Self {
            min: Vec2::new(self.min.x - l, self.min.y - t),
            size: Size::new(self.size.w + (l + r), self.size.h + (t + b)),
        }
    }

    /// Inset by `s` on each side, clamping the size at zero.
    #[inline]
    pub fn deflated_by(self, s: Spacing) -> Self {
        let [l, t, r, b] = s.to_array();
        Self {
            min: Vec2::new(self.min.x + l, self.min.y + t),
            size: Size::new(
                (self.size.w - (l + r)).max(0.0),
                (self.size.h - (t + b)).max(0.0),
            ),
        }
    }

    /// True if `self` and `other` share an area, as Skia's `SkRect::Intersects` reads it: the
    /// larger min is below the smaller max on both axes. Touching edges, an empty operand and a
    /// NaN don't count.
    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        const fn overlaps(a_min: f32, a_max: f32, b_min: f32, b_max: f32) -> bool {
            a_min < a_max && b_min < b_max && a_min < b_max && b_min < a_max
        }
        let (a, b) = (self.max(), other.max());
        overlaps(self.min.x, a.x, other.min.x, b.x) && overlaps(self.min.y, a.y, other.min.y, b.y)
    }

    /// Strict intersection: `Some` exactly where [`Self::intersects`] is true, in every build.
    /// [`Self::clamp_to`] is the saturating one.
    #[inline]
    pub const fn intersect(self, other: Self) -> Option<Self> {
        // Asked first, by comparisons a NaN fails: `clamp_to`'s `f32::max` and `min` drop a NaN
        // operand, which would answer with the other rect whole.
        if self.intersects(other) {
            Some(self.clamp_to(other))
        } else {
            None
        }
    }

    /// Saturating intersection: clamps `self` into `bounds`, possibly to zero size.
    ///
    /// # Panics
    ///
    /// When either rect holds a NaN, which the clamp would drop and so not clip.
    #[inline]
    #[track_caller]
    pub const fn clamp_to(self, bounds: Self) -> Self {
        assert!(!self.has_nan(), "Rect::clamp_to of a rect with a NaN");
        assert!(!bounds.has_nan(), "Rect::clamp_to into bounds with a NaN");
        let (a, b) = (self.max(), bounds.max());
        let min = Vec2::new(self.min.x.max(bounds.min.x), self.min.y.max(bounds.min.y));
        let max = Vec2::new(a.x.min(b.x), a.y.min(b.y));
        Self {
            min,
            size: Size::new((max.x - min.x).max(0.0), (max.y - min.y).max(0.0)),
        }
    }

    /// Smallest rect enclosing both. A paint-empty operand (NaN included) is the identity, so a
    /// `Rect::ZERO`-seeded fold needs no first-node branch.
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        if self.is_paint_empty() {
            return other;
        }
        if other.is_paint_empty() {
            return self;
        }
        let (a, b) = (self.max(), other.max());
        let min = Vec2::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y));
        let max = Vec2::new(a.x.max(b.x), a.y.max(b.y));
        Self {
            min,
            size: Size::new(max.x - min.x, max.y - min.y),
        }
    }

    /// Scale by `scale` and land the edges per `edges`; a rounded size is derived from the rounded
    /// edges to avoid width drift.
    #[inline]
    pub(crate) fn scaled_by(self, scale: f32, edges: EdgeRounding) -> Self {
        let m = self.max();
        let mut min = Vec2::new(self.min.x * scale, self.min.y * scale);
        let mut max = Vec2::new(m.x * scale, m.y * scale);
        if edges == EdgeRounding::WholePixels {
            min = Vec2::new(min.x.fast_round(), min.y.fast_round());
            max = Vec2::new(max.x.fast_round(), max.y.fast_round());
        }
        Self {
            min,
            size: Size::new((max.x - min.x).max(0.0), (max.y - min.y).max(0.0)),
        }
    }
}

/// Where [`Rect::scaled_by`] lands a scaled rect's edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeRounding {
    Exact,
    WholePixels,
}

impl NanCheck for Rect {
    #[inline]
    fn has_nan(&self) -> bool {
        Self::has_nan(*self)
    }
}

/// The area `rects` cover together, each pixel once: their sum when no two overlap, as most
/// frames' damage has, else strips between their sorted x edges, each the merged y spans of the
/// rects across it, summed in `f64`. `edges` holds two per rect and `spans` one, scratch the
/// caller sizes, so a bounded caller keeps both on its stack.
pub(crate) fn union_area(rects: &[Rect], edges: &mut [f32], spans: &mut [(f32, f32)]) -> f32 {
    debug_assert_eq!(edges.len(), 2 * rects.len(), "two edges per rect");
    debug_assert_eq!(spans.len(), rects.len(), "one span per rect");
    let overlapped = rects
        .iter()
        .enumerate()
        .any(|(i, a)| rects[i + 1..].iter().any(|b| a.intersects(*b)));
    if !overlapped {
        return rects.iter().map(|r| f64::from(r.area())).sum::<f64>() as f32;
    }
    for (pair, r) in edges.as_chunks_mut::<2>().0.iter_mut().zip(rects) {
        *pair = [r.min.x, r.max().x];
    }
    edges.sort_unstable_by(f32::total_cmp);
    let mut area = 0.0f64;
    for strip in edges.windows(2) {
        if strip[1] <= strip[0] {
            continue;
        }
        let mut across = 0;
        for r in rects
            .iter()
            .filter(|r| r.min.x <= strip[0] && r.max().x >= strip[1])
        {
            spans[across] = (r.min.y, r.max().y);
            across += 1;
        }
        let spans = &mut spans[..across];
        spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut covered = 0.0f64;
        let mut end = f32::NEG_INFINITY;
        for &(from, to) in spans.iter() {
            let from = from.max(end);
            if to > from {
                covered += f64::from(to - from);
                end = to;
            }
        }
        area += covered * f64::from(strip[1] - strip[0]);
    }
    area as f32
}

#[cfg(test)]
mod tests;
