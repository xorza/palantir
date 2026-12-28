//! The radial gradient's axis: color runs outward from a center, with a radius per axis.

use crate::primitives::brush::gradient::Spread;
use glam::Vec2;

/// Geometry of a radial gradient: color runs outward from `center` along the elliptical `radius`,
/// both in object-space 0..1 (origin top-left). The shader projects to
/// `t = length((local01 - center) / radius)`, applies `spread`, samples the LUT. A radius of 0 on
/// either axis paints the last stop everywhere, near what CSS asks of a
/// [degenerate radial](https://drafts.csswg.org/css-images-3/#degenerate-radials), a circle of a
/// very small radius.
///
/// The one kind that holds a [`Spread`], as it alone has an outside: a linear axis spans the box
/// end to end and a conic one a whole turn.
#[derive(Clone, Copy, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadialGeometry {
    /// Ramp origin, in object-space `0..1` coordinates.
    #[serde(deserialize_with = "crate::primitives::file::offset2")]
    pub center: Vec2,
    /// Elliptical radius, per axis. A `Vec2`, not a [`Size`](crate::Size): a pair of semi-axes the
    /// projection divides by, as kurbo's `Ellipse::radii` is, where a `Size` is an extent in
    /// logical px with an unbounded sentinel.
    #[serde(deserialize_with = "crate::primitives::file::length2")]
    pub radius: Vec2,
    /// What paints past the radius.
    pub spread: Spread,
}

impl RadialGeometry {
    /// The shader reads these as `(cx, cy, rx, ry)` on the radial branch.
    pub(crate) const fn axis_lanes(&self) -> [f32; 4] {
        [self.center.x, self.center.y, self.radius.x, self.radius.y]
    }
}
