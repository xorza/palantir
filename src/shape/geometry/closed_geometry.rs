//! [`ClosedGeometry`]: the closed shape a record covers, a box or a triangle, which places where
//! it is drawn ([`PlacedClosed`]).

use crate::common::hash::Hasher;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::shadow::{Shadow, ShadowKind};
use crate::shape::geometry::box_geometry::{BoxGeometry, PlacedBox};
use crate::shape::geometry::triangle_geometry::{PlacedTriangle, TriangleGeometry};
use std::hash::Hasher as _;

/// The closed shape a paint covers, owner-relative. An image or an effect fits the shape's rect:
/// a box's own, or a triangle's covering rect.
///
/// One enum per family over a struct per kind that owns its math, as `std`'s `IpAddr` wraps
/// `Ipv4Addr` and `Ipv6Addr`; [`StrokeGeometry`] is the strokes'. Refused: the variants inline,
/// which turns each kind's methods into enum matches; one geometry enum for every family, whose
/// pairs with paints no family draws would be representable.
///
/// [`StrokeGeometry`]: crate::shape::geometry::stroke_geometry::StrokeGeometry
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ClosedGeometry {
    Box(BoxGeometry),
    Triangle(TriangleGeometry),
}

/// A [`ClosedGeometry`] placed in its owner, in the owner's logical frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PlacedClosed {
    Box(PlacedBox),
    Triangle(PlacedTriangle),
}

impl PlacedClosed {
    /// Whether it covers no texel: a box of no extent. Never a triangle, as its record and its
    /// placement drop one of no area.
    #[inline]
    pub(crate) const fn is_paint_empty(self) -> bool {
        match self {
            Self::Box(placed) => placed.rect.is_paint_empty(),
            Self::Triangle(_) => false,
        }
    }
}

impl ClosedGeometry {
    /// The geometry placed in an owner at `owner_rect`; `None` for a triangle whose fitted area
    /// paints nothing.
    pub(crate) fn place(self, owner_rect: Rect) -> Option<PlacedClosed> {
        match self {
            Self::Box(geometry) => Some(PlacedClosed::Box(
                geometry.place(owner_rect.size).translated(owner_rect.min),
            )),
            Self::Triangle(geometry) => geometry
                .place(owner_rect.size)
                .map(|placed| PlacedClosed::Triangle(placed.translated(owner_rect.min))),
        }
    }

    /// The shape's owner-local covering rect: a box's rect, a circle's square, the bounds of a
    /// rounded triangle; [`Rect::ZERO`] for a triangle that places nothing.
    pub(crate) fn local_bounds(self, owner_size: Size) -> Rect {
        match self {
            Self::Box(geometry) => geometry.place(owner_size).rect,
            Self::Triangle(geometry) => geometry
                .place(owner_size)
                .map_or(Rect::ZERO, |placed| placed.bbox()),
        }
    }

    /// Whether the shape paints nothing wherever it is placed: a box's own rect of no size, or a
    /// triangle of no area at all, which no fit gives one. A thin triangle a fit may widen is left
    /// to [`Self::place`].
    pub(crate) fn is_paint_empty(self) -> bool {
        match self {
            Self::Box(geometry) => geometry.local_rect.is_some_and(Rect::is_paint_empty),
            Self::Triangle(geometry) => geometry.is_collinear(),
        }
    }

    /// Whether a box of no size casts `shadow`, as in CSS: a drop shadow's spread grows the box it
    /// falls from, and blur alone has nothing to blur.
    pub(crate) fn casts(self, shadow: &Shadow) -> bool {
        let Self::Box(BoxGeometry {
            local_rect: Some(rect),
            ..
        }) = self
        else {
            return false;
        };
        let sized = rect.size.w >= 0.0 && rect.size.h >= 0.0;
        sized && shadow.kind == ShadowKind::Drop && shadow.spread > 0.0 && !shadow.is_noop()
    }

    pub(crate) fn hash_into(self, h: &mut Hasher) {
        match self {
            Self::Box(geometry) => {
                h.write_u8(0);
                geometry.hash_into(h);
            }
            Self::Triangle(geometry) => {
                h.write_u8(1);
                geometry.hash_into(h);
            }
        }
    }
}

impl NanCheck for ClosedGeometry {
    fn has_nan(&self) -> bool {
        match self {
            Self::Box(geometry) => geometry.has_nan(),
            Self::Triangle(geometry) => geometry.has_nan(),
        }
    }
}

impl PlacedClosed {
    /// The shape's covering rect, which its gradient, image and effect span.
    pub(crate) fn bounds(self) -> Rect {
        match self {
            Self::Box(placed) => placed.rect,
            Self::Triangle(placed) => placed.bbox(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::geometry::rect::Rect;
    use crate::shape::geometry::box_geometry::{BoxGeometry, BoxOutline, PlacedBox};
    use crate::shape::geometry::closed_geometry::{ClosedGeometry, PlacedClosed};
    use crate::shape::geometry::point_placement::PointPlacement;
    use crate::shape::geometry::triangle_geometry::{PlacedTriangle, TriangleGeometry};
    use glam::Vec2;

    /// A placed shape moves by the owner's position: a rect of its own at (3, 4) in an owner at
    /// (100, 200) lies at (103, 204); a circle in the owner's 8 × 4 rect at (10.5, 20.25) is the
    /// 4 × 4 square centered in it, (12.5, 20.25), rounded by 2; a sharp triangle's corners move
    /// by (100, 200), and one of no area places nothing.
    #[test]
    fn a_placed_shape_moves_by_its_owner() {
        let rect = ClosedGeometry::Box(BoxGeometry {
            local_rect: Some(Rect::new(3.0, 4.0, 10.0, 6.0)),
            outline: BoxOutline::Rect(Corners::all(2.0)),
        });
        assert_eq!(
            rect.place(Rect::new(100.0, 200.0, 50.0, 50.0)),
            Some(PlacedClosed::Box(PlacedBox {
                rect: Rect::new(103.0, 204.0, 10.0, 6.0),
                corners: Corners::all(2.0),
            }))
        );
        let circle = ClosedGeometry::Box(BoxGeometry {
            local_rect: None,
            outline: BoxOutline::Circle,
        });
        assert_eq!(
            circle.place(Rect::new(10.5, 20.25, 8.0, 4.0)),
            Some(PlacedClosed::Box(PlacedBox {
                rect: Rect::new(12.5, 20.25, 4.0, 4.0),
                corners: Corners::all(2.0),
            }))
        );
        let corners = [Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(0.0, 4.0)];
        let triangle = |corners| {
            ClosedGeometry::Triangle(TriangleGeometry {
                corners,
                radius: 0.0,
                placement: PointPlacement::NATURAL,
            })
        };
        assert_eq!(
            triangle(corners).place(Rect::new(100.0, 200.0, 50.0, 50.0)),
            Some(PlacedClosed::Triangle(PlacedTriangle::new(
                [
                    Vec2::new(100.0, 200.0),
                    Vec2::new(104.0, 200.0),
                    Vec2::new(100.0, 204.0),
                ],
                0.0
            )))
        );
        let flat = [Vec2::ZERO, Vec2::X, Vec2::new(2.0, 0.0)];
        assert_eq!(
            triangle(flat).place(Rect::new(100.0, 200.0, 50.0, 50.0)),
            None
        );
    }
}
