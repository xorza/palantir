use crate::common::content_hash::ContentHash;
use crate::internals::panic_probe;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::{self, TranslateScale};
use crate::primitives::math::domain;
use crate::primitives::math::domain::EPS;
use glam::Vec2;

/// A transform is the identity when its scale is 1 and its translation is within `EPS` of none, as
/// `-0.0` and a lerp's drift are; a scale half an `EPS` off 1 is none.
#[test]
fn is_identity_within_eps() {
    let cases = [
        ("IDENTITY", TranslateScale::IDENTITY, true),
        ("new zero, 1", TranslateScale::new(Vec2::ZERO, 1.0), true),
        (
            "negative zero",
            TranslateScale::new(Vec2::new(-0.0, -0.0), 1.0),
            true,
        ),
        (
            "half-EPS drift",
            TranslateScale::from_translation(Vec2::splat(EPS * 0.5)),
            true,
        ),
        (
            "half-EPS scale",
            TranslateScale::from_scale(1.0 + EPS * 0.5),
            false,
        ),
        (
            "one pixel",
            TranslateScale::from_translation(Vec2::new(1.0, 0.0)),
            false,
        ),
        ("scale 1.5", TranslateScale::from_scale(1.5), false),
    ];
    for (label, t, identity) in cases {
        assert_eq!(t.is_identity(), identity, "{label}");
    }
}

/// The door a caller builds a transform at, screened in every build, and each constructor panics
/// at the caller's line.
#[test]
fn construction_rejects_non_finite_translation_and_non_positive_or_non_finite_scale() {
    let invalid_translations = [
        Vec2::new(f32::NAN, 0.0),
        Vec2::new(f32::INFINITY, 0.0),
        Vec2::new(f32::NEG_INFINITY, 0.0),
        Vec2::new(0.0, f32::NAN),
        Vec2::new(0.0, f32::INFINITY),
        Vec2::new(0.0, f32::NEG_INFINITY),
    ];
    for translation in invalid_translations {
        panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
            TranslateScale::new(translation, 1.0)
        });
    }

    for scale in [0.0, -0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        panic_probe::assert_panics_with(domain::POSITIVE_RULE, || {
            TranslateScale::new(Vec2::ZERO, scale)
        });
    }

    let offset: [(u32, fn()); 2] = [
        (line!(), || _ = TranslateScale::new(Vec2::NAN, 1.0)),
        (line!(), || _ = TranslateScale::from_translation(Vec2::NAN)),
    ];
    let positive: [(u32, fn()); 1] = [(line!(), || _ = TranslateScale::from_scale(0.0))];
    for (fragment, cases) in [
        (domain::OFFSET_RULE, &offset[..]),
        (domain::POSITIVE_RULE, &positive[..]),
    ] {
        for &(line, construct) in cases {
            let site = panic_probe::panic_site(fragment, construct);
            assert_eq!(site, format!("{}:{line}", file!()), "{fragment}");
        }
    }
}

/// What a derived transform overflows or underflows saturates. The pivot of a scale of 1e37 at
/// 100 is `100 · (1 − 1e37) = −1e39`, past the largest `f32`, 3.4e38.
#[test]
fn derived_transforms_saturate() {
    let huge = TranslateScale::from_scale(1e37).anchored_at(Vec2::splat(100.0));
    assert_eq!(huge.translation(), Vec2::splat(-f32::MAX));
    assert_eq!(huge.scale(), 1e37);
    let rect = TranslateScale::from_scale(1e37).apply_rect(Rect::new(100.0, -100.0, 1.0, 2.0));
    assert_eq!(rect, Rect::new(f32::MAX, -f32::MAX, 1e37, 2e37));
    let largest = TranslateScale::from_scale(f32::MAX);
    assert_eq!(
        largest.compose(TranslateScale::from_scale(2.0)).scale(),
        f32::MAX
    );
    let least = TranslateScale::from_scale(f32::MIN_POSITIVE);
    assert_eq!(
        least.compose(TranslateScale::from_scale(0.5)).scale(),
        f32::MIN_POSITIVE
    );
    let far = TranslateScale::from_translation(Vec2::new(f32::MAX, -f32::MAX));
    assert_eq!(far.compose(far), far);
}

/// `composed` maps `p` to `8p + (17, 27)`, so `inverse_point` takes `(33, 51)` back to `(2, 3)`
/// and `(1, -5)` to `((1 - 17) / 8, (-5 - 27) / 8) = (-2, -4)`. In units 1.5 times as large it maps
/// `p` to `8p + (25.5, 40.5)`: `(2, 3) · 1.5 = (3, 4.5)` lands on `(33, 51) · 1.5 = (49.5, 76.5)`.
#[test]
fn composition_rect_application_and_inverses_agree_exactly() {
    let parent = TranslateScale::new(Vec2::new(3.0, 5.0), 2.0);
    let child = TranslateScale::new(Vec2::new(7.0, 11.0), 4.0);
    let composed = parent.compose(child);

    assert_eq!(composed.translation(), Vec2::new(17.0, 27.0));
    assert_eq!(composed.scale(), 8.0);
    let point = Vec2::new(2.0, 3.0);
    assert_eq!(composed.apply_point(point), Vec2::new(33.0, 51.0));
    assert_eq!(
        composed.apply_point(point),
        parent.apply_point(child.apply_point(point))
    );
    assert_eq!(composed.inverse_point(Vec2::new(33.0, 51.0)), point);
    assert_eq!(
        composed.inverse_point(Vec2::new(1.0, -5.0)),
        Vec2::new(-2.0, -4.0)
    );
    assert_eq!(
        composed.apply_rect(Rect::new(-2.0, 3.0, 4.0, 5.0)),
        Rect::new(1.0, 51.0, 32.0, 40.0)
    );
    assert_eq!(
        composed.inverse_vector(Vec2::new(24.0, -40.0)),
        Vec2::new(3.0, -5.0)
    );
    // A vector scales and does not translate, where the point it starts from would.
    assert_eq!(
        composed.apply_vector(Vec2::new(3.0, -5.0)),
        Vec2::new(24.0, -40.0)
    );
    assert_ne!(
        composed.apply_vector(Vec2::new(3.0, -5.0)),
        composed.apply_point(Vec2::new(3.0, -5.0))
    );
    let physical = translate_scale::in_units_of(composed, 1.5);
    assert_eq!(physical.translation(), Vec2::new(25.5, 40.5));
    assert_eq!(physical.scale(), 8.0);
    assert_eq!(physical.apply_point(point * 1.5), Vec2::new(49.5, 76.5));
}

/// A move and a scale each hash as their own, and apart from the default a row under no transform
/// takes, a scale 4e-5 off another among them.
#[test]
fn each_transform_paints_by_a_hash_of_its_own() {
    let transforms = [
        TranslateScale::from_translation(Vec2::new(5.0, 0.0)),
        TranslateScale::from_translation(Vec2::new(0.0, 5.0)),
        TranslateScale::new(Vec2::ZERO, 1.5),
        TranslateScale::new(Vec2::ZERO, 1.00004),
        TranslateScale::new(Vec2::ZERO, 1.00008),
    ];
    let mut hashes = vec![ContentHash::default()];
    for transform in transforms {
        let hash = transform.paint_hash();
        assert!(!hashes.contains(&hash), "{transform:?}");
        hashes.push(hash);
    }
}
