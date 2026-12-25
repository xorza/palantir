use crate::internals::panic_probe;
use crate::primitives::brush::Brush;
use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::brush::gradient::conic_geometry::ConicGeometry;
use crate::primitives::brush::gradient::gradient_geometry::GradientGeometry;
use crate::primitives::brush::gradient::linear_geometry::LinearGeometry;
use crate::primitives::brush::gradient::radial_geometry::RadialGeometry;
use crate::primitives::brush::gradient::stops::{GradientStops, MAX_STOPS, Stop};
use crate::primitives::brush::gradient::{Gradient, Interpolation, Spread};
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::color::{self, RgbaF32};
use crate::primitives::math::animatable::Animatable;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::lerp::Lerp;
use glam::Vec2;
use ron::ser;
use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};

/// `Gradient::hash_visual` is what `RecordStore::lower_brush` folds into a record's gradient
/// content hash.
fn h(g: &Gradient) -> u64 {
    let mut s = DefaultHasher::new();
    g.hash_visual(&mut s);
    s.finish()
}

/// `Gradient`'s `Hash`, the `hash_eq` half of its `PartialEq`.
fn h_eq(g: &Gradient) -> u64 {
    let mut s = DefaultHasher::new();
    g.hash(&mut s);
    s.finish()
}

#[derive(Debug, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StopsDocument {
    stops: GradientStops,
}

/// `Gradient::hash` feeds shape identity, so `±0.0` and NaN variants must collapse.
#[test]
fn linear_gradient_hash_tracks_canonical_content() {
    let nan_a = f32::from_bits(0x7fc0_0001);
    let nan_b = f32::from_bits(0x7fc0_0002);
    assert!(nan_a.is_nan() && nan_b.is_nan());
    let [neg_zero_stops, zero_stops] = [-0.0, 0.0].map(|offset| {
        [
            Stop::new(offset, RgbaF32::BLACK),
            Stop::new(1.0, RgbaF32::WHITE),
        ]
    });
    let cases: &[(&str, Gradient, Gradient)] = &[
        (
            "angle_neg_zero_eq_pos_zero",
            Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]),
            Gradient::linear(-0.0, [RgbaF32::BLACK, RgbaF32::WHITE]),
        ),
        (
            "angle_nan_bit_patterns_collapse",
            Gradient::linear(nan_a, [RgbaF32::BLACK, RgbaF32::WHITE]),
            Gradient::linear(nan_b, [RgbaF32::BLACK, RgbaF32::WHITE]),
        ),
        (
            "stop_offset_neg_zero_eq_pos_zero",
            Gradient::horizontal(neg_zero_stops),
            Gradient::horizontal(zero_stops),
        ),
    ];
    assert_eq!(neg_zero_stops, zero_stops);
    for (label, x, y) in cases {
        assert_eq!(h(x), h(y), "case: {label}");
    }

    // `Hash` folds only the signed zeros, as `==` does: a sub-`EPS` angle and a NaN's payload
    // stay apart there, while the record's hash collapses them.
    let stops = [RgbaF32::BLACK, RgbaF32::WHITE];
    let (zero, neg_zero) = (Gradient::linear(0.0, stops), Gradient::linear(-0.0, stops));
    assert_eq!(zero, neg_zero);
    assert_eq!(h_eq(&zero), h_eq(&neg_zero));
    let tiny = Gradient::linear(domain::EPS * 0.5, stops);
    assert_eq!(h(&zero), h(&tiny));
    assert_ne!(h_eq(&zero), h_eq(&tiny));
    let (nan_a, nan_b) = (
        Gradient::linear(nan_a, stops),
        Gradient::linear(nan_b, stops),
    );
    assert_eq!(h(&nan_a), h(&nan_b));
    assert_ne!(h_eq(&nan_a), h_eq(&nan_b));

    let two_stops = Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]);
    let three_stops = Gradient::horizontal([
        RgbaF32::BLACK,
        RgbaF32::new(0.5, 0.5, 0.5, 1.0),
        RgbaF32::WHITE,
    ]);
    let recolored = Gradient::horizontal([RgbaF32::BLACK, RgbaF32::new(1.0, 0.0, 0.0, 1.0)]);
    assert_ne!(h(&two_stops), h(&three_stops));
    assert_ne!(h(&two_stops), h(&recolored));
}

