//! [`TriangleGeometry`]: a triangle record's corners, which fit its owner where it is drawn.

use crate::common::hash::Hasher;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::rect::aabb::Aabb;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::nan::NanCheck;
use crate::shape::geometry::point_placement::PointPlacement;
use glam::Vec2;

/// A triangle's corners, logical px in its placement's rect, and the radius that rounds them; the
/// radius does not scale with the fit, as a stroke's width does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TriangleGeometry {
    pub(crate) corners: [Vec2; 3],
    pub(crate) radius: f32,
    pub(crate) placement: PointPlacement,
}

/// A triangle placed in its owner, owner-local: its sharp corners, and the radius that rounds them,
/// at most the inradius, where the shape is the incircle.
///
/// The corners and the radius stay apart, as the shape template rounds a sharp polygon. Refused: the
/// corners moved in by the radius, whose dilation is the shape and which meet at the incenter at the
/// full radius, so the polygon's edges are lost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedTriangle {
    corners: [Vec2; 3],
    radius: f32,
    /// Kept beside the corners, as the composer reads it for each triangle of each frame.
    inradius: f32,
}

impl PlacedTriangle {
    /// The sharp triangle at `corners`, which span some area, rounded by `radius`, held to
    /// `0..=inradius`.
    pub(crate) fn new(corners: [Vec2; 3], radius: f32) -> Self {
        let [a, b, c] = corners;
        let inradius = (b - a).perp_dot(c - a).abs() / perimeter(side_lengths(corners));
        debug_assert!(inradius > 0.0, "a triangle with no area: {corners:?}");
        Self {
            corners,
            radius: radius.max(0.0).min(inradius),
            inradius,
        }
    }

    pub(crate) const fn corners(&self) -> [Vec2; 3] {
        self.corners
    }

    pub(crate) const fn radius(&self) -> f32 {
        self.radius
    }

    pub(crate) const fn inradius(&self) -> f32 {
        self.inradius
    }

    /// The rounded shape's box: the bounds of the arcs' centers, grown by the radius. The AA fringe
    /// is added later in `cascade::paint_rect`, since it is half a physical pixel and this box is
    /// logical.
    ///
    /// Each edge moves in by the radius to pass through the centers. Every edge line lies one
    /// inradius from the incenter, so the move is the homothety about the incenter of ratio
    /// `1 - radius / inradius`, the inset Inigo Quilez's rounded box takes before it subtracts the
    /// radius (<https://iquilezles.org/articles/distfunctions2d/>).
    pub(crate) fn bbox(&self) -> Rect {
        let sides = side_lengths(self.corners);
        let [a, b, c] = self.corners;
        let incenter = (a * sides[0] + b * sides[1] + c * sides[2]) / perimeter(sides);
        // `v + (incenter - v) * t` rather than a lerp from the incenter: at no radius it returns
        // each corner bit for bit.
        let t = self.radius / self.inradius;
        let centers = self.corners.map(|v| v + (incenter - v) * t);
        Aabb::of(&centers).inflated(self.radius)
    }

    pub(crate) fn translated(self, by: Vec2) -> Self {
        Self {
            corners: self.corners.map(|q| q + by),
            ..self
        }
    }
}

/// The length of the side across from each corner.
fn side_lengths([a, b, c]: [Vec2; 3]) -> [f32; 3] {
    [b.distance(c), c.distance(a), a.distance(b)]
}

fn perimeter([a, b, c]: [f32; 3]) -> f32 {
    a + b + c
}

impl TriangleGeometry {
    /// The triangle in an owner of `owner_size`; `None` where its fitted area paints nothing, as
    /// in a rect of no size.
    pub(crate) fn place(self, owner_size: Size) -> Option<PlacedTriangle> {
        let map = self.placement.map(Aabb::of(&self.corners), owner_size);
        let corners = self.corners.map(|p| map.apply(p));
        if area_is_paint_empty(corners) {
            return None;
        }
        Some(PlacedTriangle::new(corners, self.radius))
    }

    /// Whether the corners lie on one line exactly, which no fit takes them off.
    pub(crate) fn is_collinear(self) -> bool {
        let [a, b, c] = self.corners;
        (b - a).perp_dot(c - a) == 0.0
    }

    pub(crate) fn hash_into(self, h: &mut Hasher) {
        for corner in self.corners {
            corner.hash_eq(h);
        }
        self.radius.hash_visual(h);
        self.placement.hash_into(h);
    }
}

/// Whether the placed triangle `corners` paints nothing: twice its area over its longest edge squared, a
/// measure no uniform scale moves, rounds to none. Rounding stays inside the triangle.
fn area_is_paint_empty([a, b, c]: [Vec2; 3]) -> bool {
    let ab = b - a;
    let ac = c - a;
    let bc = c - b;
    let max_edge_length_squared = ab
        .length_squared()
        .max(ac.length_squared())
        .max(bc.length_squared());
    is_invisible(ab.perp_dot(ac).abs() / max_edge_length_squared)
}

/// `radius` is checked apart, as the clamp to the inradius, an `f32::min`, launders a NaN.
impl NanCheck for TriangleGeometry {
    fn has_nan(&self) -> bool {
        self.corners.iter().any(|corner| corner.is_nan())
            || self.radius.is_nan()
            || self.placement.has_nan()
    }
}

#[cfg(test)]
mod tests;
