//! [`TriangleShape`]: a triangle with rounded corners; lowers to a `ShapeRecord::Closed` triangle.

use glam::Vec2;

use crate::primitives::effect::effect_kind::{ColorRead, ErasedRead};
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::math::domain;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::material_paint::MaterialPaint;
use crate::primitives::paint::paint::Paint;
use crate::shape::PaintedBy;
use crate::shape::closed_shape::ClosedShape;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::point_placement::PointPlacement;
use crate::shape::geometry::triangle_geometry::TriangleGeometry;

/// A triangle with optional uniform corner rounding, its corners in logical px from its rect's
/// top-left. The rect is the owner's arranged rect or [`Self::at`]; [`Self::fit`] fits the corners
/// into it. Painted by a [`Paint`], a [`MaterialPaint`], an [`ImagePaint`](crate::ImagePaint) or an
/// [`EffectPaint`](crate::EffectPaint) ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)); a gradient spans
/// the rounded triangle's bounding box, as SVG's `objectBoundingBox` does.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct TriangleShape {
    pub(crate) geometry: TriangleGeometry,
}

impl TriangleShape {
    pub(super) const fn new(a: Vec2, b: Vec2, c: Vec2) -> Self {
        Self {
            geometry: TriangleGeometry {
                corners: [a, b, c],
                radius: 0.0,
                placement: PointPlacement::NATURAL,
            },
        }
    }

    /// Lays out in `rect`, owner-relative, instead of the owner's arranged rect.
    ///
    /// # Panics
    ///
    /// Panics unless every component of `rect` is an [offset](crate::widget::domain::is_offset).
    #[track_caller]
    pub const fn at(mut self, rect: Rect) -> Self {
        rect.assert_valid();
        self.geometry.placement.local_rect = Some(rect);
        self
    }

    /// Fits the corners into the rect; [`Fit::Natural`] by default.
    pub const fn fit(mut self, fit: Fit) -> Self {
        self.geometry.placement.fit = fit;
        self
    }

    /// Rounds all three corners; edges stay on the sharp triangle's, and a radius past the
    /// inradius paints the incircle.
    ///
    /// # Panics
    ///
    /// Panics unless `radius` is a [length](crate::widget::domain::is_length) and a
    /// [lane](crate::widget::domain::is_lane), as it packs into an f16 lane.
    #[track_caller]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.geometry.radius = domain::lane(domain::length(radius));
        self
    }
}

/// [`Recorder::add_shape`](crate::widget::Recorder::add_shape) panics on a shadow, which a triangle casts none of.
impl<P: Into<Paint>> PaintedBy<P> for TriangleShape {}

impl ClosedShape for TriangleShape {
    fn closed_geometry(&self) -> ClosedGeometry {
        ClosedGeometry::Triangle(self.geometry)
    }

    #[track_caller]
    fn check_fill(&self, paint: &Paint) {
        assert!(paint.shadow.is_noop(), "a triangle casts no shadow");
    }

    #[track_caller]
    fn check_effect(&self, read: ErasedRead<'_>) {
        assert!(
            !matches!(read, ErasedRead::Color(ColorRead { outside: Some(_) })),
            "a triangle's effect has no halo"
        );
    }
}

/// Fill and border over a material, no shadow.
impl PaintedBy<MaterialPaint> for TriangleShape {}

/// A material alone, as [`MaterialPaint`] draws it.
impl PaintedBy<Material> for TriangleShape {}
