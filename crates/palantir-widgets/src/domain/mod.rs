//! The checks and coercions the widgets' setters make, over the predicates of
//! [`palantir_core::widget::domain`]: a checker returns its argument or panics, in release too, and
//! a coercion never panics on the value.

pub(crate) mod f64;
pub(crate) mod vec2;

use palantir_core::RgbaF32;
use palantir_core::widget::domain::{
    EPS, is_color, is_extent, is_fraction, is_invisible, is_length, is_positive,
};

pub(crate) const OFFSET_RULE: &str = "an offset must be finite";
pub(crate) const LENGTH_RULE: &str = "a length must be finite and not negative";
pub(crate) const EXTENT_RULE: &str = "an extent must not be negative or NaN";
pub(crate) const POSITIVE_RULE: &str = "a positive value must be finite and above zero";
pub(crate) const POWER_OF_TWO_RULE: &str =
    "the value must be a power of two no larger than its maximum";
pub(crate) const COLOR_RULE: &str =
    "a color must have finite channels that round to within ±65504 in f16";
const RANGE_RULE: &str = "a range must have finite ends";
pub(crate) const BOUNDS_RULE: &str = "bounds must not be NaN";

#[inline]
pub(crate) const fn is_approx_zero(v: f32) -> bool {
    v.abs() <= EPS
}

/// `n / d`, or zero when `d` carries no paintable magnitude (a negative `d` included, being a
/// distance that came out backwards).
#[inline]
pub(crate) const fn share_of(n: f32, d: f32) -> f32 {
    if is_invisible(d) { 0.0 } else { n / d }
}

/// `v`, which must be a *length*: a distance, finite and not negative. Zero is a length.
#[inline]
#[track_caller]
pub(crate) const fn length(v: f32) -> f32 {
    assert!(is_length(v), "{}", LENGTH_RULE);
    v
}

/// `v`, which must be an *extent*: a length, or `+inf` for no bound.
#[inline]
#[track_caller]
pub(crate) const fn extent(v: f32) -> f32 {
    assert!(is_extent(v), "{}", EXTENT_RULE);
    v
}

/// `v`, which must be *positive*: finite and above zero.
#[inline]
#[track_caller]
pub(crate) const fn positive(v: f32) -> f32 {
    assert!(is_positive(v), "{}", POSITIVE_RULE);
    v
}

/// `v`, which must be a [color](is_color).
#[inline]
#[track_caller]
pub(crate) const fn color(v: RgbaF32) -> RgbaF32 {
    assert!(is_color(v), "{}", COLOR_RULE);
    v
}

/// `n`, which must be a power of two in `1..=max`.
#[inline]
#[track_caller]
pub(crate) const fn power_of_two_in(n: u32, max: u32) -> u32 {
    assert!(n.is_power_of_two() && n <= max, "{}", POWER_OF_TWO_RULE);
    n
}

/// `v` clamped into `0..=1`, or `fallback` where it is not finite (NaN survives `f32::clamp`, an
/// infinity would clamp to an unmeant end). The fallback is the caller's: unknown progress is
/// empty, an unknown split is centered.
///
/// # Panics
///
/// When `fallback` is outside `0..=1`.
#[inline]
#[track_caller]
pub(crate) const fn fraction_or(v: f32, fallback: f32) -> f32 {
    assert!(
        is_fraction(fallback),
        "a fraction's fallback must itself be in 0..=1",
    );
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

/// `i` as an *index* into `len` items: clamped to the last, `None` when empty. Display only; the
/// caller's index is untouched.
#[inline]
pub(crate) const fn idx(i: usize, len: usize) -> Option<usize> {
    if len == 0 {
        None
    } else if i < len {
        Some(i)
    } else {
        Some(len - 1)
    }
}

/// A theme length floored at `min`, a widget design rule rather than validation.
///
/// # Panics
///
/// When `min` is no length.
#[inline]
#[track_caller]
pub(crate) const fn length_at_least(v: f32, min: f32) -> f32 {
    assert!(is_length(min), "a length's floor must itself be a length");
    v.max(min)
}

#[cfg(test)]
mod tests;
