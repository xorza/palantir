//! The GPU program every raster quad draws through, whichever tenant rasterized it: one shader
//! module, so one pipeline pair per swapchain format, over the pool's mask and color pages both
//! tenants draw through ([`AtlasGroup`](crate::gpu::pipeline::atlas_binding::AtlasGroup)).
//! `gpu::raster`'s `RasterPass` is the CPU half.

pub(crate) mod raster_quad;

use crate::device::gpu::Gpu;
use crate::gpu::atlas::page_slots::PageSlots;
use crate::gpu::pipeline::atlas_binding::{ATLAS_GROUP, ATLAS_PAGES, AtlasSlots};
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::frame_variant::VariantTarget;
use crate::gpu::pipeline::raster_pipeline::raster_quad::{
    FLAG_COLOR, FLAG_DESATURATE, FLAG_MASK, FLAG_PAGE, U_BITS, V_SHIFT,
};
use crate::gpu::pipeline::raster_pipeline::raster_quad::{RasterQuad, SpunRasterQuad};
use crate::gpu::resource::pipeline_recipe::{Pipeline, PipelineRecipe};
use crate::gpu::resource::shader_body::{ShaderBody, ShaderConstant};
use palantir_core::parts::wgsl;

/// The two pipeline pairs one swapchain format draws raster quads with, for each pair of mask and
/// color [`PageSlots`], at `slots_idx`.
#[derive(Debug)]
pub(crate) struct RasterVariants {
    /// Unturned quads, drawn texel for texel.
    flat: [ClipVariant; SLOT_PAIRS],
    /// [`SpunRasterQuad`]s, turned and filtered.
    spun: [ClipVariant; SLOT_PAIRS],
}

/// Each pair of a mask list's open slots and a color list's.
const SLOT_PAIRS: usize = PageSlots::COUNT * PageSlots::COUNT;

/// The place of `slots`' pair in a [`RasterVariants`] array.
const fn slots_idx(slots: AtlasSlots) -> usize {
    slots.mask.idx() * PageSlots::COUNT + slots.color.idx()
}

impl RasterVariants {
    /// No pipeline built.
    pub(crate) const NONE: Self = Self {
        flat: [const { ClipVariant::NONE }; SLOT_PAIRS],
        spun: [const { ClipVariant::NONE }; SLOT_PAIRS],
    };

    pub(crate) const fn variant(&self, form: RasterForm, slots: AtlasSlots) -> &ClipVariant {
        match form {
            RasterForm::Flat => &self.flat[slots_idx(slots)],
            RasterForm::Spun => &self.spun[slots_idx(slots)],
        }
    }

    pub(crate) const fn variant_mut(
        &mut self,
        form: RasterForm,
        slots: AtlasSlots,
    ) -> &mut ClipVariant {
        match form {
            RasterForm::Flat => &mut self.flat[slots_idx(slots)],
            RasterForm::Spun => &mut self.spun[slots_idx(slots)],
        }
    }

    /// The pair a frame of `clipping` over `slots` binds, which its census built, the spun half
    /// where it turns a raster, drawing through `atlas`, the pool's atlas group.
    pub(crate) const fn pair<'a>(
        &'a self,
        clipping: Clipping,
        slots: AtlasSlots,
        atlas: &'a wgpu::BindGroup,
    ) -> RasterPipelinePair<'a> {
        let idx = slots_idx(slots);
        RasterPipelinePair {
            flat: self.flat[idx].get(clipping),
            spun: self.spun[idx].built(clipping),
            atlas,
        }
    }
}

/// One raster pipeline: of unturned quads, or of the [`SpunRasterQuad`]s a paint animation turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterForm {
    Flat,
    Spun,
}

/// Which raster pipelines a frame draws through. A turned raster is a raster, so a frame that
/// draws the spun pipeline draws the flat one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RasterDraws {
    /// No text or icon.
    None,
    /// Text or icons, none turned.
    Flat,
    /// Text or icons, a paint animation turning one.
    FlatAndSpun,
}

#[doc(hidden)]
impl RasterDraws {
    pub(crate) const fn of(rasters: bool, turned: bool) -> Self {
        match (rasters, turned) {
            (false, _) => Self::None,
            (true, false) => Self::Flat,
            (true, true) => Self::FlatAndSpun,
        }
    }