/// Each part of a gradient moves its hash: the kind, each kind's geometry, the interpolation and
/// the spread. The three kinds share their first word's layout, so the kind's own lane is what
/// keeps a linear gradient at angle 0 apart from the others.
#[test]
fn gradient_hash_moves_with_each_field() {
    let stops = [RgbaF32::BLACK, RgbaF32::WHITE];
    let linear = Gradient::linear(0.0, stops);
    let radial = Gradient::centered_radial(stops);
    let conic = Gradient::centered_conic(stops);
    let with_geometry = |base: &Gradient, geometry| Gradient {
        geometry,
        ..base.clone()
    };
    let cases = [
        ("linear vs radial", &linear, radial.clone()),
        ("linear vs conic", &linear, conic.clone()),
        ("radial vs conic", &radial, conic.clone()),
        ("linear angle", &linear, Gradient::linear(0.5, stops)),
        (
            "radial center",
            &radial,
            with_geometry(
                &radial,
                GradientGeometry::Radial(RadialGeometry {
                    center: Vec2::new(0.25, 0.5),
                    radius: Vec2::splat(0.5),
                    spread: Spread::Pad,
                }),
            ),
        ),
        (
            "radial radius",
            &radial,
            with_geometry(
                &radial,
                GradientGeometry::Radial(RadialGeometry {
                    center: Vec2::splat(0.5),
                    radius: Vec2::new(0.5, 0.25),
                    spread: Spread::Pad,
                }),
            ),
        ),
        (
            "conic center",
            &conic,
            with_geometry(
                &conic,
                GradientGeometry::Conic(ConicGeometry {
                    center: Vec2::new(0.25, 0.5),
                    start_angle: 0.0,
                }),
            ),
        ),
        (
            "conic start angle",
            &conic,
            with_geometry(
                &conic,
                GradientGeometry::Conic(ConicGeometry {
                    center: Vec2::splat(0.5),
                    start_angle: 0.5,
                }),
            ),
        ),
        (
            "interpolation",
            &linear,
            linear.clone().with_interpolation(Interpolation::Linear),
        ),
        (
            "spread",
            &radial,
            with_geometry(
                &radial,
                GradientGeometry::Radial(RadialGeometry {
                    center: Vec2::splat(0.5),
                    radius: Vec2::splat(0.5),
                    spread: Spread::Reflect,
                }),
            ),
        ),
    ];
    for (label, base, other) in cases {
        assert_ne!(h(base), h(&other), "case: {label}");
    }
}

#[test]
fn authoring_values_convert_to_their_brush_variants() {
    let color = RgbaF32::WHITE;
    let linear = Gradient::linear(0.25, [RgbaF32::BLACK, RgbaF32::WHITE]);
    let radial = Gradient::centered_radial([RgbaF32::BLACK, RgbaF32::WHITE]);
    let conic = Gradient::centered_conic([RgbaF32::BLACK, RgbaF32::WHITE]);

    assert_eq!(Brush::from(color), Brush::Solid(color));
    // sRGB 0 and 255 decode to exactly 0.0 and 1.0; alpha is straight: 51 / 255 = 0.2.
    let bytes = SrgbaU8::new(255, 0, 255, 51);
    let decoded = RgbaF32::new(1.0, 0.0, 1.0, 0.2);
    assert_eq!(Brush::from(bytes), Brush::Solid(decoded));
    assert_eq!(Brush::from(linear.clone()), Brush::Gradient(linear));
    assert_eq!(Brush::from(radial.clone()), Brush::Gradient(radial));
    assert_eq!(Brush::from(conic.clone()), Brush::Gradient(conic));
}

#[test]
fn solid_solid_animatable_lerp_matches_color() {
    let a = RgbaF32::BLACK;
    let b = RgbaF32::WHITE;
    let mid_color = RgbaF32::lerp(&a, &b, 0.5);
    let mid_brush = Brush::lerp(&Brush::Solid(a), &Brush::Solid(b), 0.5);
    assert_eq!(mid_brush, Brush::Solid(mid_color));
}

#[test]
fn solid_is_noop_iff_color_is_noop() {
    assert!(Brush::Solid(RgbaF32::TRANSPARENT).is_noop());
    assert!(!Brush::Solid(RgbaF32::BLACK).is_noop());
}

