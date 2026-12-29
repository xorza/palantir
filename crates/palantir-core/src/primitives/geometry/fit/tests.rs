use super::*;
use crate::primitives::paint::image::image_placement::ImagePlacement;

/// The extent (10, 20)–(30, 30), 20 × 10 about (20, 25), into the rect (0, 0)–(100, 100) about
/// (50, 50): `Fill` scales by (100 / 20, 100 / 10) = (5, 10), offset `(0, 0) − (10, 20) · scale`
/// so the ends meet; `Contain` by min = 5 and `Cover` by max = 10, each offset
/// `(50, 50) − (20, 25) · scale`; `Natural` moves it to the rect's corner.
#[test]
fn each_fit_maps_the_extent_by_hand() {
    let extent = Rect::new(10.0, 20.0, 20.0, 10.0);
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    let corners = |fit: Fit| {
        let map = fit.map(extent, rect);
        [
            map.apply(Vec2::new(10.0, 20.0)),
            map.apply(Vec2::new(30.0, 30.0)),
        ]
    };
    assert_eq!(
        corners(Fit::Natural),
        [Vec2::new(10.0, 20.0), Vec2::new(30.0, 30.0)]
    );
    assert_eq!(
        corners(Fit::Fill),
        [Vec2::new(0.0, 0.0), Vec2::new(100.0, 100.0)]
    );
    assert_eq!(
        corners(Fit::Contain),
        [Vec2::new(0.0, 25.0), Vec2::new(100.0, 75.0)]
    );
    assert_eq!(
        corners(Fit::Cover),
        [Vec2::new(-50.0, 0.0), Vec2::new(150.0, 100.0)]
    );
    assert_eq!(
        Fit::Natural.map(extent, Rect::new(4.0, 6.0, 1.0, 1.0)),
        FitMap {
            offset: Vec2::new(4.0, 6.0),
            scale: Vec2::ONE,
        },
        "`Natural` takes the rect's corner alone",
    );
}

/// An axis of no extent takes no part in the scale and centers: the line (0, 5)–(20, 5) into
/// (0, 0)–(40, 10) scales by 40 / 20 = 2 and keeps y = 5, the rect's middle, under every fit but
/// `Natural`. A point takes scale 1 and lands on the rect's center.
#[test]
fn an_axis_of_no_extent_centers() {
    let line = Rect::new(0.0, 5.0, 20.0, 0.0);
    let rect = Rect::new(0.0, 0.0, 40.0, 10.0);
    for fit in [Fit::Fill, Fit::Contain, Fit::Cover] {
        let map = fit.map(line, rect);
        assert_eq!(map.scale.x, 2.0, "{fit:?}");
        assert_eq!(
            [
                map.apply(Vec2::new(0.0, 5.0)),
                map.apply(Vec2::new(20.0, 5.0))
            ],
            [Vec2::new(0.0, 5.0), Vec2::new(40.0, 5.0)],
            "{fit:?}"
        );
    }
    assert_eq!(Fit::Fill.map(line, rect).scale.y, 1.0);
    let point = Rect::new(3.0, 3.0, 0.0, 0.0);
    let map = Fit::Cover.map(point, Rect::new(0.0, 0.0, 10.0, 20.0));
    assert_eq!(map.scale, Vec2::ONE);
    assert_eq!(map.apply(Vec2::splat(3.0)), Vec2::new(5.0, 10.0));
}

/// `Cover` drops an axis so thin that its ratio carries the other past the finite: 100 / 1e-36 is
/// 1e38, and 20 · 1e38 is none, so the extent 10 wide scales by 100 / 10 and centers, x from
/// 10 · 10 - 100 = 0 and y at 50. One of 1e-30 keeps its ratio of 1e32.
#[test]
fn cover_keeps_a_thin_extent_finite() {
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    assert_eq!(
        Fit::Cover.map(Rect::new(10.0, 0.0, 10.0, 1e-36), rect),
        FitMap {
            offset: Vec2::new(-100.0, 50.0),
            scale: Vec2::splat(10.0),
        }
    );
    let thin = Fit::Cover.map(Rect::new(10.0, 0.0, 10.0, 1e-30), rect);
    assert_eq!(thin.scale, Vec2::splat(100.0 / 1e-30));
}

