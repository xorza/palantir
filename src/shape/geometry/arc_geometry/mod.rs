//! [`ArcGeometry`]: an arc record's geometry, which resolves against its owner where it is drawn.

use crate::common::hash::Hasher;
use crate::primitives::geometry::circular_arc::{ArcExtent, CircularArc};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::math::domain::{self, is_invisible};
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::libm_ext::LibmVec2;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::line_style::LineCap;
use crate::shape::geometry;
use crate::shape::geometry::curve_basis::CurveBasis;
use crate::shape::geometry::placed_stroke::PlacedStroke;
use glam::Vec2;
use std::hash::Hasher as _;

/// An arc of the largest circle centered in `local_rect`, the owner's arranged rect where `None`,
/// from `start_angle` running `extent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArcGeometry {
    pub(crate) local_rect: Option<Rect>,
    pub(crate) start_angle: f32,
    pub(crate) extent: ArcExtent,
}

impl ArcGeometry {
    /// What the arc draws in an owner of `owner_size`, ended by `cap`, `width` across; an arc of
    /// no length, its radius or its sweep rounding to none, paints its cap. It starts within one
    /// turn, so a large angle does not swallow the sweep in the sum that ends it.
    pub(crate) fn place(self, owner_size: Size, cap: LineCap, width: f32) -> PlacedStroke {
        let rect = geometry::layout_rect(self.local_rect, owner_size);
        let arc = CircularArc::inscribed(rect, domain::one_turn(self.start_angle), self.extent);
        let point = if is_invisible(arc.radius) {
            arc.center
        } else if is_invisible(arc.extent.sweep().abs()) {
            arc.center + arc.radius * Vec2::libm_from_angle(arc.start_angle)
        } else {
            return PlacedStroke::Curve(CurveBasis::Arc(arc));
        };
        PlacedStroke::dot(point, cap, width)
    }

    pub(crate) fn hash_into(self, h: &mut Hasher) {
        self.local_rect.hash_visual(h);
        self.start_angle.hash_visual(h);
        match self.extent {
            ArcExtent::Sweep(sweep) => {
                h.write_u8(0);
                sweep.hash_visual(h);
            }
            ArcExtent::Closed => h.write_u8(1),
        }
    }
}

impl NanCheck for ArcGeometry {
    fn has_nan(&self) -> bool {
        self.local_rect.has_nan() || self.start_angle.is_nan() || self.extent.sweep().is_nan()
    }
}

#[cfg(test)]
mod tests;
