//! Per-corner radii, four f16 lanes in eight bytes like `Spacing` and `RgbaF16`.

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::math::animatable::{Animatable, PX_SETTLE_EPS};
use crate::primitives::math::domain;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::math::num::Number;
use crate::primitives::packed::half_simd::F16x4;
use crate::primitives::packed::serde::{LaneFormat, TwoNode};
use ::serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Per-corner radii, packed as four f16 lanes in a `u64`.
///
/// Lane layout (LE): `tl | tr | br | bl`. On the GPU it is a `vec2<u32>`:
/// `tl,tr` then `br,bl`.
///
/// Precision: lossless for integer radii up to 2048; an f16 step is 2 px
/// below 4096 and 4 px below 8192; a radius past the lane's range is refused, a derived one
/// saturates at 65504.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[must_use]
pub struct Corners(F16x4);

impl Corners {
    /// Two values mean diagonals in CSS and opposite sides in `Spacing`: a file writes one or four,
    /// like WPF `CornerRadius`, or names the corners in a table.
    pub(crate) const LANES: LaneFormat = LaneFormat {
        fields: &["tl", "tr", "br", "bl"],
        two_node: TwoNode::Refused,
        rule: "a corner radius must be finite, not negative, and round to at most 65504 in f16",
        is_valid: domain::is_length_lane,
    };

    /// All lanes zero.
    pub const ZERO: Self = Self(F16x4::ZERO);

    /// Four lanes in lane order.
    ///
    /// # Panics
    ///
    /// Panics on a lane a radius cannot hold, at the caller's site.
    #[inline]
    #[track_caller]
    fn checked(lanes: [f32; 4]) -> Self {
        assert!(
            lanes.into_iter().all(domain::is_length_lane),
            "{}",
            Self::LANES.rule
        );
        Self(F16x4::from_lanes(lanes))
    }

    /// All four lanes unpacked at once (a single `vcvtph2ps` on x86-f16c), for hot sites
    /// reading 3+ lanes.
    #[inline]
    pub fn to_array(self) -> [f32; 4] {
        self.0.lanes()
    }

    /// True if any lane is NaN.
    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        self.0.has_nan()
    }

    /// Each lane raised to zero, where a curve that overshoots left it under, as CSS clamps an
    /// interpolated value into its property's range (CSS Values 4, "Range Checking").
    #[inline]
    fn coerced(self) -> Self {
        Self(self.0.map(|radius| domain::raised_to(radius, 0.0)))
    }

    /// The top-left radius.
    pub fn top_left(self) -> f32 {
        self.to_array()[0]
    }

    /// The top-right radius.
    pub fn top_right(self) -> f32 {
        self.to_array()[1]
    }

    /// The bottom-right radius.
    pub fn bottom_right(self) -> f32 {
        self.to_array()[2]
    }

    /// The bottom-left radius.
    pub fn bottom_left(self) -> f32 {
        self.to_array()[3]
    }

    /// Panics unless every radius is a [length](crate::widget::domain::is_length) and a
    /// [lane](crate::widget::domain::is_lane), checked on the packed lanes where a radius that is
    /// no lane is infinite.
    #[inline]
    #[track_caller]
    pub(crate) const fn assert_valid(self) {
        assert!(self.is_valid(), "{}", Self::LANES.rule);
    }

    #[inline]
    pub(crate) const fn is_valid(self) -> bool {
        !self.0.any_lane_non_finite() & !self.0.any_lane_negative()
    }

    /// One radius on all four corners.
    ///
    /// # Panics
    ///
    /// As [`Self::new`].
    #[inline]
    #[track_caller]
    pub fn all(r: f32) -> Self {
        Self::checked([r, r, r, r])
    }

    /// Four radii, clockwise from the top left.
    ///
    /// # Panics
    ///
    /// Panics unless every radius is a [length](crate::widget::domain::is_length), finite and not
    /// negative, and a [lane](crate::widget::domain::is_lane), below 65520, which rounds to 65504. A
    /// larger radius would pack to infinity.
    #[inline]
    #[track_caller]
    pub fn new(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> Self {
        Self::checked([top_left, top_right, bottom_right, bottom_left])
    }

    /// These radii with both top corners set to `radius`.
    ///
    /// # Panics
    ///
    /// Panics on a radius [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_top(self, radius: f32) -> Self {
        let [_, _, bottom_right, bottom_left] = self.to_array();
        Self::checked([radius, radius, bottom_right, bottom_left])
    }

    /// These radii with both bottom corners set to `radius`.
    ///
    /// # Panics
    ///
    /// Panics on a radius [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_bottom(self, radius: f32) -> Self {
        let [top_left, top_right, _, _] = self.to_array();
        Self::checked([top_left, top_right, radius, radius])
    }

    /// These radii with both left corners set to `radius`.
    ///
    /// # Panics
    ///
    /// Panics on a radius [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_left(self, radius: f32) -> Self {
        let [_, top_right, bottom_right, _] = self.to_array();
        Self::checked([radius, top_right, bottom_right, radius])
    }

    /// These radii with both right corners set to `radius`.
    ///
    /// # Panics
    ///
    /// Panics on a radius [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_right(self, radius: f32) -> Self {
        let [top_left, _, _, bottom_left] = self.to_array();
        Self::checked([top_left, radius, radius, bottom_left])
    }

    /// Every radius multiplied by `factor`, each product saturating at 65504 rather than packing to
    /// infinity.
    ///
    /// # Panics
    ///
    /// Panics unless `factor` is a [factor](crate::widget::domain::is_factor): a negative or NaN
    /// factor makes no radius, and an infinite one makes NaN of a zero radius.
    #[inline]
    #[track_caller]
    pub fn scaled_by(self, factor: f32) -> Self {
        Self(self.0.scaled_saturating(domain::factor(factor)))
    }

    /// The radii of the box inset from one of `size` by `padding` (CSS Backgrounds 3 §5.2): fitted
    /// to the outer box first (§5.5), then each loses the larger of its two adjacent insets,
    /// floored at zero.
    #[inline]
    pub fn deflated_by(self, size: Size, padding: Spacing) -> Self {
        let [tl, tr, br, bl] = self.fitted_radii(size, 1.0);
        let [left, top, right, bottom] = padding.to_array();
        Self(F16x4::from_lanes([
            (tl - top.max(left)).max(0.0),
            (tr - top.max(right)).max(0.0),
            (br - bottom.max(right)).max(0.0),
            (bl - bottom.max(left)).max(0.0),
        ]))
    }

    fn fitted_radii(self, size: Size, scale: f32) -> [f32; 4] {
        fit(self.to_array().map(|r| r * scale), size)
    }

    /// True when every corner is within UI epsilon of zero.
    #[inline]
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's `skip_serializing_if` passes the field by reference"
    )]
    pub const fn is_approx_zero(&self) -> bool {
        self.0.all_lanes_noop()
    }

    #[inline]
    pub(crate) const fn as_u64(self) -> u64 {
        self.0.as_u64()
    }
}

