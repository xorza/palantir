use super::*;
use crate::primitives::geometry::corners::{self, Corners};
use crate::primitives::math::domain::suite_internals::assert_close;
use crate::shape::geometry::box_geometry::PlacedBox;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const OWNER: Size = Size::new(40.0, 20.0);

fn arc(local_rect: Option<Rect>, sweep: f32) -> ArcGeometry {
    ArcGeometry {
        local_rect,
        start_angle: 0.0,
        extent: ArcExtent::Sweep(sweep),
    }
}

/// The circle is the largest one centered in the rect: the owner's 40×20 gives center (20, 10)
/// and radius 20 / 2 = 10; a rect of its own, 10×30 at (10, 0), gives (15, 15) and 10 / 2 = 5.
#[test]
fn the_circle_is_the_largest_centered_in_the_rect() {
    assert_eq!(
        arc(None, PI).place(OWNER, LineCap::Butt, 2.0),
        PlacedStroke::Curve(CurveBasis::Arc(CircularArc {
            center: Vec2::new(20.0, 10.0),
            radius: 10.0,
            start_angle: 0.0,
            extent: ArcExtent::Sweep(PI),
        })),
    );
    assert_eq!(
        arc(Some(Rect::new(10.0, 0.0, 10.0, 30.0)), PI).place(OWNER, LineCap::Butt, 2.0),
        PlacedStroke::Curve(CurveBasis::Arc(CircularArc {
            center: Vec2::new(15.0, 15.0),
            radius: 5.0,
            start_angle: 0.0,
            extent: ArcExtent::Sweep(PI),
        })),
    );
}

/// No sweep puts the dot at the start, center + radius × (cos 0, sin 0) = (30, 10), the width 4
/// across: (28, 8) to (32, 12). The cap picks its outline, and a butt cap has no extent.
#[test]
fn an_arc_of_no_sweep_paints_its_cap() {
    let dot = |cap| arc(None, 0.0).place(OWNER, cap, 4.0);
    assert_eq!(
        dot(LineCap::Round),
        PlacedStroke::Dot(PlacedBox {
            rect: Rect::new(28.0, 8.0, 4.0, 4.0),
            corners: corners::saturating([2.0; 4]),
        }),
    );
    assert_eq!(
        dot(LineCap::Square),
        PlacedStroke::Dot(PlacedBox {
            rect: Rect::new(28.0, 8.0, 4.0, 4.0),
            corners: Corners::ZERO,
        }),
    );
    assert_eq!(dot(LineCap::Butt), PlacedStroke::Nothing);
}

/// A rect with no height has no radius, so the dot sits on its center, (0 + 40 / 2, 0) = (20, 0),
/// whatever the sweep.
#[test]
fn an_arc_of_no_radius_paints_its_cap_at_the_center() {
    assert_eq!(
        arc(Some(Rect::new(0.0, 0.0, 40.0, 0.0)), PI).place(OWNER, LineCap::Square, 2.0),
        PlacedStroke::Dot(PlacedBox {
            rect: Rect::new(19.0, -1.0, 2.0, 2.0),
            corners: Corners::ZERO,
        }),
    );
}

/// A start angle many turns round draws the arc a turn would: 1e9 rad is 0.5774 rad past a whole
/// turn, so in 200 × 200 a quarter from it runs from 100 + 100 (cos, sin) = (183.79, 154.58) over
/// the bottom to (45.42, 183.79), and a whole turn from it fills the box.
#[test]
fn a_huge_start_angle_keeps_its_sweep() {
    let bounds = |start_angle, sweep| {
        let arc = ArcGeometry {
            local_rect: None,
            start_angle,
            extent: ArcExtent::Sweep(sweep),
        };
        match arc.place(Size::new(200.0, 200.0), LineCap::Butt, 2.0) {
            PlacedStroke::Curve(CurveBasis::Arc(arc)) => arc.bbox(),
            other => panic!("{other:?} is no arc"),
        }
    };
    let quarter = bounds(1e9, FRAC_PI_2);
    let turned = "an f32 angle within one turn is 2.4e-7 off, 2.4e-5 px on a radius of 100";
    for (got, want) in [
        (quarter.min.x, 45.416),
        (quarter.min.y, 154.584),
        (quarter.max().x, 183.789),
        (quarter.max().y, 200.0),
    ] {
        assert_close(got, want, 1e-3, turned);
    }
    for start in [1000.0, -1000.0, 1e9, -1e9, 1e30, -1e30] {
        assert_eq!(
            bounds(start, TAU),
            Rect::new(0.0, 0.0, 200.0, 200.0),
            "{start}"
        );
    }
}
