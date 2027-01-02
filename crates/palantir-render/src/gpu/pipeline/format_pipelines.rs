//! [`FormatPipelines`]: every format-dependent `wgpu::RenderPipeline` for one swapchain format, so
//! shaders, buffers and atlases stay shared (an sRGB and an HDR window differ only in which set
//! they bind).

use crate::device::gpu::Gpu;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping, VariantTarget};
use crate::gpu::pipeline::curve_pipeline::CurvePipeline;
use crate::gpu::pipeline::effect_pipeline::EffectPipeline;
use crate::gpu::pipeline::image_pipeline::ImagePipeline;
use crate::gpu::pipeline::mesh_pipeline::MeshPipeline;
use crate::gpu::pipeline::pipeline_key::{PipelineKey, PipelineSet};
use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
use crate::gpu::pipeline::raster_pipeline::RasterPipeline;
use crate::gpu::pipeline::shape_template::TemplateIdxs;
use crate::gpu::resource::build_cell::BuildCell;
use crate::gpu::resource::pipeline_recipe::{Pipeline, PipelineRecipe};
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use palantir_core::parts::Worker;

/// All render pipelines for one swapchain format, keyed in the backend by
/// [`TargetFormat`](crate::gpu::texel::TargetFormat).
///
/// A frame builds what it draws and the set lacks ([`Self::ensure`]), and the rest is built ahead
/// of it, as [`AheadBuilds`](crate::device::ahead_builds::AheadBuilds) says: on a driver's cold
/// cache one pipeline takes from 0.1 s on a laptop to 10 on a single-board computer, so the first
/// menu, with its shadow and its rounded clip, would freeze its window. Flutter's Impeller builds
/// its pipelines ahead for the same reason
/// ([README](https://github.com/flutter/flutter/blob/master/engine/src/flutter/impeller/README.md)).
/// Refused: each on the first frame that draws it; one a frame ahead of its use, each of which
/// drops the frames it takes; all of them before the first window, which then opens that much
/// later. Cost: an app with no shadow and no rounded clip builds them for nothing.
#[derive(Debug)]
pub struct FormatPipelines {
    format: wgpu::TextureFormat,
    /// At each key's [`PipelineKey::idx`].
    cells: [ClipVariant; PipelineKey::COUNT],
}

/// The format-independent half of each pipeline kind, which [`FormatPipelines`] builds from.
#[derive(Debug)]
pub(crate) struct Programs {
    pub(crate) quad: QuadPipeline,
    pub(crate) mesh: MeshPipeline,
    pub(crate) image: ImagePipeline,
    pub(crate) curve: CurvePipeline,
    pub(crate) raster: RasterPipeline,
    /// The frame's effect instances and words; each effect's pipelines are the store's.
    pub(crate) effect: EffectPipeline,
    /// The shape template's triangles, shared by the quads, images and effects so a switch among
    /// them binds no index buffer.
    pub(crate) idxs: TemplateIdxs,
}

impl Programs {
    fn recipe(&self, target: VariantTarget, key: PipelineKey) -> PipelineRecipe {
        match key {
            PipelineKey::Quad(draw) => self.quad.recipe(target, draw),
            PipelineKey::Mesh => self.mesh.recipe(target),
            PipelineKey::Image(form) => self.image.recipe(target, form),
            PipelineKey::Curve => self.curve.recipe(target),
            PipelineKey::Raster(form) => self.raster.recipe(target, form),
        }
    }
}