/// The radii a box of `size` physical px is drawn with: scaled, reduced so adjacent corners
/// don't overlap (CSS Backgrounds 3 §5.5), and [saturated](F16x4::from_lanes_saturating) where
/// a box past 131008 px leaves one past the lanes. `fit_radii` in `quad_pipeline/shadow.wgsl`
/// is the shader's copy.
pub fn fit_to(corners: Corners, size: Size, scale: f32) -> Corners {
    Corners(F16x4::from_lanes_saturating(
        corners.fitted_radii(size, scale),
    ))
}

/// Radii the crate derives from valid lengths (half a stroke's width), whose lanes saturate at
/// 65504 rather than pack to infinity. A radius that large rounds past every box a texture can
/// fill, so the clamp changes nothing drawn.
///
/// # Panics
///
/// Panics on a lane that is no length, as NaN or a negative radius.
#[inline]
#[track_caller]
pub fn saturating(lanes: [f32; 4]) -> Corners {
    Corners::checked(lanes.map(F16x4::saturate_lane))
}

impl fmt::Debug for Corners {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [tl, tr, br, bl] = self.to_array();
        f.debug_struct("Corners")
            .field("tl", &tl)
            .field("tr", &tr)
            .field("br", &br)
            .field("bl", &bl)
            .finish()
    }
}

/// Per corner, coerced to zero, which a curve that overshoots can leave a blend under.
impl Lerp for Corners {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        Self(a.0.blend(b.0, t)).coerced()
    }
}

/// Per lane, packed back saturating as its [`Lerp`] is.
impl Animatable for Corners {
    #[inline]
    fn sub(&self, other: &Self) -> Self {
        Self(self.0.zip(other.0, |a, b| a - b))
    }
    #[inline]
    fn add(&self, other: &Self) -> Self {
        Self(self.0.zip(other.0, |a, b| a + b))
    }
    #[inline]
    fn scale(&self, k: f32) -> Self {
        Self(self.0.map(|lane| lane * k))
    }
    #[inline]
    fn magnitude_squared(&self) -> f32 {
        self.0.magnitude_squared()
    }
    #[inline]
    fn settle_distance_squared(&self) -> f32 {
        self.magnitude_squared() / (PX_SETTLE_EPS * PX_SETTLE_EPS)
    }
    #[inline]
    fn zero() -> Self {
        Self::ZERO
    }
    #[inline]
    fn from_motion(motion: Self) -> Self {
        motion.coerced()
    }
}

/// One value on all four corners.
impl<T: Number> From<T> for Corners {
    #[track_caller]
    fn from(v: T) -> Self {
        Self::all(v.to_f32())
    }
}

impl Serialize for Corners {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::LANES.serialize(self.to_array(), serializer)
    }
}

impl<'de> Deserialize<'de> for Corners {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::LANES
            .deserialize(deserializer)
            .map(|lanes| Self(F16x4::from_lanes(lanes)))
    }
}

/// `(tl, tr, br, bl)`, in lane order, as [`Corners::new`] and CSS `border-radius` take them.
impl<TL: Number, TR: Number, BR: Number, BL: Number> From<(TL, TR, BR, BL)> for Corners {
    #[track_caller]
    fn from((tl, tr, br, bl): (TL, TR, BR, BL)) -> Self {
        Self::new(tl.to_f32(), tr.to_f32(), br.to_f32(), bl.to_f32())
    }
}

/// `radii` (tl, tr, br, bl) on a box of `size`, all scaled by one factor so no two adjacent ones
/// overlap (CSS Backgrounds 3 §5.5): the CPU's one copy, beside the shader's `fit_radii`.
pub fn fit(radii: [f32; 4], size: Size) -> [f32; 4] {
    let [tl, tr, br, bl] = radii;
    let f = [
        (size.w, tl + tr),
        (size.w, bl + br),
        (size.h, tl + bl),
        (size.h, tr + br),
    ]
    .into_iter()
    .filter(|&(_, sum)| sum > 0.0)
    .fold(1.0_f32, |f, (side, sum)| f.min(side.max(0.0) / sum));
    radii.map(|r| r * f)
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::geometry::corners::Corners;

    pub const RULE: &str = Corners::LANES.rule;
}

#[cfg(test)]
mod tests;