/// Two through `MAX_STOPS` stops hold at every door: `GradientStops::new`, a gradient's `new`, and
/// deserialization.
#[test]
fn gradient_stop_count_is_enforced_by_construction_and_deserialization() {
    let offset = |idx: usize, count: usize| idx as f32 / count.max(1) as f32;
    let stops = |count: usize| {
        (0..count)
            .map(|idx| Stop::new(offset(idx, count), RgbaF32::WHITE))
            .collect::<Vec<_>>()
    };
    let serialized = |count: usize| {
        let mut document = String::from("(stops: [");
        for idx in 0..count {
            let offset = offset(idx, count);
            write!(document, "(offset: {offset}, color: \"#ffffff\"),").unwrap();
        }
        document.push_str("])");
        document
    };
    let radial = |count: usize| Gradient::centered_radial(ColorRamp::new(stops(count)));

    for (count, rejection) in [
        (0, Some("gradient requires at least 2 stops, got 0")),
        (1, Some("gradient requires at least 2 stops, got 1")),
        (2, None),
        (8, None),
        (9, Some("gradient stop count exceeds MAX_STOPS = 8")),
    ] {
        let deserialized =
            ron::from_str::<StopsDocument>(&serialized(count)).map(|value| value.stops.len());
        assert_eq!(
            deserialized.is_ok(),
            rejection.is_none(),
            "deserializer count {count}",
        );
        if let Some(message) = rejection {
            panic_probe::assert_panics_with(message, || GradientStops::new(stops(count)));
            panic_probe::assert_panics_with(message, || radial(count));
            panic_probe::assert_panics_with(message, || {
                ColorRamp::evenly(vec![RgbaF32::WHITE; count])
            });
        } else {
            assert!((2..=MAX_STOPS).contains(&count));
            assert_eq!(GradientStops::new(stops(count)).len(), count);
            assert_eq!(radial(count).ramp.stops.len(), count);
            assert_eq!(deserialized.unwrap(), count);
        }
    }
}

/// A bad stop count or stop color panics at the caller's line through every public door: a stop,
/// the stop run, the ramp from stops and from colors, and each kind's `new` and shorthand.
#[test]
fn a_bad_gradient_panics_at_the_call_site() {
    const NAN: RgbaF32 = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
    const W: RgbaF32 = RgbaF32::WHITE;
    const C: Vec2 = Vec2::splat(0.5);
    fn one() -> [Stop; 1] {
        [Stop::new(0.0, W)]
    }
    fn nine() -> [Stop; MAX_STOPS + 1] {
        [Stop::new(0.0, W); MAX_STOPS + 1]
    }
    let few: [(u32, fn()); 6] = [
        (line!(), || _ = GradientStops::new(one())),
        (line!(), || _ = ColorRamp::new(one())),
        (line!(), || _ = Gradient::horizontal(one())),
        (line!(), || _ = Gradient::radial(C, C, one())),
        (line!(), || _ = Gradient::conic(C, 0.0, one())),
        (line!(), || _ = Gradient::centered_radial([W])),
    ];
    let many: [(u32, fn()); 2] = [
        (line!(), || _ = Gradient::horizontal(nine())),
        (line!(), || _ = ColorRamp::from([W; MAX_STOPS + 1])),
    ];
    let color: [(u32, fn()); 5] = [
        (line!(), || _ = Stop::new(0.0, NAN)),
        (line!(), || _ = ColorRamp::from([NAN, W])),
        (line!(), || _ = Gradient::horizontal([W, NAN])),
        (line!(), || _ = Gradient::radial(C, C, [NAN, W])),
        (line!(), || _ = Gradient::conic(C, 0.0, [W, NAN])),
    ];
    for (fragment, cases) in [
        ("gradient requires at least 2 stops", &few[..]),
        ("gradient stop count exceeds MAX_STOPS", &many[..]),
        (color::CHANNEL_RULE, &color[..]),
    ] {
        for &(line, construct) in cases {
            let site = panic_probe::panic_site(fragment, construct);
            assert_eq!(site, format!("{}:{line}", file!()), "{fragment}");
        }
    }
}

