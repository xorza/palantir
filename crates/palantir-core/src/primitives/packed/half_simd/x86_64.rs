//! The F16C conversions, under a `#[target_feature]` unsafe inner. The detection is a constant in
//! a build with static F16C, where each wrapper folds to one instruction; otherwise it reads the
//! cached CPUID, and a pre-F16C CPU takes `half`'s scalar kernel.

use std::arch::is_x86_feature_detected;
use std::arch::x86_64::{
    _MM_FROUND_TO_NEAREST_INT, _mm_cvtph_ps, _mm_cvtps_ph, _mm_loadl_epi64, _mm_loadu_ps,
    _mm_max_ps, _mm_min_ps, _mm_mul_ps, _mm_set1_ps, _mm_storel_epi64,
};

#[inline]
pub(super) fn to_f32x4(bits: [u16; 4]) -> [f32; 4] {
    if is_x86_feature_detected!("f16c") {
        // SAFETY: F16C was detected just above.
        unsafe { to_f32x4_f16c(bits) }
    } else {
        to_f32x4_scalar(bits)
    }
}

#[inline]
pub(super) fn from_f32x4(src: [f32; 4]) -> [u16; 4] {
    if is_x86_feature_detected!("f16c") {
        // SAFETY: F16C was detected just above.
        unsafe { from_f32x4_f16c(src) }
    } else {
        from_f32x4_scalar(src)
    }
}

/// Decode, scale, clamp to `±limit` and re-encode in one pass; see
/// [`F16x4::scaled_saturating`](crate::primitives::packed::half_simd::F16x4::scaled_saturating).
#[inline]
pub(super) fn scaled(bits: [u16; 4], k: f32, limit: f32) -> [u16; 4] {
    if is_x86_feature_detected!("f16c") {
        // SAFETY: F16C was detected just above.
        unsafe { scaled_f16c(bits, k, limit) }
    } else {
        // One detect covers both conversions, so the fallback goes straight to the scalar pair.
        from_f32x4_scalar(to_f32x4_scalar(bits).map(|v| (v * k).clamp(-limit, limit)))
    }
}

/// The scalar encode every pre-F16C path shares. `from_f32_const`, not `from_f32`: the public
/// converter re-runs F16C detection per lane, which callers have already settled.
#[inline]
fn from_f32x4_scalar(src: [f32; 4]) -> [u16; 4] {
    src.map(|v| half::f16::from_f32_const(v).to_bits())
}

#[inline]
fn to_f32x4_scalar(bits: [u16; 4]) -> [f32; 4] {
    bits.map(|b| half::f16::from_bits(b).to_f32_const())
}

#[inline]
#[target_feature(enable = "f16c")]
unsafe fn scaled_f16c(bits: [u16; 4], k: f32, limit: f32) -> [u16; 4] {
    // SAFETY: the caller enables F16C, as `#[target_feature]` requires, and the loads and stores
    // read and write the arrays here.
    unsafe {
        let lanes = _mm_cvtph_ps(_mm_loadl_epi64(bits.as_ptr().cast()));
        let product = _mm_mul_ps(lanes, _mm_set1_ps(k));
        // Each takes its second operand when either is NaN, so a NaN lane passes through as
        // `f32::clamp` passes it.
        let clamped = _mm_min_ps(_mm_set1_ps(limit), _mm_max_ps(_mm_set1_ps(-limit), product));
        let packed = _mm_cvtps_ph::<_MM_FROUND_TO_NEAREST_INT>(clamped);
        let mut out = [0u16; 4];
        _mm_storel_epi64(out.as_mut_ptr().cast(), packed);
        out
    }
}

#[inline]
#[target_feature(enable = "f16c")]
unsafe fn to_f32x4_f16c(bits: [u16; 4]) -> [f32; 4] {
    // SAFETY: the caller enables F16C, as `#[target_feature]` requires, and the loads and stores
    // read and write the arrays here.
    unsafe {
        let v = _mm_loadl_epi64(bits.as_ptr().cast());
        let f = _mm_cvtph_ps(v);
        core::mem::transmute(f)
    }
}

#[inline]
#[target_feature(enable = "f16c")]
unsafe fn from_f32x4_f16c(src: [f32; 4]) -> [u16; 4] {
    // SAFETY: the caller enables F16C, as `#[target_feature]` requires, and the loads and stores
    // read and write the arrays here.
    unsafe {
        let v = _mm_loadu_ps(src.as_ptr());
        let h = _mm_cvtps_ph::<{ _MM_FROUND_TO_NEAREST_INT }>(v);
        let mut out = [0u16; 4];
        _mm_storel_epi64(out.as_mut_ptr().cast(), h);
        out
    }
}
