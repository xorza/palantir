//! The sampling flags an image instance carries to the shader.

use bytemuck::{Pod, Zeroable};

/// How the image shader samples one instance; `repr(transparent)` over the shader's `u32` vertex
/// attribute.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ImageFlags(u32);

#[doc(hidden)]
impl ImageFlags {
    pub const NONE: Self = Self(0);
    /// Wrap UVs with `fract` in the shader (`ImagePaint::tile`).
    pub const TILED: Self = Self(1 << 0);
    pub const MIN_NEAREST: Self = Self(1 << 1);
    pub const MAG_NEAREST: Self = Self(1 << 2);
    /// Average a grid of taps over the source footprint where the image minifies
    /// ([`ImageDownsample::Mean`](palantir_core::ImageDownsample::Mean)).
    pub const TAPS_MEAN: Self = Self(1 << 3);
    /// As [`Self::TAPS_MEAN`] but the brightest tap wins
    /// ([`ImageDownsample::Peak`](palantir_core::ImageDownsample::Peak)); at most one is set.
    pub const TAPS_PEAK: Self = Self(1 << 4);
    /// Sample inside the UV rect alone: past it the texture is slack, as a clipped `GpuView`'s
    /// bucketed target holds. Only the plain bilinear path reads it, the one a view takes.
    pub(crate) const CLAMP_TO_UV: Self = Self(1 << 5);
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }
}