/// Each kind's two-color gradient runs 0 → 1; Oklab for every kind, as CSS Color 4 interpolates
/// every gradient, and a radial one pads. It paints unless both stops are transparent, is never
/// solid, and setters change only what they name.
#[test]
fn a_two_color_gradient_takes_its_kind_defaults() {
    fn check(
        kind: &str,
        of_colors: impl Fn(RgbaF32, RgbaF32) -> Gradient,
        interpolation: Interpolation,
    ) {
        let g = of_colors(RgbaF32::BLACK, RgbaF32::WHITE);
        let offsets = [g.ramp.stops[0].offset(), g.ramp.stops[1].offset()];
        assert_eq!((g.ramp.stops.len(), offsets), (2, [0.0, 1.0]), "{kind}");
        assert_eq!(g.ramp.interpolation, interpolation, "{kind}");
        let brush = Brush::from(g.clone());
        assert!(!brush.is_noop(), "{kind}");
        assert_eq!(brush.as_solid(), None, "{kind}");

        let clear = of_colors(RgbaF32::TRANSPARENT, RgbaF32::WHITE.with_alpha(0.0));
        assert!(Brush::from(clear).is_noop(), "{kind}: all transparent");

        let other = match interpolation {
            Interpolation::Linear => Interpolation::Oklab,
            Interpolation::Oklab => Interpolation::Linear,
        };
        let overridden = g.clone().with_interpolation(other);
        assert_eq!(overridden.ramp.interpolation, other, "{kind}");
        assert_eq!(overridden.ramp.stops, g.ramp.stops, "{kind}");
        assert_eq!(overridden.geometry, g.geometry, "{kind}");
    }
    check(
        "linear",
        |a, b| Gradient::horizontal([a, b]),
        Interpolation::Oklab,
    );
    check(
        "radial",
        |a, b| Gradient::centered_radial([a, b]),
        Interpolation::Oklab,
    );
    check(
        "conic",
        |a, b| Gradient::centered_conic([a, b]),
        Interpolation::Oklab,
    );

    // Each kind keeps the geometry its `new` takes: center (0.25, 0.75) and radius
    // (0.5, 0.125) are exact in f16, as is the conic's center; its angle π/4 rounds there.
    let radial = Gradient::radial(
        Vec2::new(0.25, 0.75),
        Vec2::new(0.5, 0.125),
        [RgbaF32::WHITE, RgbaF32::BLACK],
    );
    assert_eq!(
        radial.geometry,
        GradientGeometry::Radial(RadialGeometry {
            center: Vec2::new(0.25, 0.75),
            radius: Vec2::new(0.5, 0.125),
            spread: Spread::Pad,
        })
    );
    assert_eq!(radial.axis().lanes(), [0.25, 0.75, 0.5, 0.125]);
    let conic = Gradient::conic(
        Vec2::new(0.25, 0.75),
        FRAC_PI_4,
        [RgbaF32::WHITE, RgbaF32::BLACK],
    );
    assert_eq!(
        conic.geometry,
        GradientGeometry::Conic(ConicGeometry {
            center: Vec2::new(0.25, 0.75),
            start_angle: FRAC_PI_4,
        })
    );
}

/// In code a stop offset is coerced (out of range clamps, non-finite reads 0) and a non-finite
/// color channel panics. A file refuses any offset outside `0..=1`.
#[test]
fn stop_offsets_coerce_in_code_and_are_refused_in_files() {
    for (offset, want) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-0.5, 0.0),
        (1.5, 1.0),
        (0.5, 128.0 / 255.0),
    ] {
        assert_eq!(Stop::new(offset, RgbaF32::WHITE).offset(), want, "{offset}");
    }
    panic_probe::assert_panics_with(color::CHANNEL_RULE, || {
        Stop::new(0.5, RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0))
    });

    for literal in ["NaN", "inf", "-inf", "-0.5", "1.5"] {
        let document = format!(
            "(stops: [\
               (offset: {literal}, color: \"#ffffff\"),\
               (offset: 1.0, color: \"#000000\"),\
             ])"
        );
        let error = ron::from_str::<StopsDocument>(&document).unwrap_err();
        assert!(
            error.to_string().contains(domain::FRACTION_RULE),
            "{literal} produced unexpected error: {error}",
        );
    }
}