/// Artwork 24 × 12 in the rect (10, 20) 100 × 100: `Contain` scales by 100 / 24 to 100 × 50,
/// centered 25 down; `Fill` takes the rect; `Natural` keeps 24 × 12 centered, its corner at
/// `(60 − 12, 70 − 6)`; `Cover` scales by 100 / 12 to 200 × 100, centered 50 left. A degenerate
/// artwork centers. An image under each fit but `Cover`, which crops by UV, lands on the same
/// rect, so one name places alike.
#[test]
fn artwork_places_by_hand() {
    let rect = Rect::new(10.0, 20.0, 100.0, 100.0);
    let art = Size::new(24.0, 12.0);
    assert_eq!(
        place_artwork(Fit::Contain, rect, art),
        Rect::new(10.0, 45.0, 100.0, 50.0)
    );
    assert_eq!(place_artwork(Fit::Fill, rect, art), rect);
    assert_eq!(
        place_artwork(Fit::Natural, rect, art),
        Rect::new(48.0, 64.0, 24.0, 12.0)
    );
    for fit in [Fit::Natural, Fit::Fill, Fit::Contain] {
        assert_eq!(
            ImagePlacement::Fit(fit).resolve(rect, art).rect,
            place_artwork(fit, rect, art),
            "{fit:?}"
        );
    }
    let cover = place_artwork(Fit::Cover, rect, art);
    assert!(
        cover.min.abs_diff_eq(Vec2::new(-40.0, 20.0), 1e-4),
        "{cover:?}"
    );
    assert!((cover.size.w - 200.0).abs() < 1e-4, "{cover:?}");
    assert_eq!(cover.size.h, 100.0);
    assert_eq!(
        place_artwork(Fit::Contain, rect, Size::ZERO),
        Rect::new(60.0, 70.0, 0.0, 0.0)
    );
}

/// An extent of any size fills: (2, 5e-5) takes the whole 100 x 100 rect. One no wider than the
/// rounding of its coordinates is none: 1000 + 2 steps of 6.1e-5 spans 1.2e-4, under
/// `4 · 1.2e-7 · 1000 = 4.8e-4`, so it centers at 50; 16 steps, 9.8e-4, fill. So does one whose
/// ratio overflows: 100 / 1e-38 is past the largest `f32`.
#[test]
fn an_axis_is_flat_by_its_own_rounding() {
    let rect = Rect::new(0.0, 0.0, 100.0, 100.0);
    let map = Fit::Fill.map(Rect::new(0.0, 0.0, 2.0, 5e-5), rect);
    let end = map.apply(Vec2::new(2.0, 5e-5));
    assert!(end.abs_diff_eq(Vec2::splat(100.0), 1e-4), "{end:?}");
    let step = 1000.0 * f32::EPSILON / 2.0;
    let far = |steps: f32| Fit::Fill.map(Rect::new(0.0, 1000.0, 2.0, steps * step), rect);
    let flat = far(2.0);
    assert_eq!(flat.scale, Vec2::new(50.0, 1.0));
    assert_eq!(flat.apply(Vec2::new(0.0, 1000.0 + step)).y, 50.0);
    assert_eq!(far(16.0).scale.y, 100.0 / (16.0 * step));
    let tiny = Fit::Fill.map(Rect::new(0.0, 0.0, 2.0, 1e-38), rect);
    assert_eq!(tiny.scale, Vec2::new(50.0, 1.0));
    assert_eq!(tiny.apply(Vec2::ZERO), Vec2::new(0.0, 50.0));
}
