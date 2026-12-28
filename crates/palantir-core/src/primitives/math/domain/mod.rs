//! The scalar rules every public input is read through.
//!
//! *Validation* is about the value alone (finite, not negative); *coercion* is about the value
//! against its context (inside a range, an index that exists).
//!
//! - A **validating kind** is an `is_*` predicate plus a same-named checker that returns its
//!   argument or panics, in release too. Run-time values go through the predicate or a coercing
//!   kind first.
//! - A **coercing kind** is one total `const fn` that never panics.
//!
//! | Kind | Rule | Outside it |
//! |---|---|---|
//! | [`offset`] | finite | panic |
//! | [`length`] | finite, `>= 0` | panic |
//! | [`extent`] | `>= 0`, `+inf` allowed | panic |
//! | [`length_lane`] | a length that rounds to at most `65504` in f16 (one lane: below `65520`) | panic |
//! | [`lane`] | rounds to within `±65504` in f16 (below `65520`), on top of its own kind | panic |
//! | [`positive`] | finite, `> 0` | panic |
//! | [`factor`] | finite, `>= 0` | panic |
//! | [`is_refractive_index`] | finite, `>= 1` | predicate alone; a lens raises it to 1 |
//! | [`angle`] | finite | panic |
//! | [`power_of_two_in`] | a power of two in `1..=max` | panic |
//! | [`f64::range`] | both ends finite | panic; the order is kept |
//! | [`f64::bounds`] | neither end NaN, infinity allowed | panic; the ends ordered low to high |
//! | [`fraction`] | `0..=1` | clamped; non-finite is `0` |
//! | [`turn`] | `0..1` | wrapped; non-finite is `0` |
//! | [`one_turn`] | `0..=2π` | wrapped; non-finite is NaN |
//! | [`idx`] | `0..len` | clamped; no index when `len == 0` |
//!
//! Theme files are checked on load by the same predicates, and a file's lengths and offsets also
//! by [`MAX_FILE_LENGTH`]. A font size and a line height are a crate-private kind of their own,
//! finite and above [`EPS`], which the shaper and a theme file check alike. [`EPS`] is the one
//! epsilon for "can the eye resolve this". Everything is `const fn` because the setters that call
//! it are. [`vec2`] and [`f64`](mod@f64) hold the per-axis and `f64` twins. A type above `math`
//! holds its own check, as a color does.

pub(crate) mod f64;
pub(crate) mod vec2;

use std::f64::consts::TAU;
// [`f64`](mod@f64) hides the type here.
use std::primitive::f64 as Double;

/// Float comparisons at UI tolerance, below 8-bit color precision and sub-pixel resolution.
pub const EPS: f32 = 1.0e-4;

/// The largest magnitude of a length or offset a file holds, in logical px. wgpu's default
/// `max_texture_dimension_2d` is 8192, so no window is larger and no part past it can show. Seven
/// such values sum below the largest [`length_lane`], the largest finite f16, so a sum packed into
/// an f16 lane stays finite; two lengths at the lane bound would overflow.
const MAX_FILE_LENGTH: f32 = 8192.0;

/// The largest finite f16, the bound of a `lane`.
pub const MAX_LANE: f32 = half::f16::MAX.to_f32_const();

/// The least magnitude that packs to infinity: half the f16 step at [`MAX_LANE`] past it, where
/// round-to-nearest-even leaves the largest finite f16.
const LANE_LIMIT: f32 =
    MAX_LANE + (MAX_LANE - half::f16::from_bits(half::f16::MAX.to_bits() - 1).to_f32_const()) / 2.0;

#[doc(hidden)]
pub const OFFSET_RULE: &str = "an offset must be finite";
pub(crate) const FILE_LENGTH_RULE: &str =
    "a length in a file must be finite, not negative, and at most 8192";
pub(crate) const FILE_OFFSET_RULE: &str = "an offset in a file must be finite and within ±8192";
pub(crate) const FONT_LENGTH_RULE: &str =
    "font size and line height must be finite and above the UI epsilon";
#[doc(hidden)]
pub const LENGTH_RULE: &str = "a length must be finite and not negative";
#[doc(hidden)]
pub const EXTENT_RULE: &str = "an extent must not be negative or NaN";
pub(crate) const LENGTH_LANE_RULE: &str =
    "a length packed into an f16 lane must be finite, not negative, and round to at most 65504";
#[doc(hidden)]
pub const LANE_RULE: &str = "a value packed into an f16 lane must round to within ±65504";
#[doc(hidden)]
pub const POSITIVE_RULE: &str = "a positive value must be finite and above zero";
pub(crate) const FACTOR_RULE: &str = "a factor must be finite and not negative";
#[doc(hidden)]
pub const ANGLE_RULE: &str = "an angle must be finite";
pub(crate) const FRACTION_RULE: &str = "a fraction must be in 0..=1";
#[doc(hidden)]
pub const POWER_OF_TWO_RULE: &str = "the value must be a power of two no larger than its maximum";
pub(crate) const RANGE_RULE: &str = "a range must have finite ends";
#[doc(hidden)]
pub const BOUNDS_RULE: &str = "bounds must not be NaN";