/// Every kind round-trips; a file whose geometry breaks its kind is a deserialization error:
/// angles are angles, centers offsets, radial radius a length per axis.
#[test]
fn every_gradient_variant_round_trips_and_files_refuse_bad_geometry() {
    #[derive(Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct BrushDocument {
        brush: Brush,
    }

    let brushes = [
        Gradient::linear(0.25, [RgbaF32::BLACK, RgbaF32::WHITE]).into(),
        Gradient::centered_radial([RgbaF32::BLACK, RgbaF32::WHITE]).into(),
        Gradient::centered_conic([RgbaF32::BLACK, RgbaF32::WHITE]).into(),
    ];
    for brush in brushes {
        let document = BrushDocument { brush };
        let encoded = ser::to_string(&document).expect("serialize valid gradient");
        let decoded = ron::from_str::<BrushDocument>(&encoded).expect("deserialize valid gradient");
        assert_eq!(decoded, document);
    }

    let ramp = r##"ramp:(stops:[(offset:0.0,color:"#000000"),(offset:1.0,color:"#ffffff")],interpolation:Oklab)"##;
    for (geometry, rule) in [
        ("Linear((angle:inf))", domain::ANGLE_RULE),
        (
            "Radial((center:(NaN,0.5),radius:(0.5,0.5),spread:Pad))",
            domain::FILE_OFFSET_RULE,
        ),
        (
            "Radial((center:(0.5,0.5),radius:(-0.5,0.5),spread:Pad))",
            domain::FILE_LENGTH_RULE,
        ),
        (
            "Conic((center:(0.5,inf),start_angle:0.0))",
            domain::FILE_OFFSET_RULE,
        ),
        (
            "Conic((center:(0.5,0.5),start_angle:NaN))",
            domain::ANGLE_RULE,
        ),
    ] {
        let document = format!("(brush:Gradient((geometry:{geometry},{ramp})))");
        let error = ron::from_str::<BrushDocument>(&document).unwrap_err();
        assert!(error.to_string().contains(rule), "{geometry}: {error}");
    }
    let valid = format!("(brush:Gradient((geometry:Linear((angle:0.25)),{ramp})))");
    assert_eq!(
        ron::from_str::<BrushDocument>(&valid).expect("a valid gradient reads"),
        BrushDocument {
            brush: Gradient::linear(0.25, [RgbaF32::BLACK, RgbaF32::WHITE]).into()
        },
        "the file's shape is the type's: geometry and ramp by name",
    );
}

#[test]
fn gradient_builders_preserve_geometry_stops_and_options() {
    let linear = Gradient::linear(
        PI / 2.0,
        [
            Stop::new(-1.0, RgbaF32::hex(0x000000)),
            Stop::new(0.5, RgbaF32::hex(0x808080)),
            Stop::new(2.0, RgbaF32::hex(0xffffff)),
        ],
    )
    .with_interpolation(Interpolation::Linear);
    assert_eq!(
        linear.geometry,
        GradientGeometry::Linear(LinearGeometry { angle: PI / 2.0 })
    );
    assert_eq!(linear.ramp.stops.len(), 3);
    assert_eq!(linear.ramp.stops[0].offset(), 0.0);
    assert_eq!(linear.ramp.stops[1].offset(), 128.0 / 255.0);
    assert_eq!(linear.ramp.stops[2].offset(), 1.0);
    assert_eq!(linear.ramp.interpolation, Interpolation::Linear);

    let center = Vec2::new(0.25, 0.75);
    let radius = Vec2::new(0.4, 0.6);
    let radial = Gradient::radial(center, radius, [RgbaF32::BLACK, RgbaF32::WHITE]);
    assert_eq!(
        radial.geometry,
        GradientGeometry::Radial(RadialGeometry {
            center,
            radius,
            spread: Spread::Pad,
        })
    );
    assert_eq!(radial.ramp.interpolation, Interpolation::Oklab);

    let conic = Gradient::conic(center, FRAC_PI_4, [RgbaF32::BLACK, RgbaF32::WHITE]);
    assert_eq!(
        conic.geometry,
        GradientGeometry::Conic(ConicGeometry {
            center,
            start_angle: FRAC_PI_4,
        })
    );
    assert_eq!(conic.ramp.interpolation, Interpolation::Oklab);
}

