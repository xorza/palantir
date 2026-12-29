//! A shadow lowered to its GPU-wire form.

use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::packed::half_simd::F16x4;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::shadow::ShadowKind;
use glam::Vec2;

#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoweredShadow {
    pub color: RgbaF16,
    /// `(offset.x, offset.y, blur, spread)` in the shared 4-lane [`F16x4`] core.
    pub geometry_f16: F16x4,
    pub inset_flag: u16,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct LoweredShadowGeometry {
    pub offset: Vec2,
    pub blur: f32,
    pub spread: f32,
}

impl LoweredShadowGeometry {
    #[doc(hidden)]
    #[inline]
    pub const fn from_lanes([x, y, blur, spread]: [f32; 4]) -> Self {
        Self {
            offset: Vec2::new(x, y),
            blur,
            spread,
        }
    }

    /// Standard deviations of blur a shadow is followed to: past it the Gaussian weight
    /// (`Φ(−4) ≈ 3e-5`) is a tenth of an 8-bit step even where sRGB is steepest, whereas `Φ(−3)`
    /// would end a glow in a ledge. The quad shader takes it as a substituted constant.
    pub const REACH_SIGMAS: f32 = 4.0;

    /// How far a drop shadow reaches past its moved source: [`Self::REACH_SIGMAS`] blur deviations
    /// plus a positive spread. The AA ramp is not included, as the quad shader grows every quad by
    /// its own.
    #[inline]
    pub const fn halo(self) -> f32 {
        Self::REACH_SIGMAS * self.blur.max(0.0) + self.spread.max(0.0)
    }
}

#[doc(hidden)]
impl LoweredShadow {
    /// `shadow` lowered to f16 lanes, saturating: [`Chrome::validate`](crate::Chrome::validate) holds an authored shadow
    /// within the lanes, and an animated chrome's tween may overshoot it. A named method, not
    /// `From`, as it loses precision and range.
    #[inline]
    pub fn lower(shadow: Shadow) -> Self {
        Self {
            color: shadow.color.to_f16(),
            geometry_f16: F16x4::from_lanes_saturating([
                shadow.offset.x,
                shadow.offset.y,
                shadow.blur,
                shadow.spread,
            ]),
            inset_flag: u16::from(shadow.kind == ShadowKind::Inset),
        }
    }

    #[inline]
    pub const fn is_noop(self) -> bool {
        // Geometry is screened for NaN, not magnitude: a zero-sigma zero-offset shadow still
        // paints, so only the tint decides visibility. Mirrors `Shadow::is_noop`; chrome reaches
        // `DrawShadowPayload` through this form with no NaN gate.
        self.color.is_noop() || self.geometry_f16.has_nan()
    }

    #[inline]
    pub fn geometry(self) -> LoweredShadowGeometry {
        LoweredShadowGeometry::from_lanes(self.geometry_f16.lanes())
    }

    #[inline]
    pub const fn inset(self) -> bool {
        self.inset_flag != 0
    }

    /// A drop shadow is the offset source inflated by its [halo](LoweredShadowGeometry::halo), an
    /// inset one stays inside the source.
    pub(crate) fn paint_rect(self, source: Rect) -> Rect {
        if self.inset() {
            return source;
        }
        let geometry = self.geometry();
        Rect {
            min: source.min + geometry.offset,
            size: source.size,
        }
        .inflated(geometry.halo())
    }

    #[inline]
    pub(crate) const fn has_nan(&self) -> bool {
        self.color.has_nan() || self.geometry_f16.has_nan()
    }
}
