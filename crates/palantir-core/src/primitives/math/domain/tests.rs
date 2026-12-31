use crate::internals::panic_probe;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::math::domain::suite_internals::assert_close;
use crate::primitives::math::domain::{self, EPS, is_approx_zero, is_invisible, share_of, vec2};
use glam::Vec2;
use half::f16;
use std::f32::consts::TAU;

/// **The NaN audit.** Every paint no-op predicate must answer `true` for a NaN, or it poisons a
/// bbox, damage rect or shader lane. `is_approx_zero` and `TranslateScale::is_identity` are
/// excluded: they gate fast paths, where `true` would route a NaN into the shortcut.
#[test]
fn every_paint_noop_predicate_treats_nan_as_invisible() {
    use crate::primitives::brush::Brush;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::paint::border::Border;
    use crate::primitives::paint::shadow::Shadow;
    use crate::shape::paint::lowered_border::LoweredBorder;
    use crate::shape::paint::lowered_shadow::LoweredShadow;
    use glam::Vec2;

    const N: f32 = f32::NAN;
    let nan_color = RgbaF32::srgba(0.0, 0.0, 0.0, N);

    let cases: &[(&str, bool)] = &[
        ("is_invisible", is_invisible(N)),
        ("Size::is_paint_empty/w", Size::new(N, 4.0).is_paint_empty()),
        ("Size::is_paint_empty/h", Size::new(4.0, N).is_paint_empty()),
        (
            "Rect::is_paint_empty/size",
            Rect::new(0.0, 0.0, N, 4.0).is_paint_empty(),
        ),
        (
            "Rect::is_paint_empty/min",
            Rect::new(N, 0.0, 4.0, 4.0).is_paint_empty(),
        ),
        ("RgbaF32::is_noop", nan_color.is_noop()),
        ("RgbaF16::is_noop", RgbaF16::of(nan_color).is_noop()),
        (
            "Border::is_noop/width",
            Border::new(RgbaF32::WHITE, N).is_noop(),
        ),
        (
            "Border::is_noop/color",
            Border::new(nan_color, 2.0).is_noop(),
        ),
        (
            "LoweredBorder::is_noop/width",
            LoweredBorder::lower(Border::new(RgbaF32::WHITE, N)).is_noop(),
        ),
        (
            "LoweredBorder::is_noop/color",
            LoweredBorder::lower(Border::new(nan_color, 2.0)).is_noop(),
        ),
        ("Brush::is_noop", Brush::Solid(nan_color).is_noop()),
        (
            "Shadow::is_noop/color",
            Shadow {
                color: nan_color,
                ..Shadow::default()
            }
            .is_noop(),
        ),
        (
            "Shadow::is_noop/blur",
            Shadow {
                color: RgbaF32::WHITE,
                blur: N,
                ..Shadow::default()
            }
            .is_noop(),
        ),
        (
            "Shadow::is_noop/offset",
            Shadow {
                color: RgbaF32::WHITE,
                offset: Vec2::new(N, 0.0),
                ..Shadow::default()
            }
            .is_noop(),
        ),
        (
            "Shadow::is_noop/spread",
            Shadow {
                color: RgbaF32::WHITE,
                spread: N,
                ..Shadow::default()
            }
            .is_noop(),
        ),
        // Chrome skips `Tree::push_shape`, so these are all that guard a NaN `Chrome`.
        (
            "RgbaF16::is_noop/red",
            RgbaF16::of(RgbaF32::srgba(N, 0.0, 0.0, 1.0)).is_noop(),
        ),
        (
            "RgbaF32::is_noop/red",
            RgbaF32::srgba(N, 0.0, 0.0, 1.0).is_noop(),
        ),
        (
            "LoweredShadow::is_noop/blur",
            LoweredShadow::lower(Shadow {
                color: RgbaF32::WHITE,
                blur: N,
                ..Shadow::default()
            })
            .is_noop(),
        ),
        (
            "LoweredShadow::is_noop/offset",
            LoweredShadow::lower(Shadow {
                color: RgbaF32::WHITE,
                offset: Vec2::new(N, 0.0),
                ..Shadow::default()
            })
            .is_noop(),
        ),
    ];

    let missed: Vec<&str> = cases
        .iter()
        .filter(|(_, is_noop)| !is_noop)
        .map(|(label, _)| *label)
        .collect();
    assert!(
        missed.is_empty(),
        "these paint no-op predicates let a NaN through: {missed:?}",
    );
}

