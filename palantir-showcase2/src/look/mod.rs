//! What the tour looks like: the palettes a person edits, the tokens and the [`Kit`] a page paints
//! with, and its specimen swatches.
//!
//! [`Kit`]: kit::Kit

pub(crate) mod appearance;
pub(crate) mod kit;
pub(crate) mod per_scheme;
pub(crate) mod quiet;
pub(crate) mod tokens;

/// The least `x` in `0..=1` that `reaches` holds for, `reaches` turning true once as `x` rises
/// and holding at 1: 24 halvings, as many as an f32 mantissa holds bits.
pub(crate) fn bisect(reaches: impl Fn(f32) -> bool) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = f32::midpoint(lo, hi);
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}
