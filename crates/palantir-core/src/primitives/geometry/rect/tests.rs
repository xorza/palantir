use crate::internals::panic_probe;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::{self, EdgeRounding, Rect};
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use glam::Vec2;

#[test]
fn from_min_max_preserves_extents() {
    assert_eq!(
        Rect::from_min_max(Vec2::new(-4.0, 7.0), Vec2::new(11.0, 19.0)),
        Rect::new(-4.0, 7.0, 15.0, 12.0),
    );
    assert_eq!(
        Rect::from_min_max(Vec2::new(3.0, 5.0), Vec2::new(3.0, 5.0)),
        Rect::new(3.0, 5.0, 0.0, 0.0),
    );
}

/// Half the size to each side of the center: `10 − 4/2 = 8`, `20 − 6/2 = 17`.
#[test]
fn from_center_size_puts_half_to_each_side() {
    assert_eq!(
        Rect::from_center_size(Vec2::new(10.0, 20.0), Size::new(4.0, 6.0)),
        Rect::new(8.0, 17.0, 4.0, 6.0),
    );
}

#[test]
fn intersects_cases() {
    // Touching edges are not an intersection; the DamageEngine filter relies on it.
    let cases: &[(&str, Rect, Rect, bool)] = &[
        (
            "overlapping",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(5.0, 5.0, 10.0, 10.0),
            true,
        ),
        (
            "disjoint",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(20.0, 20.0, 5.0, 5.0),
            false,
        ),
        (
            "touching_edges",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(10.0, 0.0, 10.0, 10.0),
            false,
        ),
        (
            "self_with_self",
            Rect::new(2.0, 3.0, 4.0, 5.0),
            Rect::new(2.0, 3.0, 4.0, 5.0),
            true,
        ),
        (
            "zero_sized",
            Rect::new(0.0, 0.0, 0.0, 0.0),
            Rect::new(0.0, 0.0, 10.0, 10.0),
            false,
        ),
        // An empty rect inside the other shares no area, though its min lies inside.
        (
            "zero_height_inside",
            Rect::new(2.0, 3.0, 4.0, 0.0),
            Rect::new(0.0, 0.0, 10.0, 10.0),
            false,
        ),
        (
            "zero_width_inside",
            Rect::new(5.0, 2.0, 0.0, 4.0),
            Rect::new(0.0, 0.0, 10.0, 10.0),
            false,
        ),
        // f32 holds multiples of 8 at 1e8, so `1e8 + 1` rounds to 1e8 and the rect has no
        // extent, as `clamp_to` computes it.
        (
            "width_lost_to_rounding",
            Rect::new(1e8, 0.0, 1.0, 10.0),
            Rect::new(0.0, 0.0, 2e8, 10.0),
            false,
        ),
    ];
    for (label, a, b, want) in cases {
        assert_eq!(a.intersects(*b), *want, "case: {label}");
        assert_eq!(b.intersects(*a), *want, "case: {label} (swapped)");
        // `intersect` is `Some` exactly when `intersects` is true and agrees with `clamp_to`; a miss is `None`.
        assert_eq!(a.intersect(*b).is_some(), *want, "strict: {label}");
        match a.intersect(*b) {
            Some(overlap) => assert_eq!(overlap, a.clamp_to(*b), "agree: {label}"),
            None => assert!(a.clamp_to(*b).is_paint_empty(), "saturating: {label}"),
        }
    }

    // `intersect` and `intersects` read a NaN as no overlap.
    let outer = Rect::new(0.0, 0.0, 10.0, 10.0);
    for nan in [
        Rect::new(f32::NAN, 2.0, 4.0, 4.0),
        Rect::new(2.0, 2.0, f32::NAN, 4.0),
    ] {
        assert!(!nan.intersects(outer), "{nan:?}");
        assert!(!outer.intersects(nan), "{nan:?} (swapped)");
        assert_eq!(nan.intersect(outer), None, "{nan:?}");
        assert_eq!(outer.intersect(nan), None, "{nan:?} (swapped)");
    }

    // Clamping keeps the overlap's origin, so it is not symmetric.
    let inner = Rect::new(2.0, 3.0, 4.0, 5.0);
    assert_eq!(inner.clamp_to(outer), inner);
    assert_eq!(outer.clamp_to(inner), inner);

    let away = Rect::new(50.0, 50.0, 5.0, 5.0);
    let missed = outer.clamp_to(away);
    assert!(missed.is_paint_empty(), "{missed:?}");
    // `clamp_to` takes the bounds' origin and the smaller max, saturating both extents at zero.
    assert_eq!(missed, Rect::new(50.0, 50.0, 0.0, 0.0));
}