#[test]
fn approx_zero_handles_boundary_sign_and_nan() {
    let cases: &[(&str, f32, bool)] = &[
        ("exact_zero", 0.0, true),
        ("neg_zero", -0.0, true),
        ("at_eps", EPS, true),
        ("at_neg_eps", -EPS, true),
        ("just_above_eps", EPS * 1.1, false),
        ("just_below_neg_eps", -EPS * 1.1, false),
        ("nan", f32::NAN, false),
    ];
    for (label, v, want) in cases {
        assert_eq!(is_approx_zero(*v), *want, "case: {label}");
    }
}

/// A share of a collapsed divisor (zero, sub-`EPS`, negative) is 0.
#[test]
fn share_of_answers_zero_for_a_collapsed_divisor() {
    for (label, n, d, want) in [
        ("plain", 3.0, 4.0, 0.75),
        ("whole", 5.0, 5.0, 1.0),
        ("zero divisor", 3.0, 0.0, 0.0),
        ("sub-eps divisor", 3.0, EPS * 0.5, 0.0),
        ("negative divisor", 3.0, -4.0, 0.0),
    ] {
        assert_eq!(share_of(n, d), want, "{label}");
    }
}

/// Two points coincide within `EPS` Euclidean distance, inclusive.
#[test]
fn vec2_approx_eq_is_euclidean_and_inclusive() {
    for (label, b, want) in [
        ("same", Vec2::ZERO, true),
        ("half eps on x", Vec2::new(EPS * 0.5, 0.0), true),
        ("one eps on y", Vec2::new(0.0, EPS), true),
        ("two eps on x", Vec2::new(EPS * 2.0, 0.0), false),
        ("eps on both axes", Vec2::splat(EPS), false),
        ("half eps on both axes", Vec2::splat(EPS * 0.5), true),
    ] {
        assert_eq!(vec2::approx_eq(Vec2::ZERO, b), want, "{label}");
        assert_eq!(vec2::approx_eq(b, Vec2::ZERO), want, "{label}: swapped");
    }
}

/// A 20 px band on a 120 px track leaves 100 px of travel offset 10 px: 10 → 0.0, 60 → 0.5,
/// 110 → 1.0.
#[test]
fn band_fraction_offsets_by_half_the_band() {
    let cases: &[(f32, f32)] = &[
        (10.0, 0.0),
        (35.0, 0.25),
        (60.0, 0.5),
        (110.0, 1.0),
        (0.0, -0.1),
        (120.0, 1.1),
    ];
    for &(pos, want) in cases {
        let got = domain::band_fraction(pos, 120.0, 20.0);
        assert_eq!(got, want, "band_fraction({pos}) = {got}, want {want}");
    }
    assert_eq!(domain::band_fraction(15.0, 20.0, 20.0), 0.0);
    assert_eq!(domain::band_fraction(15.0, 10.0, 20.0), 0.0);
}

/// A lane is what rounds to a finite f16: below 65520 in magnitude, the largest f32 under it
/// rounding down to 65504, so a check before the pack agrees with one of the packed lane at every
/// f32 around the bound. NaN and the infinities are none.
#[test]
fn a_lane_is_what_rounds_to_a_finite_f16() {
    for (v, is_lane) in [
        (65504.0f32, true),
        (-65520.0f32.next_down(), true),
        (0.0, true),
        (65520.0, false),
        (-65520.0, false),
        (f32::NAN, false),
        (f32::INFINITY, false),
    ] {
        assert_eq!(domain::is_lane(v), is_lane, "{v}");
    }
    let mut v = 65000.0f32;
    while v < 66000.0 {
        for v in [v, -v] {
            assert_eq!(domain::is_lane(v), f16::from_f32(v).is_finite(), "{v}");
        }
        v = v.next_up();
    }
}