/// A gradient has no blend, so a lerp switches at `t = 0.5`, against a solid fill too.
#[test]
fn gradient_brush_lerp_switches_halfway() {
    let g0 = Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]);
    let g1 = Gradient::horizontal([RgbaF32::WHITE, RgbaF32::BLACK]);
    let solid = Brush::Solid(RgbaF32::WHITE);
    for (a, b) in [
        (Brush::Gradient(g0.clone()), Brush::Gradient(g1.clone())),
        (Brush::Gradient(g0), solid.clone()),
        (solid, Brush::Gradient(g1)),
    ] {
        for (t, want) in [(0.0, &a), (0.49, &a), (0.5, &b), (1.0, &b)] {
            assert_eq!(
                &Brush::lerp(&a.clone(), &b.clone(), t),
                want,
                "{a:?} → {b:?} at {t}"
            );
        }
    }
}

fn assert_spring_normalizes_to_target(mut cur: Brush, target: &Brush) {
    let mut velocity = Brush::Solid(RgbaF32::srgba(0.25, -0.5, 0.75, 1.0));
    cur.normalize_for_spring(target, &mut velocity);
    assert_eq!(cur, *target);
    assert_eq!(velocity, Brush::TRANSPARENT);
}

#[test]
fn gradient_brush_spring_normalization_is_direction_independent() {
    let solid = Brush::Solid(RgbaF32::hex(0x336699));
    let gradients: [Brush; 3] = [
        Gradient::linear(0.25, [RgbaF32::BLACK, RgbaF32::WHITE]).into(),
        Gradient::centered_radial([RgbaF32::BLACK, RgbaF32::WHITE]).into(),
        Gradient::centered_conic([RgbaF32::BLACK, RgbaF32::WHITE]).into(),
    ];
    let replacement_gradients: [Brush; 3] = [
        Gradient::linear(0.75, [RgbaF32::WHITE, RgbaF32::BLACK]).into(),
        Gradient::centered_radial([RgbaF32::WHITE, RgbaF32::BLACK]).into(),
        Gradient::centered_conic([RgbaF32::WHITE, RgbaF32::BLACK]).into(),
    ];

    for gradient in &gradients {
        assert_spring_normalizes_to_target(solid.clone(), &gradient.clone());
        assert_spring_normalizes_to_target(gradient.clone(), &solid.clone());
    }
    for source in &gradients {
        for target in &replacement_gradients {
            assert_spring_normalizes_to_target(source.clone(), &target.clone());
        }
    }
}

#[test]
fn conic_axis_packs_start_angle() {
    let g = Gradient::conic(
        Vec2::new(0.4, 0.6),
        FRAC_PI_4,
        [RgbaF32::srgb(1.0, 0.0, 0.0), RgbaF32::srgb(0.0, 0.0, 1.0)],
    );
    // The axis packs to f16 (10 mantissa bits): 0.4 is 1638.4 steps of 2^-12 → 1638, 0.6 is
    // 1228.8 of 2^-11 → 1229, π/4 is 1608.5 of 2^-11 → 1608.
    assert_eq!(
        g.axis().lanes(),
        [1638.0 / 4096.0, 1229.0 / 2048.0, 1608.0 / 2048.0, 0.0],
    );
}