#[doc(hidden)]
#[inline]
pub const fn is_approx_zero(v: f32) -> bool {
    v.abs() <= EPS
}

/// True if `v` would produce no visible paint as a magnitude (stroke width, alpha); NaN counts.
#[inline]
pub const fn is_invisible(v: f32) -> bool {
    v.is_nan() || v <= EPS
}

/// `n / d`, or zero when `d` carries no paintable magnitude (a negative `d` included, being a
/// distance that came out backwards).
#[inline]
pub const fn share_of(n: f32, d: f32) -> f32 {
    if is_invisible(d) { 0.0 } else { n / d }
}

/// Where `pos` sits along a track of `extent` as a 0..1 share, for a centered object of width
/// `band`. Usable travel is `extent - band`; none left yields zero. Unclamped.
#[inline]
pub const fn band_fraction(pos: f32, extent: f32, band: f32) -> f32 {
    share_of(pos - band * 0.5, extent - band)
}

/// True if `v` is an *offset*: finite.
#[inline]
pub const fn is_offset(v: f32) -> bool {
    v.is_finite()
}

/// `v`, which must be an *offset*: a signed distance, finite.
#[inline]
#[track_caller]
pub(crate) const fn offset(v: f32) -> f32 {
    assert!(is_offset(v), "{}", OFFSET_RULE);
    v
}

/// True if `v` is a *length*: finite and not negative.
///
/// Bounded by `f32::MAX`, not `is_finite`, here and in the other signed kinds: LLVM folds
/// `is_finite() && v >= 0.0` into one class test, which x86 lowers to a dozen integer ops where
/// these are two compares.
#[inline]
pub const fn is_length(v: f32) -> bool {
    v >= 0.0 && v <= f32::MAX
}

/// `v`, which must be a *length*: a distance, finite and not negative. Zero is a length.
#[inline]
#[track_caller]
pub const fn length(v: f32) -> f32 {
    assert!(is_length(v), "{}", LENGTH_RULE);
    v
}

/// True if `v` is an *extent*: not negative, and not NaN.
#[inline]
pub const fn is_extent(v: f32) -> bool {
    v >= 0.0
}

/// `v`, which must be an *extent*: a length or `+inf`.
#[inline]
#[track_caller]
pub(crate) const fn extent(v: f32) -> f32 {
    assert!(is_extent(v), "{}", EXTENT_RULE);
    v
}

#[inline]
pub(crate) const fn is_file_length(v: f32) -> bool {
    is_length(v) && v <= MAX_FILE_LENGTH
}

/// True if `v` is a font length, a font size or a line height the shaper accepts: finite and
/// above [`EPS`], at or under which no glyph draws.
#[inline]
pub(crate) const fn is_font_length(v: f32) -> bool {
    v.is_finite() && v > EPS
}

#[inline]
pub(crate) const fn is_file_offset(v: f32) -> bool {
    is_offset(v) && v.abs() <= MAX_FILE_LENGTH
}

/// True if `v` is a *length lane*: a [length](is_length) that is a [lane](is_lane) too, as a
/// container's gaps and a box's corner radii pack into f16 lanes.
#[inline]
pub const fn is_length_lane(v: f32) -> bool {
    is_length(v) && is_lane(v)
}

/// `v`, which must be a *length lane*: a length and a [lane].
#[inline]
#[track_caller]
pub(crate) const fn length_lane(v: f32) -> f32 {
    assert!(is_length_lane(v), "{}", LENGTH_LANE_RULE);
    v
}

/// True if `v` is a *lane*: it rounds to a finite f16, within ±65504. The rule is the rounding, so
/// a check before the pack and one of the packed lane agree. NaN is no lane.
#[inline]
pub const fn is_lane(v: f32) -> bool {
    v.abs() < LANE_LIMIT
}

/// True if every value of `vs` is a [`lane`], and so an offset too: the compares run unordered,
/// as one vector compare.
#[inline]
pub(crate) const fn are_lanes<const N: usize>(vs: [f32; N]) -> bool {
    let mut ok = true;
    let mut i = 0;
    while i < N {
        ok &= is_lane(vs[i]);
        i += 1;
    }
    ok
}

/// True if every value of `vs` is a [length lane](is_length_lane), so a factor too: an [`extent`]
/// on top of a lane, which bounds it. Unordered, as [`are_lanes`].
#[inline]
pub(crate) const fn are_length_lanes<const N: usize>(vs: [f32; N]) -> bool {
    let mut ok = true;
    let mut i = 0;
    while i < N {
        ok &= is_lane(vs[i]) & is_extent(vs[i]);
        i += 1;
    }
    ok
}

/// `v`, which must be a *lane*: a value that packs into one f16 lane, rounding to within ±65504
/// rather than to infinity. Checked on top of the value's own kind, wherever a value packs into a
/// lane: `lane(length(blur))`.
#[inline]
#[track_caller]
pub(crate) const fn lane(v: f32) -> f32 {
    assert!(is_lane(v), "{}", LANE_RULE);
    v
}

