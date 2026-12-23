//! The Armv8.0 Advanced SIMD conversions, `fcvtl` and `fcvtn`. Every AArch64 core has them, so
//! nothing is detected: `half`'s slice path detects FEAT_FP16, which only its half arithmetic
//! needs, and calls out of line per use, through these same two instructions. Refused: inline
//! assembly under `preserves_flags`, which both would break, as they may set the exception flags of
//! the FPSR.

use std::arch::aarch64::{
    float16x4_t, float32x4_t, vcvt_f16_f32, vcvt_f32_f16, vdupq_n_f32, vmaxq_f32, vminq_f32,
    vmulq_n_f32,
};
use std::mem::transmute;

#[inline]
pub(super) fn to_f32x4(bits: [u16; 4]) -> [f32; 4] {
    // SAFETY: the transmutes are between types of one size whose every bit pattern is valid, and
    // the conversion needs only NEON, which is in the aarch64 baseline.
    unsafe {
        let half = transmute::<[u16; 4], float16x4_t>(bits);
        transmute::<float32x4_t, [f32; 4]>(vcvt_f32_f16(half))
    }
}

/// Rounds to nearest, ties to even, under the default FPCR every Rust program runs with.
#[inline]
pub(super) fn from_f32x4(src: [f32; 4]) -> [u16; 4] {
    // SAFETY: the transmutes are between types of one size whose every bit pattern is valid, and
    // the conversion needs only NEON, which is in the aarch64 baseline.
    unsafe {
        let wide = transmute::<[f32; 4], float32x4_t>(src);
        transmute::<float16x4_t, [u16; 4]>(vcvt_f16_f32(wide))
    }
}

/// Decode, scale, clamp to `±limit` and re-encode in one pass; see
/// [`F16x4::scaled_saturating`](crate::primitives::packed::half_simd::F16x4::scaled_saturating).
#[inline]
pub(super) fn scaled(bits: [u16; 4], k: f32, limit: f32) -> [u16; 4] {
    // SAFETY: the transmutes are between types of one size whose every bit pattern is valid, and
    // the calls need only NEON, which is in the aarch64 baseline.
    unsafe {
        let half = transmute::<[u16; 4], float16x4_t>(bits);
        let product = vmulq_n_f32(vcvt_f32_f16(half), k);
        // `fmax` and `fmin` return NaN when either operand is, so a NaN lane passes through as
        // `f32::clamp` passes it.
        let clamped = vminq_f32(vdupq_n_f32(limit), vmaxq_f32(vdupq_n_f32(-limit), product));
        transmute::<float16x4_t, [u16; 4]>(vcvt_f16_f32(clamped))
    }
}