/// The axis spans the unit square at every angle: the corner the direction leaves from maps to
/// stop 0 and the one it heads for to stop 1. At π the right edge is stop 0, at π/4 the far
/// corner is stop 1, not 71 % of the way.
#[test]
fn linear_axis_spans_the_unit_square_in_every_quadrant() {
    let corners = [
        Vec2::new(0.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(0.0, 1.0),
        Vec2::new(1.0, 1.0),
    ];
    // (angle, the corner at stop 0, the corner at stop 1)
    let cases: [(f32, &[usize], &[usize]); 8] = [
        (0.0, &[0, 2], &[1, 3]),
        (FRAC_PI_4, &[0], &[3]),
        (FRAC_PI_2, &[0, 1], &[2, 3]),
        (3.0 * FRAC_PI_4, &[1], &[2]),
        (PI, &[1, 3], &[0, 2]),
        (5.0 * FRAC_PI_4, &[3], &[0]),
        (3.0 * FRAC_PI_2, &[2, 3], &[0, 1]),
        (-FRAC_PI_4, &[2], &[1]),
    ];
    // f32 `sin(π)` is -8.7e-8, not 0; summed onto -1 it moves `t0` by one ulp of 1.0, and the
    // division rounds once more, so a corner on a stop's line sits up to two ulps off it.
    let off_axis = 2.0 * f32::EPSILON;
    for (angle, first, last) in cases {
        let [x, y, t0, t1] = LinearGeometry { angle }.axis_lanes();
        let t = |c: Vec2| (c.x * x + c.y * y - t0) / (t1 - t0);
        for (idx, corner) in corners.into_iter().enumerate() {
            let at = t(corner);
            assert!(
                (0.0..=1.0).contains(&at),
                "{angle}: corner {corner} at {at}"
            );
            if first.contains(&idx) {
                assert!(
                    at.abs() < off_axis,
                    "{angle}: corner {corner} is stop 0, at {at}"
                );
            }
            if last.contains(&idx) {
                assert!(
                    (at - 1.0).abs() < off_axis,
                    "{angle}: corner {corner} is stop 1, at {at}"
                );
            }
        }
    }
}

/// A large or negative start angle is wrapped into one turn before the f16 pack.
#[test]
fn conic_start_angle_wraps_before_the_pack() {
    use crate::primitives::packed::fill_axis::FillAxis;
    use std::f32::consts::TAU;

    for angle in [1000.0, -0.5, TAU + 1.0] {
        let g = Gradient::conic(Vec2::splat(0.5), angle, [RgbaF32::WHITE, RgbaF32::BLACK]);
        let wrapped = angle.rem_euclid(TAU);
        assert!((0.0..TAU).contains(&wrapped));
        assert_eq!(
            g.axis().lanes(),
            FillAxis::from_lanes([0.5, 0.5, wrapped, 0.0]).lanes(),
            "{angle}",
        );
    }
}

/// Colors spread evenly: three land at 0, ½ and 1, eight at k/7, each as the `Stop` that names
/// its offset, and an array of stops is the ramp through them. Either array is what `new` takes.
#[test]
fn a_ramp_spreads_its_colors_evenly() {
    let [a, b, c] = [RgbaF32::BLACK, RgbaF32::WHITE, RgbaF32::hex(0x3366cc)];
    let spread = ColorRamp::evenly([a, b, c]);
    assert_eq!(
        spread.stops.as_slice(),
        [Stop::new(0.0, a), Stop::new(0.5, b), Stop::new(1.0, c)]
    );
    assert_eq!(ColorRamp::from([a, b, c]), spread);
    let placed = [Stop::new(0.0, a), Stop::new(0.8, b)];
    assert_eq!(ColorRamp::from(placed), ColorRamp::new(placed));
    assert_ne!(
        ColorRamp::from(placed),
        ColorRamp::from([a, b]),
        "placement matters"
    );

    let eight: [RgbaF32; MAX_STOPS] = [a, b, c, a, b, c, a, b];
    let offsets: Vec<f32> = ColorRamp::from(eight)
        .stops
        .as_slice()
        .iter()
        .map(|stop| stop.offset())
        .collect();
    let sevenths: Vec<f32> = (0..8)
        .map(|k| Stop::new(k as f32 / 7.0, a).offset())
        .collect();
    assert_eq!(offsets, sevenths);
    assert_eq!((offsets[0], offsets[7]), (0.0, 1.0));

    assert_eq!(
        Gradient::linear(0.3, [a, b, c]).ramp,
        spread,
        "a gradient takes colors"
    );
    assert_eq!(Gradient::linear(0.3, placed).ramp, ColorRamp::new(placed));
}

/// Each shorthand is its kind's `new` at one geometry, and the two linear ones differ in it alone.
#[test]
fn each_gradient_shorthand_is_its_kinds_new() {
    let colors = [RgbaF32::BLACK, RgbaF32::WHITE];
    let half = Vec2::splat(0.5);
    assert_eq!(Gradient::horizontal(colors), Gradient::linear(0.0, colors));
    assert_eq!(
        Gradient::vertical(colors),
        Gradient::linear(FRAC_PI_2, colors)
    );
    assert_ne!(
        Gradient::horizontal(colors).geometry,
        Gradient::vertical(colors).geometry
    );
    assert_eq!(
        Gradient::centered_radial(colors),
        Gradient::radial(half, half, colors)
    );
    assert_eq!(
        Gradient::centered_conic(colors),
        Gradient::conic(half, 0.0, colors)
    );
}
