//! [`FormatPipelines`]: every format-dependent `wgpu::RenderPipeline` for one swapchain format, so
//! shaders, buffers and atlases stay shared (an sRGB and an HDR window differ only in which set
//! they bind).

use crate::device::gpu::Gpu;
use crate::device::hidden_fragments::HiddenFragments;
use crate::gpu::pipeline::atlas_binding::AtlasSlots;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::curve_pipeline::CurvePipeline;
use crate::gpu::pipeline::effect_pipeline::EffectPipeline;
use crate::gpu::pipeline::frame_variant::{FrameVariant, VariantTarget};
use crate::gpu::pipeline::image_pipeline::ImagePipeline;
use crate::gpu::pipeline::mesh_pipeline::MeshPipeline;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, QuadDraws, ShadowEntry};
use crate::gpu::pipeline::quad_pipeline::{QuadPipeline, QuadVariants};
use crate::gpu::pipeline::raster_pipeline::{
    RasterDraws, RasterForm, RasterPipeline, RasterPipelinePair, RasterVariants,
};
use crate::gpu::pipeline::shape_template::TemplateIdxs;
use crate::gpu::resource::pipeline_recipe::Pipeline;
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::shape_form::ShapeForm;

/// All render pipelines for one swapchain format, keyed in the backend by
/// [`TargetFormat`](crate::gpu::texel::TargetFormat).
///
/// [`Self::new`] builds what most apps draw, both halves of each, and a frame whose census asks for
/// another builds it then ([`Self::ensure`]). On a driver's cold cache one pipeline takes about
/// 100 ms to compile, so the first menu, with its shadow and its rounded clip, would freeze the
/// window for 0.4 s (`docs/PERF.md`, "The pipelines are built up front, side by side"). Flutter's
/// Impeller builds its pipelines up front for the same reason
/// ([README](https://github.com/flutter/flutter/blob/master/engine/src/flutter/impeller/README.md)).
/// Refused: each on the first frame that draws it; one a frame ahead of its use, each of which
/// drops the frames it takes; a thread that builds on while frames run, as a frame that needs one
/// not yet built waits all the same. Cost: an app with no shadow and no rounded clip builds them
/// for nothing, and OpenGL, which builds in turn, opens its first window later.
#[derive(Debug)]
pub struct FormatPipelines {
    format: wgpu::TextureFormat,
    pub quad: QuadVariants,
    pub(crate) mesh: ClipVariant,
    pub(crate) image: [ClipVariant; ShapeForm::ALL.len()],
    pub(crate) curve: ClipVariant,
    /// The pipelines of **both** raster tenants, which share one shader and layout. See
    /// [`RasterPipeline`].
    pub(crate) raster: RasterVariants,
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

/// What a frame draws through, which its pipelines are built for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PipelineCensus {
    pub(crate) variant: FrameVariant,
    pub(crate) quads: QuadDraws,
    pub(crate) meshes: bool,
    pub(crate) images: [bool; ShapeForm::ALL.len()],
    pub(crate) curves: bool,
    pub(crate) rasters: RasterDraws,
}

/// One pipeline a census asks for.
#[derive(Clone, Copy, Debug)]
enum PipelineAsk {
    Quad(QuadDraw),
    Mesh,
    Image(ShapeForm),
    Curve,
    Raster(RasterForm),
}

impl PipelineCensus {
    /// What most apps draw: boxes and circles, triangles of one color, every shadow, meshes, images
    /// in a rect, curves, text and icons, and a large fill's core where the device takes one.
    fn common(clipping: Clipping, hidden: HiddenFragments) -> Self {
        let quads = QuadDraws::from([
            QuadDraw::Fill(FillForm::BOX_SOLID),
            QuadDraw::Fill(FillForm::new(ShapeForm::Box, FillBrush::Gradient)),
            QuadDraw::Fill(FillForm::new(ShapeForm::Triangle, FillBrush::Solid)),
            QuadDraw::Shadow(ShadowEntry::General),
            QuadDraw::Shadow(ShadowEntry::Tables),
            QuadDraw::Shadow(ShadowEntry::TablesWide),
        ]);
        Self {
            variant: FrameVariant {
                clipping,
                slots: AtlasSlots::FIRST,
            },
            quads: match hidden {
                HiddenFragments::Shaded => quads,
                HiddenFragments::Dropped => quads.with(QuadDraw::Core),
            },
            meshes: true,
            images: [true, false, false],
            curves: true,
            rasters: RasterDraws::Flat,
        }
    }

    fn asks(self) -> impl Iterator<Item = PipelineAsk> {
        let images = ShapeForm::ALL.into_iter().zip(self.images);
        self.quads
            .iter()
            .map(PipelineAsk::Quad)
            .chain(self.meshes.then_some(PipelineAsk::Mesh))
            .chain(images.filter_map(|(form, wanted)| wanted.then_some(PipelineAsk::Image(form))))
            .chain(self.curves.then_some(PipelineAsk::Curve))
            .chain(
                self.rasters
                    .forms()
                    .iter()
                    .copied()
                    .map(PipelineAsk::Raster),
            )
    }
}

