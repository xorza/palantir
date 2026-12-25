use super::*;
use crate::primitives::geometry::fit::Fit;

/// The corners (0, 0), (10, 0), (0, 10) under `Fit::Contain` in a 40 × 20 owner scale by
/// min(40, 20) / 10 = 2 about the centers, offset `(20, 10) − (5, 5) · 2 = (10, 0)`: (10, 0),
/// (30, 0), (10, 20). Sharp, the centers are the corners and the box is their AABB. A rect of no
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
        Some(PlacedTriangle {
            centers: [
                Vec2::new(10.0, 0.0),
                Vec2::new(30.0, 0.0),
                Vec2::new(10.0, 20.0),
            ],
            radius: 0.0,
        }),
    );
    assert_eq!(
        geometry
            .place(Size::new(40.0, 20.0))
            .map(PlacedTriangle::bbox),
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

/// A translation moves every center by the offset and keeps the radius, and the box follows: the
/// centers (10, 0), (30, 0), (10, 20) of radius 2 moved by (5, −3) are (15, −3), (35, −3),
/// (15, 17), boxed (13, −5) to (37, 19).
#[test]
fn a_translation_moves_the_centers_and_their_box() {
    let placed = PlacedTriangle {
        centers: [
            Vec2::new(10.0, 0.0),
            Vec2::new(30.0, 0.0),
            Vec2::new(10.0, 20.0),
        ],
        radius: 2.0,
    }
    .translated(Vec2::new(5.0, -3.0));
    assert_eq!(
        placed,
        PlacedTriangle {
            centers: [
                Vec2::new(15.0, -3.0),
                Vec2::new(35.0, -3.0),
                Vec2::new(15.0, 17.0),
            ],
            radius: 2.0,
        }
    );
    assert_eq!(placed.bbox(), Rect::new(13.0, -5.0, 24.0, 24.0));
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
    for (corner, want) in filled.centers.into_iter().zip(want) {
        assert!(corner.abs_diff_eq(want, 1e-4), "{filled:?}");
    }
    assert_eq!(place(Fit::Natural), None);
}
