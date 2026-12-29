//! Packed fill-brush marker: the `u32` a `Brush` lowers into for the shader. It lives in
//! `primitives` so the record store and the renderer depend *down* on one definition.

use crate::primitives::brush::gradient::gradient_geometry::GradientGeometry;
use crate::primitives::brush::gradient::radial_geometry::RadialGeometry;
use crate::primitives::brush::gradient::{Gradient, Spread};
use bytemuck::{Pod, Zeroable};

/// Packed fill-brush metadata for `QuadInstance.fill_kind` and the matching paint-payload
/// fields: **bits 0..8** the family tag (one of the `TAG_*`, via
/// [`Self::tag`]), **bits 8..16** the `Spread` discriminant (the radial tag only).
/// A brush alone: the shape's form and a shadow are the quad row's key (`QuadKey`). Refused: a
/// paint word that carries geometry and composer flags, which the backend read back at upload.
/// `repr(transparent)` over `u32` so the wire layout is a plain vertex attribute.
///
/// Every number here is substituted into the quad shader (`quad_pipeline/*.wgsl`) rather than
/// mirrored by hand; `every_pinned_shader_constant_is_read` fails if the shader
/// stops comparing against one.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct FillKind(pub u32);

impl FillKind {
    pub const TAG_MASK: u32 = 0xFF;
    pub const SPREAD_SHIFT: u32 = 8;
    pub const SPREAD_MASK: u32 = 0xFF;

    /// The family tags, each substituted into the shader as a `PALANTIR_FILL_*`; the only place
    /// any is written.
    pub const TAG_SOLID: u32 = 0;
    pub const TAG_LINEAR: u32 = 1;
    pub const TAG_RADIAL: u32 = 2;
    pub const TAG_CONIC: u32 = 3;
    pub const TAG_RAMP: u32 = 4;

    /// The marker of a fill by `gradient`.
    pub const fn of(gradient: &Gradient) -> Self {
        match gradient.geometry {
            GradientGeometry::Linear(_) => Self::LINEAR,
            GradientGeometry::Radial(RadialGeometry { spread, .. }) => Self::radial(spread),
            GradientGeometry::Conic(_) => Self::CONIC,
        }
    }

    #[inline]
    pub const fn tag(self) -> u32 {
        self.0 & Self::TAG_MASK
    }

    pub const SOLID: Self = Self(Self::TAG_SOLID);

    /// Linear-gradient marker; the atlas row and axis ride in `QuadInstance.fill_lut_row` /
    /// `fill_axis`.
    pub const LINEAR: Self = Self(Self::TAG_LINEAR);

    /// Radial-gradient marker with the spread in bits 8..16: `fill_axis` is `(cx, cy, rx, ry)` in
    /// object-space 0..1.
    pub const fn radial(spread: Spread) -> Self {
        Self(Self::TAG_RADIAL | ((spread as u32) << Self::SPREAD_SHIFT))
    }

    /// Conic-gradient marker: `fill_axis` is `(cx, cy, start_angle, _)`.
    pub const CONIC: Self = Self(Self::TAG_CONIC);

    /// Curve-ramp marker, read by the curve pipeline only; the atlas row rides in `fill_lut_row`,
    /// so there is no axis or spread.
    pub const RAMP: Self = Self(Self::TAG_RAMP);
}

// The fields tile the word without overlapping and every value fits its field.
const _: () = {
    assert!(FillKind::TAG_MASK < 1 << FillKind::SPREAD_SHIFT);
    assert!(FillKind::TAG_RAMP <= FillKind::TAG_MASK);
    assert!(Spread::Reflect as u32 <= FillKind::SPREAD_MASK);
};