impl FormatPipelines {
    /// The set of `format`, none of it built.
    pub(crate) fn new(format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            cells: Default::default(),
        }
    }

    /// Builds what most apps draw, both halves of each.
    pub(crate) fn build_common(&self, gpu: &Gpu, programs: &Programs) {
        let common = PipelineSet::common(gpu.hidden_fragments());
        self.ensure(gpu, programs, common, &Clipping::ALL);
    }

    /// Queues on `worker` all the set lacks, the rare among them.
    pub(crate) fn build_ahead(&self, gpu: &Gpu, programs: &Programs, worker: &Worker) {
        for key in PipelineSet::all(gpu.hidden_fragments()).iter() {
            for clipping in Clipping::ALL {
                let cell = self.cell(key, clipping);
                if cell.get().is_none() {
                    let target = VariantTarget {
                        format: self.format,
                        clipping,
                    };
                    let recipe = programs.recipe(target, key);
                    let gpu = gpu.clone();
                    cell.build_ahead(worker, move || recipe.build(&gpu));
                }
            }
        }
    }

    /// Builds the halves of `keys` that `clippings` bind and the set lacks, side by side where the
    /// backend takes it.
    pub(crate) fn ensure(
        &self,
        gpu: &Gpu,
        programs: &Programs,
        keys: PipelineSet,
        clippings: &[Clipping],
    ) {
        // Asked every frame, and empty on nearly all of them, where it allocates nothing.
        let missing: Vec<(&BuildCell<Pipeline>, PipelineRecipe)> = clippings
            .iter()
            .flat_map(|&clipping| keys.iter().map(move |key| (clipping, key)))
            .filter_map(|(clipping, key)| {
                let cell = self.cell(key, clipping);
                let target = VariantTarget {
                    format: self.format,
                    clipping,
                };
                cell.get()
                    .is_none()
                    .then(|| (cell, programs.recipe(target, key)))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        gpu.pipeline_builds().run(&missing, |(cell, recipe)| {
            cell.get_or_build(|| recipe.build(gpu));
        });
    }

    /// The cell of the half of `key` that `clipping` binds.
    pub(crate) const fn cell(&self, key: PipelineKey, clipping: Clipping) -> &BuildCell<Pipeline> {
        self.cells[key.idx()].cell(clipping)
    }

    /// These pipelines as a frame of `clipping` binds them, with the format's `effects` the effect
    /// store built and the `atlas` group its raster and shadow draws read pages through.
    pub(crate) const fn for_frame<'a>(
        &'a self,
        clipping: Clipping,
        effects: &'a [ClipVariant],
        atlas: &'a wgpu::BindGroup,
    ) -> PassPipelines<'a> {
        PassPipelines {
            fmt: self,
            effects,
            clipping,
            atlas,
        }
    }
}

/// A format's pipelines for one frame, each picked for whether its draws name rounded clips, the
/// effects' among them. Refused: a copy of the effects' pipelines in the effect family, a second
/// place a frame's pipelines live.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PassPipelines<'a> {
    fmt: &'a FormatPipelines,
    /// At each key's [`EffectKey::slot`].
    effects: &'a [ClipVariant],
    clipping: Clipping,
    atlas: &'a wgpu::BindGroup,
}

impl<'a> PassPipelines<'a> {
    /// These for draws that name no rounded clip, as the debug overlays' do.
    pub(crate) const fn unclipped(self) -> Self {
        Self {
            clipping: Clipping::Off,
            ..self
        }
    }

    /// The pipeline `key` names, which the frame was [ensured](FormatPipelines::ensure) to have.
    pub(crate) fn get(self, key: PipelineKey) -> &'a Pipeline {
        self.fmt.cells[key.idx()].get(self.clipping)
    }

    pub(crate) fn effect(self, key: EffectKey) -> &'a Pipeline {
        self.effects[key.slot()].get(self.clipping)
    }

    pub(crate) const fn atlas(self) -> &'a wgpu::BindGroup {
        self.atlas
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::pipeline::clip_variant::Clipping;
    use crate::gpu::pipeline::format_pipelines::FormatPipelines;
    use crate::gpu::pipeline::pipeline_key::{PipelineKey, PipelineSet};

    impl FormatPipelines {
        /// The pipelines whose half `clipping` binds is built.
        pub fn built(&self, clipping: Clipping) -> PipelineSet {
            PipelineKey::ALL
                .into_iter()
                .filter(|&key| self.cell(key, clipping).get().is_some())
                .collect()
        }
    }
}
