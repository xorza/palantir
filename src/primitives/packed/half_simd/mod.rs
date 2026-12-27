//! Direct 4-lane f16 ↔ f32 pack/unpack, plus the [`F16x4`] newtype that `Spacing`, `Corners`,
//! `RgbaF16`, `FillAxis` and `LoweredShadow` wrap.
//!
//! Bypasses `half`'s slice converters, which pay a runtime `is_x86_feature_detected!("f16c")` and
//! an out-of-line call per use. Each architecture's conversions are a file of their own, picked
//! here and nowhere else: `x86_64` runs the F16C intrinsics, `aarch64` the base Advanced SIMD
//! conversions inline, `portable` takes `half`'s slice path.
//!
//! # Decisions
//!
//! - **A lane holds ±65504, and nothing packs past it.** A value someone authors is refused where
//!   it enters unless it rounds to a finite f16 ([`domain::is_lane`]): [`domain::lane`] on top
//!   of its own kind, [`domain::length_lane`], `RgbaF32::validate`, `Spacing`'s constructors and
//!   `Corners::validate`. The rule is the rounding, not `<= 65504`, so a check of a packed lane
//!   agrees with one of the f32 before it. A value the crate derives from valid ones (a tween's
//!   overshoot, a sum, a scale to physical px) saturates where it packs
//!   ([`F16x4::from_lanes_saturating`], [`F16x4::scaled_saturating`]), which moves only a length
//!   past every texture a device allows (32768 px at most) or a channel past 5 million nits
//!   (65504 × the 80-nit white of scRGB). Packed as is, an out-of-range value is infinite and
//!   becomes a NaN rect or a dropped draw. Refused: one rule for both, which would either panic
//!   on a tween or quietly clamp what a caller typed.
//!
//! [`domain::is_lane`]: crate::primitives::math::domain::is_lane
//! [`domain::lane`]: crate::primitives::math::domain::lane
//! [`domain::length_lane`]: crate::primitives::math::domain::length_lane

#[cfg(target_arch = "aarch64")]
mod aarch64;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
mod portable;
#[cfg(target_arch = "x86_64")]
mod x86_64;

#[cfg(target_arch = "aarch64")]
use crate::primitives::packed::half_simd::aarch64 as arch;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
use crate::primitives::packed::half_simd::portable as arch;
#[cfg(target_arch = "x86_64")]
use crate::primitives::packed::half_simd::x86_64 as arch;

use crate::primitives::math::domain::{EPS, MAX_LANE};
use crate::primitives::math::lerp::Lerp;
use std::{array, hash};

/// Four f16 lanes packed in 8 B (`[u16; 4]`, align 2): the shared storage core behind `Corners`,
/// `Spacing`, `FillAxis`, `RgbaF16` and `LoweredShadow`'s geometry. Lane meaning is the wrapper's
/// business.
///
/// `Pod` with `repr(transparent)`, so wrappers keep the `[u16; 4]` GPU-wire layout. A wrapper
/// forwards only what it has a caller for.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct F16x4([u16; 4]);

impl F16x4 {
    /// The crate's visual tolerance as f16 bits, and the mask and exponent the lane predicates
    /// classify against.
    const EPS_BITS: u16 = half::f16::from_f32_const(EPS).to_bits();
    const ONE_MINUS_EPS_BITS: u16 = half::f16::from_f32_const(1.0 - EPS).to_bits();
    const ABS_MASK: u16 = 0x7FFF;
    const ABS_LANES: u64 = 0x7FFF_7FFF_7FFF_7FFF;
    const SIGN_LANES: u64 = 0x8000_8000_8000_8000;
    const NAN_EXP: u16 = 0x7C00;

    pub(crate) const ZERO: Self = Self([0; 4]);

    pub(crate) const ONE: Self = Self([half::f16::ONE.to_bits(); 4]);

    /// `v` saturated at ±[`MAX_LANE`]; a NaN stays NaN.
    #[inline]
    pub(crate) const fn saturate_lane(v: f32) -> f32 {
        v.clamp(-MAX_LANE, MAX_LANE)
    }

    #[inline(always)]
    const fn lane_bits(self, lane: usize) -> u16 {
        self.0[lane]
    }

    /// `lanes` packed as they are: one that is no
    /// [lane](crate::primitives::math::domain::is_lane) packs to infinity, for a check of the
    /// packed lanes to refuse.
    #[inline]
    pub(crate) fn from_lanes(lanes: [f32; 4]) -> Self {
        Self(arch::from_f32x4(lanes))
    }

    /// `lanes`, each [saturated](Self::saturate_lane) at ±65504, packed: the pack of a value the
    /// crate derives.
    #[inline]
    pub(crate) fn from_lanes_saturating(lanes: [f32; 4]) -> Self {
        Self(arch::from_f32x4(lanes.map(Self::saturate_lane)))
    }