/// `intersect` answers `Some` exactly where `intersects` is true, in every build: an overlap,
/// and never a touch, an empty or negative operand, or a NaN (`f32::max` would drop one and
/// answer with the other rect whole).
#[test]
fn intersect_agrees_with_intersects() {
    let ten = Rect::new(0.0, 0.0, 10.0, 10.0);
    let cases: &[(&str, Rect, Rect, Option<Rect>)] = &[
        (
            "overlap",
            ten,
            Rect::new(5.0, 6.0, 10.0, 10.0),
            Some(Rect::new(5.0, 6.0, 5.0, 4.0)),
        ),
        (
            "inside",
            Rect::new(2.0, 3.0, 4.0, 5.0),
            ten,
            Some(Rect::new(2.0, 3.0, 4.0, 5.0)),
        ),
        ("touching edges", ten, Rect::new(10.0, 0.0, 5.0, 10.0), None),
        ("apart", ten, Rect::new(50.0, 50.0, 5.0, 5.0), None),
        ("empty operand", Rect::new(5.0, 5.0, 0.0, 4.0), ten, None),
        (
            "negative operand",
            Rect::new(8.0, 8.0, -4.0, -4.0),
            ten,
            None,
        ),
        ("nan first", Rect::NAN, ten, None),
        ("nan second", ten, Rect::NAN, None),
        (
            "nan size alone",
            Rect::new(1.0, 1.0, f32::NAN, 2.0),
            ten,
            None,
        ),
        (
            "nan origin alone",
            Rect::new(f32::NAN, 1.0, 2.0, 2.0),
            ten,
            None,
        ),
    ];
    for (label, a, b, want) in cases {
        assert_eq!(a.intersect(*b), *want, "{label}");
        assert_eq!(
            b.intersect(*a).is_some(),
            want.is_some(),
            "{label}, swapped"
        );
        assert_eq!(a.intersects(*b), want.is_some(), "{label}");
        assert_eq!(b.intersects(*a), want.is_some(), "{label}, swapped");
    }
}

/// Two corners in either order: a `max` below `min` gives a negative extent, which paints
/// nothing, in every build.
#[test]
fn from_min_max_takes_corners_in_either_order() {
    let reversed = Rect::from_min_max(Vec2::new(11.0, 19.0), Vec2::new(-4.0, 7.0));
    assert_eq!(reversed, Rect::new(11.0, 19.0, -15.0, -12.0));
    assert!(reversed.is_paint_empty());
}

/// A NaN operand to the saturating clamp is a broken contract, not a miss (`f32::max` would drop
/// it).
#[test]
fn clamp_to_refuses_a_nan_operand() {
    let finite = Rect::new(0.0, 0.0, 10.0, 10.0);
    for (rect, bounds, message) in [
        (Rect::NAN, finite, "of a rect with a NaN"),
        (finite, Rect::NAN, "into bounds with a NaN"),
    ] {
        panic_probe::assert_panics_with(message, || rect.clamp_to(bounds));
    }
}

#[test]
fn union_cases() {
    let cases: &[(&str, Rect, Rect, Rect)] = &[
        (
            "overlapping_returns_bounding_box",
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(5.0, 5.0, 10.0, 10.0),
            Rect::new(0.0, 0.0, 15.0, 15.0),
        ),
        (
            "disjoint_returns_enclosing_rect",
            Rect::new(0.0, 0.0, 5.0, 5.0),
            Rect::new(10.0, 10.0, 5.0, 5.0),
            Rect::new(0.0, 0.0, 15.0, 15.0),
        ),
        (
            "with_self_is_self",
            Rect::new(2.0, 3.0, 4.0, 5.0),
            Rect::new(2.0, 3.0, 4.0, 5.0),
            Rect::new(2.0, 3.0, 4.0, 5.0),
        ),
        (
            "commutative",
            Rect::new(1.0, 2.0, 3.0, 4.0),
            Rect::new(7.0, 8.0, 5.0, 6.0),
            Rect::new(1.0, 2.0, 11.0, 12.0),
        ),
        // Paint-empty operands are identity elements, as in `URect::union`.
        (
            "paint_empty_is_identity",
            Rect::ZERO,
            Rect::new(5000.0, 5000.0, 30.0, 30.0),
            Rect::new(5000.0, 5000.0, 30.0, 30.0),
        ),
        (
            "sub_eps_sliver_is_identity",
            Rect::new(0.0, 0.0, 0.00005, 100.0),
            Rect::new(5000.0, 5000.0, 30.0, 30.0),
            Rect::new(5000.0, 5000.0, 30.0, 30.0),
        ),
        (
            "both_empty_returns_left",
            Rect::ZERO,
            Rect::ZERO,
            Rect::ZERO,
        ),
    ];
    for (label, a, b, want) in cases {
        assert_eq!(a.union(*b), *want, "case: {label}");
        assert_eq!(b.union(*a), *want, "case: {label} (swapped)");
    }
}

