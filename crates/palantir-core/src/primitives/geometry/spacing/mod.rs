//! Per-side padding and margin: four f16 lanes in eight bytes, like `Corners` and `RgbaF16`.

use crate::primitives::geometry::size::Size;
use crate::primitives::math::animatable::{Animatable, PX_SETTLE_EPS};
use crate::primitives::math::domain;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::math::num::Number;
use crate::primitives::packed::half_simd::F16x4;
use crate::primitives::packed::serde::{LaneFormat, TwoNode};
use ::serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{array, fmt, ops};

/// Per-side spacing (padding / margin) as four f16 lanes in `[u16; 4]`, order
/// `left | top | right | bottom`.
///
/// Lossless for integers up to 2048; above that an f16 step is 2 px below 4096 and 4 px below
/// 8192, rounding by up to ±1 px and ±2 px.
///
/// Hash is one `u64` write of the packed form; `NodeSettings::hash_layout` folds this twice per
/// node every frame.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[must_use]
pub struct Spacing(F16x4);

impl Spacing {
    /// A file's two values are `[horizontal, vertical]`.
    pub(crate) const LANES: LaneFormat = LaneFormat {
        fields: &["left", "top", "right", "bottom"],
        two_node: TwoNode::Alternate,
        rule: "a spacing lane must be finite and round to within ±65504 in f16",
        is_valid: domain::is_lane,
    };

    /// All lanes zero.
    pub const ZERO: Self = Self(F16x4::ZERO);

    /// Four lanes in lane order.
    ///
    /// # Panics
    ///
    /// Panics on a lane an edge cannot hold, at the caller's site.
    #[inline]
    #[track_caller]
    fn checked(lanes: [f32; 4]) -> Self {
        assert!(
            lanes.into_iter().all(domain::is_lane),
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

    /// The left edge.
    pub fn left(self) -> f32 {
        self.to_array()[0]
    }

    /// The top edge.
    pub fn top(self) -> f32 {
        self.to_array()[1]
    }

    /// The right edge.
    pub fn right(self) -> f32 {
        self.to_array()[2]
    }

    /// The bottom edge.
    pub fn bottom(self) -> f32 {
        self.to_array()[3]
    }

    /// Packed 8-byte form, used by `NodeSettings::hash_layout`.
    #[inline]
    pub(crate) const fn as_u64(self) -> u64 {
        self.0.as_u64()
    }

    /// The same value on all four edges.
    ///
    /// # Panics
    ///
    /// Panics unless `v` packs to a finite f16, as [`Self::new`].
    #[inline]
    #[track_caller]
    pub fn all(v: f32) -> Self {
        Self::checked([v, v, v, v])
    }

    /// `x` on left and right, `y` on top and bottom: horizontal first, as a `Vec2` orders them.
    ///
    /// # Panics
    ///
    /// Panics unless both pack to finite f16s, as [`Self::new`].
    #[inline]
    #[track_caller]
    pub fn xy(x: f32, y: f32) -> Self {
        Self::checked([x, y, x, y])
    }

    /// Each edge independently, in logical pixels.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [lane](crate::widget::domain::is_lane): finite, and below 65520
    /// in magnitude, which rounds to 65504. A larger edge would pack to infinity.
    #[inline]
    #[track_caller]
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self::checked([left, top, right, bottom])
    }

    /// This spacing with the left edge set to `left`.
    ///
    /// # Panics
    ///
    /// Panics on an edge [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_left(self, left: f32) -> Self {
        let [_, top, right, bottom] = self.to_array();
        Self::checked([left, top, right, bottom])
    }

    /// This spacing with the top edge set to `top`.
    ///
    /// # Panics
    ///
    /// Panics on an edge [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_top(self, top: f32) -> Self {
        let [left, _, right, bottom] = self.to_array();
        Self::checked([left, top, right, bottom])
    }

    /// This spacing with the right edge set to `right`.
    ///
    /// # Panics
    ///
    /// Panics on an edge [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_right(self, right: f32) -> Self {
        let [left, top, _, bottom] = self.to_array();
        Self::checked([left, top, right, bottom])
    }

    /// This spacing with the bottom edge set to `bottom`.
    ///
    /// # Panics
    ///
    /// Panics on an edge [`Self::new`] refuses.
    #[inline]
    #[track_caller]
    pub fn with_bottom(self, bottom: f32) -> Self {
        let [left, top, right, _] = self.to_array();
        Self::checked([left, top, right, bottom])
    }

    /// The size this spacing costs: `w = left + right`, `h = top + bottom`.
    #[inline]
    pub fn sums(self) -> Size {
        let [l, t, r, b] = self.to_array();
        Size::new(l + r, t + b)
    }
}

/// A spacing the crate derives from valid lengths (a padding grown by a border, ink past a
/// glyph run), whose lanes saturate at ±65504 rather than pack to
/// infinity. Such a spacing reaches past every window a texture can fill, so the clamp changes
/// nothing drawn. Authored spacings go through [`Spacing::new`], which refuses.
///
/// # Panics
///
/// Panics on a NaN lane, which no valid length makes.
#[inline]
#[track_caller]
pub fn saturating(lanes: [f32; 4]) -> Spacing {
    Spacing::checked(lanes.map(F16x4::saturate_lane))
}

impl fmt::Debug for Spacing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [left, top, right, bottom] = self.to_array();
        f.debug_struct("Spacing")
            .field("left", &left)
            .field("top", &top)
            .field("right", &right)
            .field("bottom", &bottom)
            .finish()
    }
}

/// Per edge.
impl Lerp for Spacing {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        Self(a.0.blend(b.0, t))
    }
}

/// Per lane, packed back saturating as its [`Lerp`] is.
impl Animatable for Spacing {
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
}

/// One value on all four edges.
impl<T: Number> From<T> for Spacing {
    #[track_caller]
    fn from(v: T) -> Self {
        Self::all(v.to_f32())
    }
}

impl Serialize for Spacing {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::LANES.serialize(self.to_array(), serializer)
    }
}

impl<'de> Deserialize<'de> for Spacing {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::LANES
            .deserialize(deserializer)
            .map(|lanes| Self(F16x4::from_lanes(lanes)))
    }
}

/// Side by side, each lane saturating at ±65504 rather than refusing as [`Spacing::new`] does: a
/// sum of two valid spacings is a spacing the crate derives.
impl ops::Add for Spacing {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        let (a, b) = (self.to_array(), rhs.to_array());
        saturating(array::from_fn(|side| a[side] + b[side]))
    }
}

/// `(horizontal, vertical)` — both sides on each axis.
impl<X: Number, Y: Number> From<(X, Y)> for Spacing {
    #[track_caller]
    fn from((x, y): (X, Y)) -> Self {
        Self::xy(x.to_f32(), y.to_f32())
    }
}

/// `(left, top, right, bottom)` — matches struct field order.
impl<L: Number, T: Number, R: Number, B: Number> From<(L, T, R, B)> for Spacing {
    #[track_caller]
    fn from((l, t, r, b): (L, T, R, B)) -> Self {
        Self::new(l.to_f32(), t.to_f32(), r.to_f32(), b.to_f32())
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::geometry::spacing::Spacing;

    pub const RULE: &str = Spacing::LANES.rule;
}

#[cfg(test)]
mod tests;
