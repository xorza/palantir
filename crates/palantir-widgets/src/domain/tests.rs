use crate::domain::{self, EXTENT_RULE, LENGTH_RULE, OFFSET_RULE, POSITIVE_RULE, vec2};
use crate::tests_kit::panics;
use glam::Vec2;
use palantir_core::widget::Widget;
use palantir_core::{Configure as _, Sizing, TranslateScale};

/// The checks the widgets make refuse with the rule core's own setters name, so a bad value reads
/// alike whichever setter took it.
#[test]
fn the_rules_read_as_cores() {
    assert_eq!(domain::length(0.0).to_bits(), 0.0f32.to_bits());
    assert_eq!(domain::extent(f32::INFINITY), f32::INFINITY);
    assert_eq!(domain::positive(1e-40).to_bits(), 1e-40f32.to_bits());
    assert_eq!(vec2::offset(Vec2::new(1.0, -1.0)), Vec2::new(1.0, -1.0));
    let bad = Vec2::new(0.0, f32::NAN);
    panics::assert_with(LENGTH_RULE, || domain::length(-1.0));
    panics::assert_with(LENGTH_RULE, || Sizing::fixed(-1.0));
    panics::assert_with(EXTENT_RULE, || domain::extent(f32::NAN));
    panics::assert_with(EXTENT_RULE, || Widget::new().max_width(f32::NAN));
    panics::assert_with(POSITIVE_RULE, || domain::positive(0.0));
    panics::assert_with(POSITIVE_RULE, || TranslateScale::new(Vec2::ZERO, 0.0));
    panics::assert_with(OFFSET_RULE, || vec2::offset(bad));
    panics::assert_with(OFFSET_RULE, || TranslateScale::new(bad, 1.0));
}

/// A share of a collapsed divisor, zero, under the epsilon or negative, is 0.
#[test]
fn a_share_of_a_collapsed_divisor_is_zero() {
    for (n, d, want) in [
        (3.0, 4.0, 0.75),
        (3.0, 0.0, 0.0),
        (3.0, 5e-5, 0.0),
        (3.0, -4.0, 0.0),
    ] {
        assert_eq!(domain::share_of(n, d), want, "{n} of {d}");
    }
}

/// 60 on 120 with a 20 band beside 20 on 40 with a 10 band reads half of each axis.
#[test]
fn band_fraction_reads_each_axis() {
    let point = vec2::band_fraction(
        Vec2::new(60.0, 20.0),
        Vec2::new(120.0, 40.0),
        Vec2::new(20.0, 10.0),
    );
    assert_eq!(point, Vec2::splat(0.5), "{point}");
}

/// A fallback and a floor are checked themselves, and a power of two stays under its maximum.
#[test]
fn compound_kinds_check_every_part() {
    panics::assert_with("a fraction's fallback must itself be in 0..=1", || {
        domain::fraction_or(0.5, 2.0)
    });
    panics::assert_with("a length's floor must itself be a length", || {
        domain::length_at_least(1.0, -1.0)
    });

    for n in [1, 2, 4, 8, 16] {
        assert_eq!(domain::power_of_two_in(n, 16), n);
    }
    for n in [0, 3, 12, 32] {
        panics::assert_with("must be a power of two", || domain::power_of_two_in(n, 16));
    }
}

/// An index clamps to the last, or is `None` with no items.
#[test]
fn an_index_clamps_to_the_last() {
    for (i, len, want) in [
        (0, 3, Some(0)),
        (2, 3, Some(2)),
        (3, 3, Some(2)),
        (usize::MAX, 3, Some(2)),
        (0, 0, None),
        (5, 0, None),
    ] {
        assert_eq!(domain::idx(i, len), want, "index({i}, {len})");
    }
}

/// The `f64` twins: a positive value is finite and above zero, subnormals and `f64::MAX`
/// included; a range's ends are validated and its order kept; bounds take an infinite end and
/// come back low to high.
#[test]
fn f64_twins_take_their_domain_and_refuse_the_rest() {
    for v in [1e-310, f64::MIN_POSITIVE, 1.0, f64::MAX] {
        assert_eq!(domain::f64::positive(v).to_bits(), v.to_bits());
    }
    for v in [0.0, -0.0, -1e-310, -1.0, f64::NAN, f64::INFINITY] {
        panics::assert_with(POSITIVE_RULE, || domain::f64::positive(v));
    }
    assert_eq!(domain::f64::range(3.0..=1.0), 3.0..=1.0);
    assert_eq!(domain::f64::range(-1.0..=2.0), -1.0..=2.0);
    assert_eq!(domain::f64::range(5.0..=5.0), 5.0..=5.0);
    for bad in [f64::NAN..=1.0, 0.0..=f64::INFINITY, f64::NEG_INFINITY..=0.0] {
        panics::assert_with("a range must have finite ends", || {
            domain::f64::range(bad.clone())
        });
    }
    assert_eq!(domain::f64::bounds(3.0..=1.0), 1.0..=3.0);
    assert_eq!(
        domain::f64::bounds(f64::INFINITY..=0.0),
        0.0..=f64::INFINITY
    );
    assert_eq!(
        domain::f64::bounds(f64::NEG_INFINITY..=f64::INFINITY),
        f64::NEG_INFINITY..=f64::INFINITY
    );
    for bad in [f64::NAN..=1.0, 0.0..=f64::NAN] {
        panics::assert_with(domain::BOUNDS_RULE, || domain::f64::bounds(bad.clone()));
    }
}

/// The screen for caller-supplied shares: out-of-range clamps to the end overshot, and a value
/// naming no share (NaN, infinities) takes the caller's neutral.
#[test]
fn fraction_or_clamps_in_range_and_falls_back_outside_the_finite() {
    let cases: &[(f32, f32, f32)] = &[
        (0.0, 0.5, 0.0),
        (0.25, 0.5, 0.25),
        (1.0, 0.5, 1.0),
        (-0.3, 0.5, 0.0),
        (1.7, 0.5, 1.0),
        (f32::NAN, 0.5, 0.5),
        (f32::INFINITY, 0.5, 0.5),
        (f32::NEG_INFINITY, 0.5, 0.5),
        (f32::NAN, 0.0, 0.0),
        (f32::INFINITY, 1.0, 1.0),
    ];
    assert_eq!(
        vec2::fraction_or(Vec2::new(1.7, f32::NAN), Vec2::new(0.5, 0.25)),
        Vec2::new(1.0, 0.25),
        "each component clamps or falls back on its own",
    );
    for &(value, fallback, want) in cases {
        assert_eq!(
            domain::fraction_or(value, fallback),
            want,
            "fraction_or({value}, {fallback})",
        );
    }
}

/// A themed length floors at the widget's minimum and keeps anything above it.
#[test]
fn length_at_least_floors() {
    assert_eq!(domain::length_at_least(0.5, 1.0), 1.0);
    assert_eq!(domain::length_at_least(3.0, 1.0), 3.0);
    assert_eq!(domain::length_at_least(0.0, 0.0), 0.0);
}