/// Inset/outset spellings against hand-computed rects; an outset cannot collapse a rect, an inset clamps at zero.
#[test]
fn inflate_and_deflate_are_inverses_until_the_clamp() {
    let r = Rect::new(10.0, 20.0, 100.0, 40.0);

    assert_eq!(r.inflated(2.0), Rect::new(8.0, 18.0, 104.0, 44.0));
    assert_eq!(r.deflated(2.0), Rect::new(12.0, 22.0, 96.0, 36.0));
    assert_eq!(r.inflated(2.0).deflated(2.0), r);

    let s = Spacing::new(1.0, 2.0, 3.0, 4.0);
    assert_eq!(r.inflated_by(s), Rect::new(9.0, 18.0, 104.0, 46.0));
    assert_eq!(r.deflated_by(s), Rect::new(11.0, 22.0, 96.0, 34.0));
    assert_eq!(r.deflated_by(s).inflated_by(s), r);
    assert_eq!(r.inflated(2.5).deflated_by(Spacing::all(2.5)), r);

    // 25 px off each side of a 40 px-tall rect wants -10: the inset clamps to zero.
    let flattened = r.deflated(25.0);
    assert_eq!(flattened, Rect::new(35.0, 45.0, 50.0, 0.0));
    assert_eq!(flattened.inflated(25.0), Rect::new(10.0, 20.0, 100.0, 50.0));
}

/// Each side insets by its larger adjacent radius times `1 − 1/√2` (the 45° point on the corner arc), so the
/// occlusion prune never drops an under-quad whose corner sits in the rounded cutout.
#[test]
fn inscribed_for_corners_insets_to_the_arc_midpoint() {
    let per_radius = 1.0 - 1.0 / 2.0_f32.sqrt();
    let square = Rect::new(0.0, 0.0, 100.0, 100.0);
    let uniform = 10.0 * per_radius;
    let one = 20.0 * per_radius;
    for (label, rect, corners, inscribed) in [
        (
            "uniform 10",
            square,
            Corners::all(10.0),
            Rect::new(
                uniform,
                uniform,
                100.0 - 2.0 * uniform,
                100.0 - 2.0 * uniform,
            ),
        ),
        (
            "sharp",
            Rect::new(5.0, 10.0, 30.0, 40.0),
            Corners::ZERO,
            Rect::new(5.0, 10.0, 30.0, 40.0),
        ),
        (
            "top-left 20",
            square,
            Corners::new(20.0, 0.0, 0.0, 0.0),
            Rect::new(one, one, 100.0 - one, 100.0 - one),
        ),
    ] {
        assert_eq!(rect.inscribed_for_corners(corners), inscribed, "{label}");
    }
}

/// Logical to physical, with and without pixel snap (inputs are multiples of 1/4, so scaled edges are
/// exact). Snapped, size comes from the rounded edges: 31 × 8, not the 30.75 × 7.875 a scaled size would
/// round to; a rect thinner than half a pixel at both edges snaps to nothing.
#[test]
fn scaled_by_rounds_edges_only_when_snapping() {
    let r = Rect::new(10.25, 10.75, 20.5, 5.25);
    assert_eq!(
        r.scaled_by(1.5, EdgeRounding::Exact),
        Rect::new(15.375, 16.125, 30.75, 7.875)
    );
    assert_eq!(
        r.scaled_by(1.5, EdgeRounding::WholePixels),
        Rect::new(15.0, 16.0, 31.0, 8.0)
    );

    let sliver = Rect::new(10.125, 0.0, 0.25, 1.0);
    assert_eq!(sliver.scaled_by(1.0, EdgeRounding::Exact).size.w, 0.25);
    assert_eq!(
        sliver.scaled_by(1.0, EdgeRounding::WholePixels),
        Rect::new(10.0, 0.0, 0.0, 1.0)
    );
}

