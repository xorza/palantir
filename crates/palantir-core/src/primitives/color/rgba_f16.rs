//! Linear RGB in four f16 lanes: the lowered color every draw lane carries.

use crate::primitives::color::RgbaF32;
use crate::primitives::packed::half_simd::F16x4;

/// Linear-RGB color packed as four f16 lanes in 8 B (align 2), half of `RgbaF32` at display
/// precision (f16 carries ~3 decimal digits and magnitudes up to 65504, the bound
/// `RgbaF32::assert_valid` holds a color to). Hash delegates to [`F16x4`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RgbaF16(F16x4);

impl RgbaF16 {
    pub const TRANSPARENT: Self = Self(F16x4::ZERO);

    /// Opaque white: the identity of the channel-wise multiply a color lane applies to a ramp
    /// sample.
    pub const WHITE: Self = Self(F16x4::ONE);

    /// `color` lowered, as [`Self::new`] lowers its channels.
    #[inline]
    pub fn of(color: RgbaF32) -> Self {
        Self::new(color.r, color.g, color.b, color.a)
    }

    /// Linear channels and a straight alpha packed to f16 lanes.
    ///
    /// The one place a color is lowered, so the one clamp: a tween that overshoots (`OutBack`, a
    /// bouncy spring) may carry alpha past `0..=1` or a channel below zero, which the blend would
    /// paint as light added or taken away. Channels above 1 stay, as HDR, up to 65504, where a
    /// channel the crate derived saturates; `RgbaF32::assert_valid` holds an authored one there. A
    /// NaN passes through, for [`Self::is_noop`] to drop.
    #[inline]
    pub fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self(F16x4::from_lanes_saturating([
            at_least_zero(r),
            at_least_zero(g),
            at_least_zero(b),
            if a > 1.0 { 1.0 } else { at_least_zero(a) },
        ]))
    }

    /// Scale the alpha lane by `by`, leaving the color lanes alone (storage is straight-alpha, so
    /// no premultiply).
    #[inline]
    #[must_use]
    pub fn faded(self, by: f32) -> Self {
        let [r, g, b, a] = self.0.lanes();
        Self::new(r, g, b, a * by)
    }

    #[inline]
    pub const fn is_noop(self) -> bool {
        // A NaN in any lane, not just alpha, reaches the shader as garbage; covering all four
        // costs one masked add.
        self.0.lane_is_noop(3) || self.0.has_nan()
    }

    /// True when alpha is within `EPS` of 1.0 (the mirror of `is_noop`). On this tier alone:
    /// occlusion pruning asks, in the composer, which sees lowered color.
    #[inline]
    pub const fn is_opaque(self) -> bool {
        self.0.lane_is_opaque(3)
    }

    #[inline]
    pub(crate) const fn as_u64(self) -> u64 {
        self.0.as_u64()
    }

    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        self.0.has_nan()
    }
}

/// `v`, or zero when it is negative; a NaN is kept, where `f32::max` would drop it.
#[inline]
fn at_least_zero(v: f32) -> f32 {
    if v < 0.0 { 0.0 } else { v }
}

impl From<RgbaF16> for RgbaF32 {
    #[inline]
    fn from(c: RgbaF16) -> Self {
        let [r, g, b, a] = c.0.lanes();
        Self { r, g, b, a }
    }
}