    /// The forms, the spun one only where a frame turns a raster. Refused: the spun one with the
    /// flat, for every pair of slot sets a session meets.
    pub(crate) const fn forms(self) -> &'static [RasterForm] {
        match self {
            Self::None => &[],
            Self::Flat => &[RasterForm::Flat],
            Self::FlatAndSpun => &[RasterForm::Flat, RasterForm::Spun],
        }
    }
}

/// The pipelines and the atlas group one raster draw binds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RasterPipelinePair<'a> {
    pub(crate) flat: &'a Pipeline,
    /// `None` in a frame that turns no raster, which builds no spun pipeline.
    pub(crate) spun: Option<&'a Pipeline>,
    /// The pool's [`AtlasGroup`](crate::gpu::pipeline::atlas_binding::AtlasGroup).
    pub(crate) atlas: &'a wgpu::BindGroup,
}

/// Shader and pipeline layout, built once for every raster tenant.
#[derive(Debug)]
pub(crate) struct RasterPipeline {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
}

impl RasterPipeline {
    /// This family's shader body.
    pub(crate) const SHADER: ShaderBody = ShaderBody {
        label: "palantir.raster.shader",
        wgsl: include_str!("shader.wgsl"),
        includes: &[wgsl::FRAME, ATLAS_PAGES],
        constants: SHADER_CONSTANTS,
    };

    /// The program over `layout`, the main pass's shared one, whose atlas group the rasters read
    /// their pages through.
    pub(crate) fn new(gpu: &Gpu, layout: &wgpu::PipelineLayout) -> Self {
        Self {
            shader: Self::SHADER.module(gpu),
            pipeline_layout: layout.clone(),
        }
    }

    /// The half of `form`'s pipeline `target` binds, pinned to its open mask and color slots.
    pub(crate) fn build(&self, gpu: &Gpu, target: VariantTarget, form: RasterForm) -> Pipeline {
        let constants = target.variant.slots.constants();
        let (label, vertex_buffer, vertex_entry, fragment_entry) = match form {
            RasterForm::Flat => ("palantir.raster.pipeline", RasterQuad::LAYOUT, "vs", "fs"),
            RasterForm::Spun => (
                "palantir.raster.pipeline.spun",
                SpunRasterQuad::LAYOUT,
                "vs_spun",
                "fs_spun",
            ),
        };
        target.variant.clipping.build(
            gpu,
            &PipelineRecipe {
                constants: &constants,
                vertex_buffers: &[Some(vertex_buffer)],
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                vertex_entry,
                fragment_entry,
                ..PipelineRecipe::color(label, &self.shader, &self.pipeline_layout, target.format)
            },
        )
    }
}

/// The numbers [`RasterPipeline::SHADER`] takes from the Rust types that own them.
const SHADER_CONSTANTS: &[ShaderConstant] = &[
    ShaderConstant::uint("ATLAS_GROUP", ATLAS_GROUP),
    ShaderConstant::uint("U_BITS", U_BITS),
    ShaderConstant::uint("V_SHIFT", V_SHIFT),
    ShaderConstant::uint("FLAG_MASK", FLAG_MASK),
    ShaderConstant::uint("FLAG_PAGE", FLAG_PAGE),
    ShaderConstant::uint("FLAG_DESATURATE", FLAG_DESATURATE),
    ShaderConstant::uint("FLAG_COLOR", FLAG_COLOR),
];

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::device::gpu::Gpu;
    use crate::gpu::pipeline::frame_variant::VariantTarget;
    use crate::gpu::pipeline::raster_pipeline::{RasterDraws, RasterPipeline, RasterVariants};

    impl RasterPipeline {
        /// Builds what `variants` lacks of `draws`, with no backend around it.
        pub(crate) fn ensure(
            &self,
            variants: &mut RasterVariants,
            gpu: &Gpu,
            target: VariantTarget,
            draws: RasterDraws,
        ) {
            let clipping = target.variant.clipping;
            for &form in draws.forms() {
                let variant = variants.variant_mut(form, target.variant.slots);
                if !variant.is_built(clipping) {
                    variant.place(clipping, self.build(gpu, target, form));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
