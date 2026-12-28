//! [`FrameVariant`]: what picks a frame's pipelines, and [`VariantTarget`], what one is built for.

use crate::gpu::pipeline::atlas_binding::AtlasSlots;
use crate::gpu::pipeline::clip_variant::Clipping;

/// What picks a frame's pipelines of every format, made once per submit after the pool's commit:
/// whether its draws name rounded clips, and the open page slots its raster and shadow draws read.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameVariant {
    pub clipping: Clipping,
    pub slots: AtlasSlots,
}

#[derive(Clone, Copy, Debug)]
pub struct VariantTarget {
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) variant: FrameVariant,
}

#[doc(hidden)]
impl FrameVariant {
    pub(crate) const fn target(self, format: wgpu::TextureFormat) -> VariantTarget {
        VariantTarget {
            format,
            variant: self,
        }
    }
}