    /// True if any lane's magnitude exceeds the f16 bit pattern `bits` (sign ignored). `bits` must
    /// be `<= 0x7FFF`.
    ///
    /// SWAR: with the sign masked every lane is at most `0x7FFF`, so adding `0x7FFF - bits` can
    /// set a lane's top bit but never carries out of it, and all four compares run as one masked
    /// add. Every lane gets the same mask and bias, so their order in the word does not matter.
    #[inline]
    const fn any_lane_above(self, bits: u16) -> bool {
        debug_assert!(bits <= 0x7FFF, "threshold must be a magnitude pattern");
        let bias = (0x7FFF - bits) as u64;
        let bias = bias | (bias << 16) | (bias << 32) | (bias << 48);
        ((self.as_u64() & Self::ABS_LANES) + bias) & Self::SIGN_LANES != 0
    }

    #[inline]
    pub(crate) const fn any_lane_non_finite(self) -> bool {
        self.any_lane_above(Self::NAN_EXP - 1)
    }

    /// True if any lane is below zero. `-0.0` is not.
    ///
    /// SWAR as [`Self::any_lane_above`]: adding `0x7FFF` to a masked lane sets its top bit exactly
    /// when its magnitude is not zero, without a carry out of it.
    #[inline]
    pub(crate) const fn any_lane_negative(self) -> bool {
        let packed = self.as_u64();
        packed & ((packed & Self::ABS_LANES) + Self::ABS_LANES) & Self::SIGN_LANES != 0
    }

    /// True if any lane is NaN: [`Self::any_lane_above`] at infinity.
    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        self.any_lane_above(Self::NAN_EXP)
    }

    /// True when every lane is within [`EPS`] of zero. NaN reports non-zero, so a fast path gated
    /// on this is never taken on an undefined lane.
    #[inline]
    pub(crate) const fn all_lanes_noop(self) -> bool {
        !self.any_lane_above(Self::EPS_BITS)
    }

    /// True when `lane` is at most [`EPS`], every negative value included, as
    /// [`domain::is_invisible`](crate::primitives::math::domain::is_invisible) reads an f32.
    /// Compares bit patterns directly, since positive f16 values are monotonic in their bits; a
    /// NaN of either sign reads as above it.
    #[inline]
    pub(crate) const fn lane_is_noop(self, lane: usize) -> bool {
        let bits = self.lane_bits(lane);
        let negative = bits & !Self::ABS_MASK != 0 && bits & Self::ABS_MASK <= Self::NAN_EXP;
        bits <= Self::EPS_BITS || negative
    }

    /// True when `lane` is within [`EPS`] of 1.0. The upper bound rejects NaN, and a negative
    /// lane's sign bit puts it above `NAN_EXP`, rejecting it too.
    #[inline]
    pub(crate) const fn lane_is_opaque(self, lane: usize) -> bool {
        let bits = self.lane_bits(lane);
        bits >= Self::ONE_MINUS_EPS_BITS && bits < Self::NAN_EXP
    }

    #[inline]
    pub(crate) fn lanes(self) -> [f32; 4] {
        arch::to_f32x4(self.0)
    }

    /// `f` of each lane in f32, packed back [saturating](Self::saturate_lane).
    #[inline]
    pub(crate) fn map(self, f: impl Fn(f32) -> f32) -> Self {
        Self::from_lanes_saturating(self.lanes().map(f))
    }

    /// `f` of each pair of lanes in f32, packed back [saturating](Self::saturate_lane).
    #[inline]
    pub(crate) fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        let (a, b) = (self.lanes(), other.lanes());
        Self::from_lanes_saturating(array::from_fn(|i| f(a[i], b[i])))
    }

    /// `self` blended to `other` lane by lane as `f32` blends, either end exact. The pack rounds a
    /// lane to a relative 2^-11, under 0.01 px a frame below 16 px.
    #[inline]
    pub(crate) fn blend(self, other: Self, t: f32) -> Self {
        if t == 0.0 {
            self
        } else if t == 1.0 {
            other
        } else {
            self.zip(other, |a, b| f32::lerp(&a, &b, t))
        }
    }

    /// The squared length of the four lanes as a vector.
    #[inline]
    pub(crate) fn magnitude_squared(self) -> f32 {
        self.lanes().iter().map(|lane| lane * lane).sum()
    }

    /// Per-lane f32 multiply, each product [saturated](Self::saturate_lane) and re-quantized
    /// through f16, as [`Self::from_lanes_saturating`] packs.
    ///
    /// Fused because `from_lanes_saturating(lanes().map(*k))` bounces through two `[f32; 4]`
    /// arrays that LLVM does not fold back into one register chain.
    #[inline]
    pub(crate) fn scaled_saturating(self, k: f32) -> Self {
        Self(arch::scaled(self.0, k, MAX_LANE))
    }

    /// The 8 storage bytes as one `u64`, in lane order. A cast, not shifts or byte arrays: one
    /// load in every backend, where Forge assembles the others piece by piece.
    #[inline]
    pub(crate) const fn as_u64(self) -> u64 {
        bytemuck::must_cast(self.0)
    }
}

impl hash::Hash for F16x4 {
    #[inline]
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.as_u64());
    }
}

#[cfg(feature = "internals")]
pub(crate) mod bench;
#[cfg(test)]
mod tests;
