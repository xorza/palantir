//! Where a draw lands on the surface: the walk transform and the display, which turn a draw's
//! logical px into the physical px and whole pixels it covers.

use crate::display::Display;
use crate::primitives::geometry::rect::{EdgeRounding, Rect};
use crate::primitives::geometry::urect::URect;
use crate::primitives::math::libm_ext::LibmVec2;
use crate::primitives::paint::antialias;
use crate::renderer::frontend::composer::geometry;
use crate::renderer::frontend::composer::transform_stack::TransformStack;
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::row_spin::RowSpin;
use glam::{UVec2, Vec2};

/// The walk transform and the display one compose session lowers its draws under.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lowering<'a> {
    pub(super) transform: &'a TransformStack,
    pub(super) display: &'a Display,
}

/// A rect in physical px, and the whole pixels it reaches: none where the rect is empty, as one
/// thinner than half a pixel snaps to, though the pixel an empty rect lies in would cover it.
#[derive(Debug)]
pub(super) struct ScaledRect {
    pub(super) physical: Rect,
    pub(super) urect: URect,
}

impl ScaledRect {
    pub(super) fn from_physical(physical: Rect, viewport: UVec2) -> Self {
        Self::reaching(physical, physical, viewport)
    }

    /// `physical`, whose shaded pixels lie in `reach`.
    fn reaching(physical: Rect, reach: Rect, viewport: UVec2) -> Self {
        Self {
            physical,
            urect: if physical.is_paint_empty() {
                URect::ZERO
            } else {
                geometry::urect_from_physical(reach.min, reach.max(), viewport)
            },
        }
    }
}

impl Lowering<'_> {
    /// A logical rect in physical px under the walk transform
    /// ([`TransformStack::physical_rect`]), with integer bounds, once, for cull and instance alike.
    pub(super) fn scaled_rect(&self, rect: Rect) -> ScaledRect {
        self.scaled_rect_with(rect, self.display.edge_rounding())
    }

    pub(super) fn scaled_rect_with(&self, rect: Rect, edges: EdgeRounding) -> ScaledRect {
        let physical = self.transform.physical_rect(rect, edges);
        ScaledRect::from_physical(physical, self.display.physical)
    }

    /// `spin`, its pivot in the encoder's logical frame, about the physical pivot it maps to.
    pub(super) fn physical_spin(&self, spin: Spin) -> RowSpin {
        RowSpin {
            pivot: self.transform.physical_map(Vec2::ZERO).point(spin.pivot),
            angle: spin.angle,
        }
    }

    /// [`Self::physical_spin`] of a draw the pixel grid moved so that its logical point `from`
    /// lands on the physical `to`: the pivot moves with it, so the draw keeps its place about the
    /// pivot at every angle.
    pub(super) fn snapped_spin(&self, spin: Spin, from: Vec2, to: Vec2) -> RowSpin {
        let RowSpin { pivot, angle } = self.physical_spin(spin);
        let exact = self.transform.physical_map(Vec2::ZERO).point(from);
        RowSpin {
            pivot: pivot + (to - exact),
            angle,
        }
    }

    /// `physical` moved so its center is turned by `spin` about the physical pivot, which a
    /// rotation by `spin.angle` about that center then completes. Its pixels are those the shader
    /// shades: [`antialias::turned_reach`] of it, as the occlusion pruner reads them.
    pub(super) fn turned_rect(&self, physical: Rect, spin: Spin) -> ScaledRect {
        let pivot = self.physical_spin(spin).pivot;
        let center = physical.center();
        let turned_center = Vec2::libm_from_angle(spin.angle).rotate(center - pivot) + pivot;
        let moved = Rect {
            min: physical.min + turned_center - center,
            size: physical.size,
        };
        let reach = antialias::turned_reach(moved, spin.angle);
        ScaledRect::reaching(moved, reach, self.display.physical)
    }
}
