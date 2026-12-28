//! A 2D extent in logical pixels: a magnitude, not a position.

use crate::common::hash::word::Word;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::math::animatable::{Animatable, PX_SETTLE_EPS};
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::{self, FloatHash};
use crate::primitives::math::lerp::Lerp;
use crate::primitives::math::num::Number;
use glam::{BVec2, Vec2};
use serde::de;
use std::hash;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
/// A 2D extent in logical pixels. Negative components are meaningless, and [`Self::INF`] is the
/// "no upper bound" sentinel measure passes down.
#[must_use]
pub struct Size {
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl hash::Hash for Size {
    #[inline]
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        self.hash_eq(state);
    }
}

impl FloatHash for Size {
    #[inline]
    fn hash_eq<H: hash::Hasher>(&self, state: &mut H) {
        state.write_u64(
            Word::new()
                .u32(float_hash::eq_bits(self.w))
                .u32(float_hash::eq_bits(self.h))
                .get(),
        );
    }

    #[inline]
    fn hash_visual<H: hash::Hasher>(&self, state: &mut H) {
        state.write_u64(
            Word::new()
                .u32(float_hash::canon_bits(self.w))
                .u32(float_hash::canon_bits(self.h))
                .get(),
        );
    }
}

impl Size {
    /// Zero on both axes.
    pub const ZERO: Self = Self { w: 0.0, h: 0.0 };
    /// Infinity on both axes: the size an unbounded parent hands a child.
    pub const INF: Self = Self {
        w: f32::INFINITY,
        h: f32::INFINITY,
    };

    /// A size from width and height, in logical pixels.
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }

    /// True if both axes are within `EPS` of zero; see [`Self::is_paint_empty`] for the looser predicate.
    pub const fn is_approx_zero(self) -> bool {
        domain::is_approx_zero(self.w) && domain::is_approx_zero(self.h)
    }

    /// True when either axis is at or below `EPS`, NaN included: the "paints no pixels" predicate.
    #[inline]
    pub const fn is_paint_empty(self) -> bool {
        domain::is_invisible(self.w) || domain::is_invisible(self.h)
    }

    /// True if either axis is NaN.
    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        self.w.is_nan() || self.h.is_nan()
    }

    /// Per-axis minimum.
    pub const fn min(self, other: Self) -> Self {
        Self {
            w: self.w.min(other.w),
            h: self.h.min(other.h),
        }
    }
    /// Per-axis maximum.
    pub const fn max(self, other: Self) -> Self {
        Self {
            w: self.w.max(other.w),
            h: self.h.max(other.h),
        }
    }

    /// Less `s` on each side, clamped at zero.
    #[doc(hidden)]
    #[inline]
    pub fn deflated_by(self, s: Spacing) -> Self {
        let [l, t, r, b] = s.to_array();
        Self {
            w: (self.w - (l + r)).max(0.0),
            h: (self.h - (t + b)).max(0.0),
        }
    }

    /// What is left of this extent past `offset`, floored at zero per axis.
    #[inline]
    pub(crate) const fn room_past(self, offset: Vec2) -> Self {
        Self {
            w: (self.w - offset.x).max(0.0),
            h: (self.h - offset.y).max(0.0),
        }
    }

    /// Per-lane select: this size's lane where `mask` is set, else `other`'s.
    #[inline]
    pub(crate) const fn select(self, mask: BVec2, other: Self) -> Self {
        Self {
            w: if mask.x { self.w } else { other.w },
            h: if mask.y { self.h } else { other.h },
        }
    }

    /// Both axes by one factor.
    #[inline]
    pub const fn scaled_by(self, factor: f32) -> Self {
        Self {
            w: self.w * factor,
            h: self.h * factor,
        }
    }
}

impl<T: Number> From<T> for Size {
    fn from(v: T) -> Self {
        let v = v.to_f32();
        Self { w: v, h: v }
    }
}

impl<W: Number, H: Number> From<(W, H)> for Size {
    fn from((w, h): (W, H)) -> Self {
        Self {
            w: w.to_f32(),
            h: h.to_f32(),
        }
    }
}

impl From<Size> for Vec2 {
    #[inline]
    fn from(size: Size) -> Self {
        Self::new(size.w, size.h)
    }
}

/// Wire format: a `{w, h}` table with optional fields; a non-finite axis serializes as absent.
impl ::serde::Serialize for Size {
    fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use ::serde::ser::SerializeStruct;
        let finite = |value: f32| value.is_finite().then_some(value);
        let mut state = serializer.serialize_struct("Size", 2)?;
        state.serialize_field("w", &finite(self.w))?;
        state.serialize_field("h", &finite(self.h))?;
        state.end()
    }
}

/// An omitted axis reads as unbounded, not zero; the shared four-lane codec takes the opposite neutral.
impl<'de> ::serde::Deserialize<'de> for Size {
    fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Debug, ::serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSize {
            w: Option<f32>,
            h: Option<f32>,
        }