/// No local rect is the whole owner; a local one moves by the owner's origin and keeps its size.
#[test]
fn resolve_local_places_a_local_rect_on_its_owner() {
    let owner = Rect::new(10.0, 20.0, 100.0, 50.0);
    assert_eq!(owner.resolve_local(None), owner);
    assert_eq!(
        owner.resolve_local(Some(Rect::new(3.0, -4.0, 8.0, 6.0))),
        Rect::new(13.0, 16.0, 8.0, 6.0),
    );
}

/// What a turned or spun rect covers about a pivot. The spin radius takes each axis's farthest
/// corner apart: the rect `(-3, 1)`–`(-1, 4)` reaches 3 on x at its min corner and 4 on y at its
/// max, so its radius about the origin is `√(3² + 4²) = 5` though neither corner lies 5 away, and
/// its cover is the square of half-side 5 there. A quarter turn of the 16-square at the origin about
/// the origin moves its center `(8, 8)` to `(−8, 8)` and keeps its 8 reach on both axes, so it
/// covers `(−16, 0)`–`(0, 16)`, each edge within `16 · 4.4e-8 ≈ 7e-7` as the f32 `π/2` leaves
/// `cos` at `−4.4e-8`, not 0. A turn of 0 leaves the rect as it is, whatever the pivot.
#[test]
fn turned_and_spun_covers_bound_the_rect_about_its_pivot() {
    let rect = Rect::from_min_max(Vec2::new(-3.0, 1.0), Vec2::new(-1.0, 4.0));
    assert_eq!(rect.spun_radius(Vec2::ZERO), 5.0);
    assert_eq!(
        rect.spun_cover(Vec2::ZERO),
        Rect::new(-5.0, -5.0, 10.0, 10.0)
    );
    assert_eq!(rect.spun_radius(Vec2::new(-3.0, 1.0)), 13.0_f32.sqrt());

    let square = Rect::new(0.0, 0.0, 16.0, 16.0);
    let turned = square.turned_cover(Vec2::ZERO, std::f32::consts::FRAC_PI_2);
    let want = Rect::new(-16.0, 0.0, 16.0, 16.0);
    for (got, want) in [
        (turned.min.x, want.min.x),
        (turned.min.y, want.min.y),
        (turned.max().x, want.max().x),
        (turned.max().y, want.max().y),
    ] {
        assert!((got - want).abs() <= 1e-6, "{turned:?}");
    }
    let off = Rect::new(2.0, 4.0, 6.0, 2.0);
    assert_eq!(off.turned_cover(Vec2::new(1.0, 1.0), 0.0), off);
}

/// Each pixel counts once: two 10² squares sharing 5² are 175, one inside another 100, apart 200,
/// touching at an edge 200, and three across one strip, 10 × 10 twice 5 px apart and a third inside
/// their overlap, 150; none is 0.
#[test]
fn union_area_counts_each_pixel_once() {
    let area = |rects: &[Rect]| {
        let mut edges = vec![0.0; 2 * rects.len()];
        let mut spans = vec![(0.0, 0.0); rects.len()];
        rect::union_area(rects, &mut edges, &mut spans)
    };
    let a = Rect::new(0.0, 0.0, 10.0, 10.0);
    assert_eq!(area(&[]), 0.0);
    assert_eq!(area(&[a]), 100.0);
    assert_eq!(area(&[a, Rect::new(5.0, 5.0, 10.0, 10.0)]), 175.0);
    assert_eq!(area(&[a, Rect::new(2.0, 2.0, 3.0, 3.0)]), 100.0);
    assert_eq!(area(&[a, Rect::new(20.0, 0.0, 10.0, 10.0)]), 200.0);
    assert_eq!(area(&[a, Rect::new(10.0, 0.0, 10.0, 10.0)]), 200.0);
    assert_eq!(
        area(&[
            a,
            Rect::new(5.0, 0.0, 10.0, 10.0),
            Rect::new(6.0, 2.0, 3.0, 3.0),
        ]),
        150.0
    );
}