impl Programs {
    fn build(&self, gpu: &Gpu, target: VariantTarget, ask: PipelineAsk) -> Pipeline {
        match ask {
            PipelineAsk::Quad(draw) => self.quad.build(gpu, target, draw),
            PipelineAsk::Mesh => self.mesh.build(gpu, target),
            PipelineAsk::Image(form) => self.image.build(gpu, target, form),
            PipelineAsk::Curve => self.curve.build(gpu, target),
            PipelineAsk::Raster(form) => self.raster.build(gpu, target, form),
        }
    }
}

impl FormatPipelines {
    pub(crate) fn new(gpu: &Gpu, format: wgpu::TextureFormat, programs: &Programs) -> Self {
        let mut pipelines = Self {
            format,
            quad: QuadVariants::NONE,
            mesh: ClipVariant::NONE,
            image: [ClipVariant::NONE; ShapeForm::ALL.len()],
            curve: ClipVariant::NONE,
            raster: RasterVariants::NONE,
        };
        pipelines.ensure(
            gpu,
            programs,
            &Clipping::ALL.map(|clipping| PipelineCensus::common(clipping, gpu.hidden_fragments())),
        );
        pipelines
    }

    /// Builds what `censuses` ask for and the set lacks, side by side where the backend takes it.
    pub(crate) fn ensure(&mut self, gpu: &Gpu, programs: &Programs, censuses: &[PipelineCensus]) {
        // Asked every frame, and empty on nearly all of them, where it allocates nothing.
        let missing: Vec<(FrameVariant, PipelineAsk)> = censuses
            .iter()
            .flat_map(|census| census.asks().map(|ask| (census.variant, ask)))
            .filter(|&(variant, ask)| !self.variant(ask, variant.slots).is_built(variant.clipping))
            .collect();
        if missing.is_empty() {
            return;
        }
        let build = |&(variant, ask): &(FrameVariant, PipelineAsk)| {
            programs.build(gpu, variant.target(self.format), ask)
        };
        let built = gpu.pipeline_builds().run(&missing, build);
        for ((variant, ask), pipeline) in missing.into_iter().zip(built) {
            self.variant_mut(ask, variant.slots)
                .place(variant.clipping, pipeline);
        }
    }

    const fn variant(&self, ask: PipelineAsk, slots: AtlasSlots) -> &ClipVariant {
        match ask {
            PipelineAsk::Quad(draw) => self.quad.variant(draw, slots.mask),
            PipelineAsk::Mesh => &self.mesh,
            PipelineAsk::Image(form) => &self.image[form as usize],
            PipelineAsk::Curve => &self.curve,
            PipelineAsk::Raster(form) => self.raster.variant(form, slots),
        }
    }

    const fn variant_mut(&mut self, ask: PipelineAsk, slots: AtlasSlots) -> &mut ClipVariant {
        match ask {
            PipelineAsk::Quad(draw) => self.quad.variant_mut(draw, slots.mask),
            PipelineAsk::Mesh => &mut self.mesh,
            PipelineAsk::Image(form) => &mut self.image[form as usize],
            PipelineAsk::Curve => &mut self.curve,
            PipelineAsk::Raster(form) => self.raster.variant_mut(form, slots),
        }
    }

    /// These pipelines as a frame of `variant` binds them, with the format's `effects` the effect
    /// store built and the `atlas` group its raster and shadow draws read pages through.
    pub(crate) const fn for_frame<'a>(
        &'a self,
        variant: FrameVariant,
        effects: &'a [ClipVariant],
        atlas: &'a wgpu::BindGroup,
    ) -> PassPipelines<'a> {
        PassPipelines {
            fmt: self,
            effects,
            variant,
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
    variant: FrameVariant,
    atlas: &'a wgpu::BindGroup,
}

impl<'a> PassPipelines<'a> {
    /// These for draws that name no rounded clip, as the debug overlays' do.
    pub(crate) const fn unclipped(self) -> Self {
        Self {
            variant: FrameVariant {
                clipping: Clipping::Off,
                ..self.variant
            },
            ..self
        }
    }

    pub(crate) const fn quad(self, draw: QuadDraw) -> &'a Pipeline {
        self.fmt
            .quad
            .get(draw, self.variant.clipping, self.variant.slots.mask)
    }

    pub(crate) const fn mesh(self) -> &'a Pipeline {
        self.fmt.mesh.get(self.variant.clipping)
    }

    pub(crate) const fn image(self, form: ShapeForm) -> &'a Pipeline {
        self.fmt.image[form as usize].get(self.variant.clipping)
    }

    pub(crate) const fn curve(self) -> &'a Pipeline {
        self.fmt.curve.get(self.variant.clipping)
    }

    pub(crate) const fn effect(self, key: EffectKey) -> &'a Pipeline {
        self.effects[key.slot()].get(self.variant.clipping)
    }

    pub(crate) const fn raster(self) -> RasterPipelinePair<'a> {
        self.fmt
            .raster
            .pair(self.variant.clipping, self.variant.slots, self.atlas)
    }

    pub(crate) const fn atlas(self) -> &'a wgpu::BindGroup {
        self.atlas
    }
}
