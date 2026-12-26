use super::*;
use crate::primitives::geometry::fit::Fit;

/// The corners (0, 0), (10, 0), (0, 10) under `Fit::Contain` in a 40 × 20 owner scale by
/// min(40, 20) / 10 = 2 about the centers, offset `(20, 10) − (5, 5) · 2 = (10, 0)`: (10, 0),
/// (30, 0), (10, 20). Sharp, the box is the corners' AABB. A rect of no
/// size collapses the triangle, which then paints nothing, and one of negative size reads as none
/// and does not mirror it.
#[test]
fn the_corners_fit_the_owner_where_placed() {
    let geometry = TriangleGeometry {
        corners: [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)],
        radius: 0.0,
        placement: PointPlacement {
            local_rect: None,
            fit: Fit::Contain,
        },
    };
    assert_eq!(
        geometry.place(Size::new(40.0, 20.0)),
        Some(PlacedTriangle::new(
            [
                Vec2::new(10.0, 0.0),
                Vec2::new(30.0, 0.0),
                Vec2::new(10.0, 20.0),
            ],
            0.0
        )),
    );
    assert_eq!(
        geometry
            .place(Size::new(40.0, 20.0))
            .map(|placed| placed.bbox()),
        Some(Rect::new(10.0, 0.0, 20.0, 20.0)),
    );
    assert_eq!(geometry.place(Size::new(0.0, 20.0)), None);
    for fit in [Fit::Fill, Fit::Contain] {
        let placement = PointPlacement {
            local_rect: Some(Rect::new(8.0, 0.0, -6.0, 10.0)),
            fit,
        };
        let negative = TriangleGeometry {
            placement,
            ..geometry
        };
        assert_eq!(negative.place(Size::new(40.0, 20.0)), None, "{fit:?}");
        // The 10 x 10 corners under `Fill`: x scales by 0 / 10, y by 10 / 10.
        if fit == Fit::Fill {
            let map = placement.map(Aabb::of(&geometry.corners), Size::new(40.0, 20.0));
            assert_eq!(map.scale, Vec2::new(0.0, 1.0));
        }
    }
}

/// A translation moves every corner by the offset and keeps the radius, and the box follows. The
/// 12-16-20 right triangle at (10, 0) has inradius 192 / 48 = 4 and incenter (14, 4), so a radius of
/// 1 takes the arcs' centers a quarter of the way there: (11, 1), (20, 1), (11, 13), boxed (10, 0)
/// to (21, 14), and moved by (5, −3), (15, −3) to (26, 11).
#[test]
fn a_translation_moves_the_corners_and_their_box() {
    let at = |x: f32, y: f32| {
        PlacedTriangle::new(
            [
                Vec2::new(x, y),
                Vec2::new(x + 12.0, y),
                Vec2::new(x, y + 16.0),
            ],
            1.0,
        )
    };
    let placed = at(10.0, 0.0);
    assert_eq!(placed.bbox(), Rect::new(10.0, 0.0, 11.0, 14.0));
    let moved = placed.translated(Vec2::new(5.0, -3.0));
    assert_eq!(moved, at(15.0, -3.0));
    assert_eq!((moved.radius(), moved.inradius()), (1.0, 4.0));
    assert_eq!(moved.bbox(), Rect::new(15.0, -3.0, 11.0, 14.0));
}

/// The fit gives a triangle its area: (0, 0), (43200, 1), (86400, 0), a day of seconds one unit
/// high, fills 100 x 100 as (0, 0), (50, 100), (100, 0). As given, its twice-area 86400 over the
/// square of its longest edge, 86400, is 1.2e-5, which paints nothing.
#[test]
fn a_thin_triangle_is_judged_where_it_is_placed() {
    let place = |fit| {
        TriangleGeometry {
            corners: [Vec2::ZERO, Vec2::new(43200.0, 1.0), Vec2::new(86400.0, 0.0)],
            radius: 0.0,
            placement: PointPlacement {
                local_rect: None,
                fit,
            },
        }
        .place(Size::new(100.0, 100.0))
    };
    let filled = place(Fit::Fill).unwrap();
    let want = [Vec2::ZERO, Vec2::new(50.0, 100.0), Vec2::new(100.0, 0.0)];
    for (corner, want) in filled.corners().into_iter().zip(want) {
        assert!(corner.abs_diff_eq(want, 1e-4), "{filled:?}");
    }
    assert_eq!(place(Fit::Natural), None);
}
