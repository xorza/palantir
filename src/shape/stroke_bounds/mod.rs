//! Conservative bounding boxes for stroked geometry: how far a cap and join push a path's extent.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::math::libm_ext::Libm;
use crate::primitives::paint::line_style::{LineCap, LineJoin};
use std::f32::consts;

/// SVG-convention miter limit shared by CPU bounds, composition and the curve shader.
pub(crate) const MITER_LIMIT: f32 = 4.0;

/// How far a stroke paints past its centerline; `width` and `fringe` share the centerline's
/// coordinate space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrokeReach {
    pub(crate) width: f32,
    pub(crate) fringe: f32,
    pub(crate) cap: LineCap,
    pub(crate) joints: StrokeJoints,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StrokeJoints {
    /// A single segment or a curve: no corner to join.
    Unjoined,
    Joined(LineJoin),
}

impl StrokeJoints {
    /// A polyline of `points` points turns a corner at each interior point.
    pub(crate) const fn polyline(points: u32, join: LineJoin) -> Self {
        if points > 2 {
            Self::Joined(join)
        } else {
            Self::Unjoined
        }
    }
}

impl StrokeReach {
    /// Conservative paint bound for the `centerline` AABB.
    pub(crate) fn bbox(self, centerline: Rect) -> Rect {
        let Self {
            width,
            fringe,
            cap,
            joints,
        } = self;
        let (side, ramp) = ((width * 0.5).max(0.0) + fringe.max(0.0), fringe.max(0.0));
        // The farthest corner of an end from its endpoint, the end reaching `side` to each side: a
        // square one as far along the stroke too, a butt one by its ramp alone.
        let end = match cap {
            LineCap::Square => side * consts::SQRT_2,
            LineCap::Butt => side.libm_hypot(ramp),
            LineCap::Round => side,
        };
        let join_factor = match joints {
            StrokeJoints::Joined(LineJoin::Miter) => MITER_LIMIT,
            StrokeJoints::Joined(LineJoin::Bevel | LineJoin::Round) | StrokeJoints::Unjoined => 1.0,
        };
        centerline.inflated(end.max(side * join_factor))
    }
}

#[cfg(test)]
mod tests;
