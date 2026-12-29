//! The per-kind half of a gradient: the geometry the shader projects a fragment onto.

use crate::primitives::brush::gradient::conic_geometry::ConicGeometry;
use crate::primitives::brush::gradient::linear_geometry::LinearGeometry;
use crate::primitives::brush::gradient::radial_geometry::RadialGeometry;
use crate::primitives::math::domain;

/// Which kind a [`Gradient`](crate::Gradient) is, with the geometry of that kind: the renderer
/// draws exactly these three.
#[derive(Clone, Copy, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum GradientGeometry {
    /// Along an angle.
    Linear(LinearGeometry),
    /// Out from a center along an elliptical radius.
    Radial(RadialGeometry),
    /// Around a center by angle.
    Conic(ConicGeometry),
}

impl GradientGeometry {
    pub(crate) fn axis_lanes(&self) -> [f32; 4] {
        match self {
            Self::Linear(g) => g.axis_lanes(),
            Self::Radial(g) => g.axis_lanes(),
            Self::Conic(g) => g.axis_lanes(),
        }
    }

    /// Whether the geometry holds its kinds ([`domain`]). A center and a radius pack into f16 lanes,
    /// so each is a [lane](domain::is_lane) too.
    #[inline]
    pub(crate) const fn is_valid(&self) -> bool {
        match self {
            Self::Linear(g) => domain::is_angle(g.angle),
            Self::Radial(RadialGeometry { center, radius, .. }) => {
                domain::are_lanes([center.x, center.y])
                    & domain::are_length_lanes([radius.x, radius.y])
            }
            Self::Conic(ConicGeometry {
                center,
                start_angle,
            }) => domain::are_lanes([center.x, center.y]) & domain::is_angle(*start_angle),
        }
    }

    #[inline]
    pub(crate) fn has_nan(&self) -> bool {
        match self {
            Self::Linear(g) => g.angle.is_nan(),
            Self::Radial(g) => g.center.is_nan() || g.radius.is_nan(),
            Self::Conic(g) => g.center.is_nan() || g.start_angle.is_nan(),
        }
    }
}