        let raw = RawSize::deserialize(deserializer)?;
        let size = Self::new(
            raw.w.unwrap_or(f32::INFINITY),
            raw.h.unwrap_or(f32::INFINITY),
        );
        // A file is untrusted: NaN or a negative axis would reach a bound assert.
        if size.w >= 0.0 && size.h >= 0.0 {
            Ok(size)
        } else {
            Err(de::Error::custom(format_args!(
                "a size axis must not be negative or NaN, got {size:?}"
            )))
        }
    }
}

/// Per axis, as `f32` blends, an overshoot below zero held at zero. An infinite axis, the "no
/// bound" of [`Size::INF`], has no blend, so a lerp against one switches at `t = 0.5` and motion
/// takes the target at once, its offset zero.
impl Lerp for Size {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let axis = |a: f32, b: f32| {
            if a.is_finite() && b.is_finite() {
                domain::raised_to(f32::lerp(&a, &b, t), 0.0)
            } else if t < 0.5 {
                a
            } else {
                b
            }
        };
        Self::new(axis(a.w, b.w), axis(a.h, b.h))
    }
}

impl Animatable for Size {
    #[inline]
    fn sub(&self, other: &Self) -> Self {
        let axis = |a: f32, b: f32| {
            // A NaN goes through, so a target that holds one is refused.
            if a.is_infinite() || b.is_infinite() {
                0.0
            } else {
                a - b
            }
        };
        Self::new(axis(self.w, other.w), axis(self.h, other.h))
    }
    #[inline]
    fn add(&self, other: &Self) -> Self {
        Self::new(self.w + other.w, self.h + other.h)
    }
    #[inline]
    fn scale(&self, k: f32) -> Self {
        Self::new(self.w * k, self.h * k)
    }
    #[inline]
    fn magnitude_squared(&self) -> f32 {
        self.w * self.w + self.h * self.h
    }
    /// Both axes lengths in logical pixels.
    #[inline]
    fn settle_distance_squared(&self) -> f32 {
        let eps = PX_SETTLE_EPS;
        self.magnitude_squared() / (eps * eps)
    }
    #[inline]
    fn zero() -> Self {
        Self::ZERO
    }
    #[inline]
    fn from_motion(motion: Self) -> Self {
        Self::new(
            domain::raised_to(motion.w, 0.0),
            domain::raised_to(motion.h, 0.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::size::Size;
    use crate::primitives::math::lerp::Lerp;
    use glam::Vec2;

    #[test]
    fn min_and_max_are_per_axis() {
        let a = Size::new(1.0, 8.0);
        let b = Size::new(4.0, 2.0);
        assert_eq!(a.min(b), Size::new(1.0, 2.0));
        assert_eq!(a.max(b), Size::new(4.0, 8.0));
        assert_eq!(Vec2::from(a), Vec2::new(1.0, 8.0));
    }

    #[test]
    fn min_and_max_ignore_nan_operand() {
        let nan = Size::new(f32::NAN, f32::NAN);
        let real = Size::new(3.0, 5.0);
        assert_eq!(real.min(nan), real);
        assert_eq!(real.max(nan), real);
    }
    /// A finite axis blends; an infinite one switches at `t = 0.5`, and its offset is zero, so
    /// motion lands on the target's infinity rather than a NaN.
    #[test]
    fn a_finite_axis_blends_and_an_unbounded_one_switches() {
        use crate::primitives::math::animatable::Animatable;

        let a = Size::new(200.0, f32::INFINITY);
        let b = Size::new(280.0, 120.0);
        // 200 + 80·¼ = 220.
        assert_eq!(Size::lerp(&a, &b, 0.25), Size::new(220.0, f32::INFINITY));
        assert_eq!(Size::lerp(&a, &b, 0.5), Size::new(240.0, 120.0));
        assert_eq!(
            Size::lerp(&a, &Size::INF, 0.25),
            Size::new(200.0, f32::INFINITY)
        );
        assert_eq!(a.sub(&b), Size::new(-80.0, 0.0));
        assert_eq!(b.add(&a.sub(&b)), Size::new(200.0, 120.0));
        assert_eq!(Size::INF.add(&Size::INF.sub(&Size::INF)), Size::INF);
    }

    /// An overshoot stops at zero, in a blend and out of motion space: `100 − 100 · 1.5 = −50`
    /// reads 0 and `50 + 50 · 1.5 = 125` stays. An unbounded axis stays unbounded, and a spring's
    /// offset keeps its sign.
    #[test]
    fn an_overshoot_stops_at_zero() {
        use crate::primitives::math::animatable::Animatable;

        let (a, b) = (Size::new(100.0, 50.0), Size::new(0.0, 100.0));
        assert_eq!(Size::lerp(&a, &b, 1.5), Size::new(0.0, 125.0));
        assert_eq!(b.sub(&a), Size::new(-100.0, 50.0));
        assert_eq!(
            Size::from_motion(Size::new(-10.0, 5.0)),
            Size::new(0.0, 5.0)
        );
        assert_eq!(Size::from_motion(Size::INF), Size::INF);
    }
}
