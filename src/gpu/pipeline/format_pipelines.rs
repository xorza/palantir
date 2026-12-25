//! [`FormatPipelines`]: every format-dependent `wgpu::RenderPipeline` for one swapchain format, so
//! shaders, buffers and atlases stay shared (an sRGB and an HDR window differ only in which set
//! they bind).

use crate::gpu::device::gpu::Gpu;
use crate::gpu::pipeline::atlas_binding::AtlasSlots;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::curve_pipeline::CurvePipeline;
use crate::gpu::pipeline::effect_pipeline::EffectPipeline;
use crate::gpu::pipeline::frame_variant::FrameVariant;
use crate::gpu::pipeline::image_pipeline::ImagePipeline;
use crate::gpu::pipeline::mesh_pipeline::MeshPipeline;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, QuadDraws};
use crate::gpu::pipeline::quad_pipeline::{QuadPipeline, QuadVariants};
use crate::gpu::pipeline::raster_pipeline::{
    RasterDraws, RasterPipeline, RasterPipelinePair, RasterVariants,
};
use crate::gpu::pipeline::shape_template::TemplateIdxs;
use crate::gpu::resource::pipeline_recipe::Pipeline;
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::shape_form::ShapeForm;

/// All render pipelines for one swapchain format, keyed in the backend by
/// [`TargetFormat`](crate::gpu::texel::TargetFormat).
///
/// Each is built on the first frame whose census asks for it ([`Self::ensure`]); [`Self::new`]
/// builds what nearly every frame draws, each in its half that takes no clip. A backdrop's forms,
/// a shadow's forms and the halves that take rounded clips wait for a frame that draws one: an
/// app with none pays for none.
#[derive(Debug)]
pub(crate) struct FormatPipelines {
    format: wgpu::TextureFormat,
    pub(crate) quad: QuadVariants,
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

impl PipelineCensus {
    fn common() -> Self {
        Self {
            variant: FrameVariant {
                clipping: Clipping::Off,
                slots: AtlasSlots::FIRST,
            },
            quads: QuadDraws::from([
                QuadDraw::Fill(FillForm::BOX_SOLID),
                QuadDraw::Fill(FillForm::new(ShapeForm::Box, FillBrush::Gradient)),
                QuadDraw::Fill(FillForm::new(ShapeForm::Triangle, FillBrush::Solid)),
            ]),
            meshes: true,
            images: [true, false, false],
            curves: true,
            rasters: RasterDraws::Flat,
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
        pipelines.ensure(gpu, programs, PipelineCensus::common());
        pipelines
    }

    pub(crate) fn ensure(&mut self, gpu: &Gpu, programs: &Programs, census: PipelineCensus) {
        let target = census.variant.target(self.format);
        for draw in census.quads.iter() {
            programs.quad.ensure_draw(&mut self.quad, gpu, target, draw);
        }
        if census.meshes {
            programs.mesh.ensure(&mut self.mesh, gpu, target);
        }
        for (form, wanted) in ShapeForm::ALL.into_iter().zip(census.images) {
            if wanted {
                programs
                    .image
                    .ensure(&mut self.image[form as usize], gpu, target, form);
            }
        }
        if census.curves {
            programs.curve.ensure(&mut self.curve, gpu, target);
        }
        programs
            .raster
            .ensure(&mut self.raster, gpu, target, census.rasters);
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