/// Every validating kind at its ends: accepted values come back bit for bit, refused ones panic
/// with the rule.
#[test]
fn each_validating_kind_takes_its_domain_and_refuses_the_rest() {
    type Kind = (&'static str, fn(f32) -> bool, fn(f32) -> f32);
    const IN_CONST: f32 = domain::length(2.0);
    assert_eq!(IN_CONST, 2.0);

    let rows: [(Kind, &[f32], &[f32]); 7] = [
        (
            (domain::OFFSET_RULE, domain::is_offset, domain::offset),
            &[-1e30, -1.0, 0.0, 1e30],
            &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        ),
        (
            (domain::LENGTH_RULE, domain::is_length, domain::length),
            &[0.0, -0.0, 1e-40, 1.0, 1e30, f32::MAX],
            &[
                -1e-40,
                -EPS,
                -1.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ],
        ),
        (
            (domain::FACTOR_RULE, domain::is_factor, domain::factor),
            &[0.0, -0.0, 1e-40, 1.0, 1e30, f32::MAX],
            &[
                -1e-40,
                -EPS,
                -1.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ],
        ),
        (
            (domain::EXTENT_RULE, domain::is_extent, domain::extent),
            &[0.0, 1.0, f32::INFINITY],
            &[-1.0, f32::NAN, f32::NEG_INFINITY],
        ),
        (
            (domain::LANE_RULE, domain::is_lane, domain::lane),
            &[-65519.99, -1.0, 0.0, 65504.0],
            &[
                65520.0,
                -65520.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ],
        ),
        (
            (domain::POSITIVE_RULE, domain::is_positive, domain::positive),
            &[1e-40, f32::MIN_POSITIVE, 1.0, 1e30, f32::MAX],
            &[0.0, -0.0, -1e-40, -1.0, f32::NAN, f32::INFINITY],
        ),
        (
            (domain::ANGLE_RULE, domain::is_angle, domain::angle),
            &[-7.0, 0.0, 7.0],
            &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        ),
    ];
    for ((rule, is_kind, kind), takes, refuses) in rows {
        for &v in takes {
            assert!(is_kind(v), "{rule}: takes {v}");
            assert_eq!(kind(v).to_bits(), v.to_bits(), "{rule}: returns {v}");
        }
        for &v in refuses {
            assert!(!is_kind(v), "{rule}: refuses {v}");
            panic_probe::assert_panics_with(rule, || kind(v));
        }
    }
    // A type of several length lanes checks them together, so the kind is a predicate alone.
    for v in [0.0, 1.0, 65504.0, 65519.99] {
        assert!(domain::is_length_lane(v), "takes {v}");
    }
    for v in [65520.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(!domain::is_length_lane(v), "refuses {v}");
    }
    // A lens raises its index to 1 rather than refusing it, so the kind is a predicate alone.
    for n in [1.0, 1.5, 4.0, f32::MAX] {
        assert!(domain::is_refractive_index(n), "takes {n}");
    }
    for n in [
        0.999_999_94,
        0.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        assert!(!domain::is_refractive_index(n), "refuses {n}");
    }
}

/// A kind of two axes checks both.
#[test]
fn vec2_kinds_check_every_axis() {
    assert_eq!(vec2::offset(Vec2::new(1.0, -1.0)), Vec2::new(1.0, -1.0));
    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        vec2::offset(Vec2::new(f32::INFINITY, 0.0))
    });
    assert!(vec2::is_lane(Vec2::new(65504.0, -65504.0)));
    assert!(!vec2::is_lane(Vec2::new(65520.0, 0.0)));
    assert!(!vec2::is_lane(Vec2::new(0.0, -65520.0)));
}

/// The coercing kinds are total: a fraction clamps and reads non-finite as `0`;
/// a turn wraps (`1.25 - 1 = 0.25`) and a hair below zero lands on `0`.
#[test]
fn coercing_kinds_are_total() {
    for (v, want) in [
        (0.0, 0.0),
        (0.25, 0.25),
        (1.0, 1.0),
        (-0.3, 0.0),
        (1.7, 1.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
    ] {
        assert_eq!(domain::fraction(v), want, "fraction({v})");
    }
    for (v, want) in [(0.0, true), (-0.0, true), (1.0, true), (1.0001, false)] {
        assert_eq!(domain::is_fraction(v), want, "is_fraction({v})");
    }
    assert!(!domain::is_fraction(f32::NAN));

    for (v, want) in [
        (0.0, 0.0),
        (0.25, 0.25),
        (1.25, 0.25),
        (-0.75, 0.25),
        (1.0, 0.0),
        (-1.0, 0.0),
        (-1e-10, 0.0),
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
    ] {
        assert_eq!(domain::turn(v), want, "turn({v})");
    }
}

/// An angle wraps into one turn whichever way it runs: 1e9 is 159 154 943 turns and 0.5774 rad,
/// -1000 is 0.9735 rad past -159 turns, 2π − 0.9735 = 5.3096.
#[test]
fn one_turn_wraps_any_angle() {
    for (angle, want) in [
        (0.0, 0.0),
        (1.0, 1.0),
        (-1.0, TAU - 1.0),
        (1e9, 0.577_395_5),
        (-1000.0, 5.309_649),
    ] {
        let got = domain::one_turn(angle);
        assert_close(
            got,
            want,
            1e-6,
            "f32 rounds an angle under a turn by 2.4e-7",
        );
    }
    assert!(domain::one_turn(f32::NAN).is_nan());
}
