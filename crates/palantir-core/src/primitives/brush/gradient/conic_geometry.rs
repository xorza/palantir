//! The conic gradient's axis: color sweeps around a center by angle.

use crate::primitives::math::domain;
use glam::Vec2;

/// Geometry of a conic (sweep) gradient: the 0..1 axis sweeps around `center` from `start_angle`
/// radians, clockwise on screen (angles grow from +x toward +y, which points down). `center` is
/// in 0..1 object space. The shader projects each fragment to
/// `t = fract((atan2(dy, dx) - start_angle) / TAU + 1.0)` and samples the LUT there.
#[derive(Clone, Copy, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConicGeometry {
    /// Sweep center, in object-space `0..1` coordinates.
    #[serde(deserialize_with = "crate::primitives::file::offset2")]
    pub center: Vec2,
    /// Where the sweep begins, in radians.
    #[serde(deserialize_with = "crate::primitives::file::angle")]
    pub start_angle: f32,
}

impl ConicGeometry {
    /// The shader reads these as `(cx, cy, start_angle, _)` on the conic branch. The angle is
    /// wrapped into one turn first: f16 steps 0.5 rad apart at 1000, so a raw large angle would
    /// turn the sweep.
    pub(crate) const fn axis_lanes(&self) -> [f32; 4] {
        [
            self.center.x,
            self.center.y,
            domain::one_turn(self.start_angle),
            0.0,
        ]
    }
}
