//! The [`domain`](super) rules for the `f64` values a `Slider` or `DragValue` binds.

use crate::widgets::domain::{BOUNDS_RULE, POSITIVE_RULE, RANGE_RULE};
use std::ops::RangeInclusive;

/// `v`, which must be *positive* (a step, a speed).
#[inline]
#[track_caller]
pub(crate) const fn positive(v: f64) -> f64 {
    assert!(v > 0.0 && v <= f64::MAX, "{}", POSITIVE_RULE);
    v
}

/// `r`, whose ends must be finite. The order is kept, as the direction is the meaning: a
/// `Slider` over `10.0..=0.0` runs from right to left.
#[inline]
#[track_caller]
pub(crate) const fn range(r: RangeInclusive<f64>) -> RangeInclusive<f64> {
    assert!(
        r.start().is_finite() && r.end().is_finite(),
        "{}",
        RANGE_RULE
    );
    r
}

/// `r`'s ends, which must not be NaN, ordered low to high, as a clamp reads them: a
/// `DragValue`'s range, which an infinite end leaves open.
#[inline]
#[track_caller]
pub(crate) const fn bounds(r: RangeInclusive<f64>) -> RangeInclusive<f64> {
    assert!(!r.start().is_nan() && !r.end().is_nan(), "{}", BOUNDS_RULE);
    let (start, end) = (*r.start(), *r.end());
    start.min(end)..=start.max(end)
}
