//! [`TemplateShape`]: a closed draw reduced to physical px, as the shape template takes it: the
//! one packer of a fill, a shaped image, an effect and a shadow's box, past which the composer is
//! shape-blind.

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::{EdgeRounding, Rect};
use crate::primitives::math::domain::is_invisible;
use crate::primitives::math::num::F32Px;
use crate::renderer::frontend::composer::lowering::{Lowering, ScaledRect};
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::shape_header::ShapeHeader;
use crate::shape::geometry::box_geometry::PlacedBox;
use crate::shape::geometry::closed_geometry::PlacedClosed;
use crate::shape::geometry::triangle_geometry::PlacedTriangle;
use crate::shape::paint::lowered_shadow::ShadowGeometry;
use glam::Vec2;

/// A closed shape in physical px as the shape template takes it (`ShapeHeader`): its covering rect
/// and the whole pixels it reaches, sharp points relative to that rect, a radius at each, its
/// inradius, and a paint animation's turn about the rect's center.
#[derive(Debug)]
pub(super) struct TemplateShape {
    /// The shape's own rect, unturned, moved by a turn about its pivot, and the whole pixels it
    /// reaches turned.
    pub(super) rect: ScaledRect,
    pub(super) points: [Vec2; 4],
    pub(super) corners: Corners,
    pub(super) inradius: f32,
    pub(super) rotation: f32,
}

impl TemplateShape {
    /// `placed` packed in physical px, unturned: a box's rect on the pixels [`Self::edges`] picks,
    /// its corners fit to it; or its triangle. [`Self::turned`] then turns it by `spin`, whose
    /// presence alone picks the edges here.
    // Always inlined: as a call, `repeated_chrome` ran 4 % slower.
    #[inline(always)]
    pub(super) fn of(placed: PlacedClosed, spin: Option<Spin>, lowering: &Lowering<'_>) -> Self {
        match placed {
            PlacedClosed::Box(PlacedBox { rect, corners }) => {
                let rect = lowering.scaled_rect_with(rect, Self::edges(placed, spin, lowering));
                let corners =
                    corners.fit_to(rect.physical.size, lowering.transform.physical_scale());
                Self::of_box(rect, corners)
            }
            PlacedClosed::Triangle(placed) => Self::triangle(&placed, lowering),
        }
    }

    /// The box a drop shadow of `geometry` covers, cast from this unturned box: moved by its offset
    /// and grown by its halo, its lanes in physical px, and not snapped again, so the source inside
    /// it lies on the same pixels as the fill.
    pub(super) fn drop_shadow(self, geometry: ShadowGeometry, lowering: &Lowering<'_>) -> Self {
        let grown = Rect {
            min: self.rect.physical.min + geometry.offset,
            size: self.rect.physical.size,
        }
        .inflated(geometry.halo());
        Self::of_box(
            ScaledRect::from_physical(grown, lowering.display.physical),
            self.corners,
        )
    }

    /// The rect a halo reaching `reach` physical px past this unturned shape covers, turned as the
    /// shape is by `spin`: what its draw is culled, ordered and clipped by. A box's outer chain
    /// stays inside its rect grown by the reach.
    pub(super) fn halo(
        &self,
        reach: f32,
        spin: Option<Spin>,
        lowering: &Lowering<'_>,
    ) -> ScaledRect {
        let grown = self.rect.physical.inflated(reach);
        match spin {
            None => ScaledRect::from_physical(grown, lowering.display.physical),
            Some(spin) => lowering.turned_rect(grown, spin),
        }
    }

    /// How `placed`'s edges round: a still box's to the display's pixels; a turned box's
    /// exactly, as its edges are not on the pixel grid, and a triangle's, which places itself to
    /// the sub-pixel.
    pub(super) const fn edges(
        placed: PlacedClosed,
        spin: Option<Spin>,
        lowering: &Lowering<'_>,
    ) -> EdgeRounding {
        match (placed, spin) {
            (PlacedClosed::Box(_), None) => lowering.display.edge_rounding(),
            _ => EdgeRounding::Exact,
        }
    }

    /// This shape turned by `spin`: its rect moved and turned about its center as
    /// [`Lowering::turned_rect`] does, which keeps its size and points.
    pub(super) fn turned(self, spin: Option<Spin>, lowering: &Lowering<'_>) -> Self {
        match spin {
            None => self,
            Some(spin) => Self {
                rect: lowering.turned_rect(self.rect.physical, spin),
                rotation: spin.angle,
                ..self
            },
        }
    }

    pub(super) const fn header(&self, clip: ClipChain) -> ShapeHeader {
        ShapeHeader {
            rect: self.rect.physical,
            points: self.points,
            corners: self.corners,
            inradius: self.inradius,
            rotation: self.rotation,
            clip,
        }
    }

    /// Unturned under a border `border_width` physical px wide, with no rounded corner: the edges
    /// are the rect's.
    pub(super) const fn is_sharp(&self, border_width: f32) -> bool {
        self.rotation == 0.0 && is_invisible(border_width) && self.corners.is_approx_zero()
    }

    /// Unturned, with no rounded corner, and physical edges on whole pixels: the template's outer
    /// coverage is then whole at every pixel it shades, whatever border lies inside it.
    pub(super) fn is_pixel_aligned(&self) -> bool {
        let physical = self.rect.physical;
        let max = physical.max();
        self.rotation == 0.0
            && self.corners.is_approx_zero()
            && physical.min.x.is_integral()
            && physical.min.y.is_integral()
            && max.x.is_integral()
            && max.y.is_integral()
    }

    fn of_box(rect: ScaledRect, corners: Corners) -> Self {
        let size = rect.physical.size;
        Self {
            rect,
            points: ShapeHeader::box_points(size),
            corners,
            inradius: ShapeHeader::box_inradius(size, corners),
            rotation: 0.0,
        }
    }

    /// `placed` in physical px, its rect unsnapped, clockwise, its fourth point repeating the third.
    fn triangle(placed: &PlacedTriangle, lowering: &Lowering<'_>) -> Self {
        let to_physical = lowering.transform.physical_map(Vec2::ZERO);
        let scale = lowering.transform.physical_scale();
        // The rounded shape's bounds, which its gradient and its image span; a border sits on the
        // inner edge, so it adds no outward reach.
        let rect = lowering.scaled_rect_with(placed.bbox(), EdgeRounding::Exact);
        let [a, b, c] = placed
            .corners()
            .map(|corner| to_physical.point(corner) - rect.physical.min);
        // Clockwise on screen, y down, is a positive cross product, as a box's `(tl, tr, br)`.
        let [b, c] = if (b - a).perp_dot(c - a) > 0.0 {
            [b, c]
        } else {
            [c, b]
        };
        let radius = placed.radius() * scale;
        Self {
            rect,
            points: [a, b, c, c],
            corners: Corners::saturating([radius, radius, radius, 0.0]),
            inradius: placed.inradius() * scale,
            rotation: 0.0,
        }
    }
}