/// True if `v` is *positive*: finite and above zero.
#[inline]
pub const fn is_positive(v: f32) -> bool {
    v > 0.0 && v <= f32::MAX
}

/// `v`, which must be *positive*: finite and above zero.
#[inline]
#[track_caller]
pub const fn positive(v: f32) -> f32 {
    assert!(is_positive(v), "{}", POSITIVE_RULE);
    v
}

/// True if `v` is a *factor*: finite and not negative, a [length](is_length)'s rule under the
/// name of a multiplier.
#[inline]
pub const fn is_factor(v: f32) -> bool {
    is_length(v)
}

/// `v`, which must be a *factor*: a multiplier, finite and not negative, where zero takes the
/// whole effect away (a saturation of 0 is gray).
#[inline]
#[track_caller]
pub(crate) const fn factor(v: f32) -> f32 {
    assert!(is_factor(v), "{}", FACTOR_RULE);
    v
}

/// True if `n` is a *refractive index*: finite and at least 1.
#[inline]
pub const fn is_refractive_index(n: f32) -> bool {
    n >= 1.0 && n <= f32::MAX
}

/// True if `v` is an *angle*: finite, an [offset](is_offset)'s rule under the name of an angle.
#[inline]
pub const fn is_angle(v: f32) -> bool {
    is_offset(v)
}

/// `v`, which must be an *angle*: finite, in radians.
#[inline]
#[track_caller]
pub(crate) const fn angle(v: f32) -> f32 {
    assert!(is_angle(v), "{}", ANGLE_RULE);
    v
}

#[inline]
const fn is_power_of_two_in(n: u32, max: u32) -> bool {
    n.is_power_of_two() && n <= max
}

/// `n`, which must be a power of two in `1..=max`.
#[inline]
#[track_caller]
pub const fn power_of_two_in(n: u32, max: u32) -> u32 {
    assert!(is_power_of_two_in(n, max), "{}", POWER_OF_TWO_RULE);
    n
}

/// True if `v` is a *fraction* as a file states one: in `0..=1`.
#[inline]
pub const fn is_fraction(v: f32) -> bool {
    v >= 0.0 && v <= 1.0
}

/// `v` as a *fraction*: clamped into `0..=1`, `0` when not finite.
#[inline]
pub(crate) const fn fraction(v: f32) -> f32 {
    fraction_or(v, 0.0)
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
pub const fn fraction_or(v: f32, fallback: f32) -> f32 {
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

/// `v` as a *turn*: wrapped into `0..1`, `0` when not finite. A hue is a turn.
#[inline]
pub(crate) const fn turn(v: f32) -> f32 {
    let t = v - v.floor();
    // A hair under zero wraps to `1 - ε`, which rounds to `1.0`.
    if t.is_nan() || t >= 1.0 { 0.0 } else { t }
}

/// `v` radians wrapped into one turn, `0..=2π`, NaN when not finite: through f64, as a long run of
/// turns adds up the 1.7e-7 f32's τ is off by. For an angle that enters an f32 sum or an f16 lane
/// next, which are too coarse for a large one.
#[inline]
pub(crate) const fn one_turn(v: f32) -> f32 {
    let past_whole_turns = v as Double % TAU;
    if past_whole_turns < 0.0 {
        (past_whole_turns + TAU) as f32
    } else {
        past_whole_turns as f32
    }
}

/// `i` as an *index* into `len` items: clamped to the last, `None` when empty. Display only; the
/// caller's index is untouched.
#[inline]
pub const fn idx(i: usize, len: usize) -> Option<usize> {
    if len == 0 {
        None
    } else if i < len {
        Some(i)
    } else {
        Some(len - 1)
    }
}

/// `v` raised to `floor`, the coercion a blend that overshoots a value's floor takes. A NaN stays
/// NaN, where `f32::max` would make it the floor, so the check it reaches still refuses it.
#[inline]
pub(crate) const fn raised_to(v: f32, floor: f32) -> f32 {
    if v < floor { floor } else { v }
}

/// A theme length floored at `min`, a widget design rule rather than validation.
///
/// # Panics
///
/// When `min` is no length.
#[inline]
#[track_caller]
pub const fn length_at_least(v: f32, min: f32) -> f32 {
    assert!(is_length(min), "a length's floor must itself be a length");
    v.max(min)
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    /// Asserts `actual` is within `tolerance` of `expected`; `why` names the inexactness.
    #[track_caller]
    pub fn assert_close(
        actual: impl Into<f64>,
        expected: impl Into<f64>,
        tolerance: f64,
        why: &str,
    ) {
        assert!(
            tolerance > 0.0 && !why.is_empty(),
            "a tolerance must be positive and carry its reason"
        );
        let (actual, expected) = (actual.into(), expected.into());
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not within {tolerance} of {expected} ({why})",
        );
    }
}

#[cfg(test)]
mod tests;
