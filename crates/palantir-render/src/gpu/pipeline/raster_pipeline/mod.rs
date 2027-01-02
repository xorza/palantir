//! The GPU program every raster quad draws through, whichever tenant rasterized it: one shader
//! module, so one pipeline pair per swapchain format, over the pool's mask and color pages both
//! tenants draw through ([`AtlasGroup`](crate::gpu::pipeline::atlas_binding::AtlasGroup)).
//! `gpu::raster`'s `RasterPass` is the CPU half.

pub(crate) mod raster_quad;

use crate::device::gpu::Gpu;
use crate::gpu::pipeline::atlas_binding::{ATLAS_GROUP, ATLAS_PAGES};
use crate::gpu::pipeline::clip_variant::VariantTarget;
use crate::gpu::pipeline::raster_pipeline::raster_quad::{
    FLAG_COLOR, FLAG_DESATURATE, FLAG_MASK, FLAG_PAGE, U_BITS, V_SHIFT,
};
use crate::gpu::pipeline::raster_pipeline::raster_quad::{RasterQuad, SpunRasterQuad};
use crate::gpu::resource::pipeline_recipe::PipelineRecipe;
use crate::gpu::resource::shader_body::{ShaderBody, ShaderConstant};
use palantir_core::parts::wgsl;

/// One raster pipeline: of unturned quads, or of the [`SpunRasterQuad`]s a paint animation turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterForm {
    Flat,
    Spun,
}

impl RasterForm {
    pub(crate) const COUNT: usize = 2;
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

    /// The recipe of the half of `form`'s pipeline `target` binds.
    pub(crate) fn recipe(&self, target: VariantTarget, form: RasterForm) -> PipelineRecipe {
        let color = |label| {
            PipelineRecipe::color(label, &self.shader, &self.pipeline_layout, target.format)
        };
        let recipe = match form {
            RasterForm::Flat => PipelineRecipe {
                vertex_buffers: &[Some(RasterQuad::LAYOUT)],
                ..color("palantir.raster.pipeline")
            },
            RasterForm::Spun => PipelineRecipe {
                vertex_buffers: &[Some(SpunRasterQuad::LAYOUT)],
                vertex_entry: "vs_spun",
                fragment_entry: "fs_spun",
                ..color("palantir.raster.pipeline.spun")
            },
        };
        target.clipping.half_of(PipelineRecipe {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..recipe
        })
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
    use crate::gpu::pipeline::clip_variant::VariantTarget;
    use crate::gpu::pipeline::format_pipelines::FormatPipelines;
    use crate::gpu::pipeline::pipeline_key::PipelineKey;
    use crate::gpu::pipeline::raster_pipeline::{RasterForm, RasterPipeline};

    impl RasterPipeline {
        /// Builds `form` into `pipelines` where it lacks it, with no backend around it.
        pub(crate) fn ensure(
            &self,
            pipelines: &FormatPipelines,
            gpu: &Gpu,
            target: VariantTarget,
            form: RasterForm,
        ) {
            pipelines
                .cell(PipelineKey::Raster(form), target.clipping)
                .get_or_build(|| self.recipe(target, form).build(gpu));
        }
    }
}

#[cfg(test)]
mod tests;
