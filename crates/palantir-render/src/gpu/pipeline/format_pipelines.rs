//! [`FormatPipelines`]: every format-dependent `wgpu::RenderPipeline` for one swapchain format, so
//! shaders, buffers and atlases stay shared (an sRGB and an HDR window differ only in which set
//! they bind).

use crate::device::gpu::Gpu;
use crate::device::hidden_fragments::HiddenFragments;
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping, VariantTarget};
use crate::gpu::pipeline::curve_pipeline::CurvePipeline;
use crate::gpu::pipeline::effect_pipeline::EffectPipeline;
use crate::gpu::pipeline::image_pipeline::ImagePipeline;
use crate::gpu::pipeline::mesh_pipeline::MeshPipeline;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, QuadDraws, ShadowEntry};
use crate::gpu::pipeline::quad_pipeline::{QuadPipeline, QuadVariants};
use crate::gpu::pipeline::raster_pipeline::{
    RasterDraws, RasterForm, RasterPipeline, RasterPipelinePair, RasterVariants,
};
use crate::gpu::pipeline::shape_template::TemplateIdxs;
use crate::gpu::resource::build_cell::BuildCell;
use crate::gpu::resource::pipeline_recipe::{Pipeline, PipelineRecipe};
use crate::renderer::render_buffer::effect_draw_row::EffectKey;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::shape_form::ShapeForm;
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
    pub(crate) clipping: Clipping,
    pub(crate) quads: QuadDraws,
    pub(crate) meshes: bool,
    pub(crate) images: [bool; ShapeForm::ALL.len()],
    pub(crate) curves: bool,
    pub(crate) rasters: RasterDraws,
}

/// One pipeline a census asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
            clipping,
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

    /// What the damage overlays draw: solid quads, under no clip whatever the frame's.
    pub(crate) fn overlays() -> Self {
        Self {
            clipping: Clipping::Off,
            quads: QuadDraws::from([QuadDraw::Fill(FillForm::BOX_SOLID)]),
            meshes: false,
            images: [false; ShapeForm::ALL.len()],
            curves: false,
            rasters: RasterDraws::None,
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

impl PipelineAsk {
    /// What few apps draw.
    const RARE: [Self; 4] = [
        Self::Quad(QuadDraw::Fill(FillForm::new(
            ShapeForm::Triangle,
            FillBrush::Gradient,
        ))),
        Self::Image(ShapeForm::Box),
        Self::Image(ShapeForm::Triangle),
        Self::Raster(RasterForm::Spun),
    ];

    /// All a device of `hidden` draws through, in the order a worker builds them: what most apps
    /// draw, with the general shadow, which takes three times as long as any other, last of it,
    /// then the rare.
    fn ahead(hidden: HiddenFragments) -> impl Iterator<Item = Self> {
        const SLOWEST: PipelineAsk = PipelineAsk::Quad(QuadDraw::Shadow(ShadowEntry::General));
        PipelineCensus::common(Clipping::Off, hidden)
            .asks()
            .filter(|&ask| ask != SLOWEST)
            .chain([SLOWEST])
            .chain(Self::RARE)
    }
}

impl Programs {
    fn recipe(&self, target: VariantTarget, ask: PipelineAsk) -> PipelineRecipe {
        match ask {
            PipelineAsk::Quad(draw) => self.quad.recipe(target, draw),
            PipelineAsk::Mesh => self.mesh.recipe(target),
            PipelineAsk::Image(form) => self.image.recipe(target, form),
            PipelineAsk::Curve => self.curve.recipe(target),
            PipelineAsk::Raster(form) => self.raster.recipe(target, form),
        }
    }
}

impl FormatPipelines {
    /// The set of `format`, none of it built.
    pub(crate) fn new(format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            quad: QuadVariants::default(),
            mesh: ClipVariant::default(),
            image: Default::default(),
            curve: ClipVariant::default(),
            raster: RasterVariants::default(),
        }
    }

    /// Builds what most apps draw, both halves of each.
    pub(crate) fn build_common(&self, gpu: &Gpu, programs: &Programs) {
        let hidden = gpu.hidden_fragments();
        self.ensure(
            gpu,
            programs,
            &Clipping::ALL.map(|clipping| PipelineCensus::common(clipping, hidden)),
        );
    }

    /// Queues on `worker` all the set lacks, the rare among them.
    pub(crate) fn build_ahead(&self, gpu: &Gpu, programs: &Programs, worker: &Worker) {
        for ask in PipelineAsk::ahead(gpu.hidden_fragments()) {
            for clipping in Clipping::ALL {
                let cell = self.variant(ask).cell(clipping);
                if cell.get().is_none() {
                    let target = VariantTarget {
                        format: self.format,
                        clipping,
                    };
                    let recipe = programs.recipe(target, ask);
                    let gpu = gpu.clone();
                    cell.build_ahead(worker, move || recipe.build(&gpu));
                }
            }
        }
    }

    /// Builds what `censuses` ask for and the set lacks, side by side where the backend takes it.
    pub(crate) fn ensure(&self, gpu: &Gpu, programs: &Programs, censuses: &[PipelineCensus]) {
        // Asked every frame, and empty on nearly all of them, where it allocates nothing.
        let missing: Vec<(&BuildCell<Pipeline>, PipelineRecipe)> = censuses
            .iter()
            .flat_map(|census| census.asks().map(|ask| (census.clipping, ask)))
            .filter_map(|(clipping, ask)| {
                let cell = self.variant(ask).cell(clipping);
                let target = VariantTarget {
                    format: self.format,
                    clipping,
                };
                cell.get()
                    .is_none()
                    .then(|| (cell, programs.recipe(target, ask)))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        gpu.pipeline_builds().run(&missing, |(cell, recipe)| {
            cell.get_or_build(|| recipe.build(gpu));
        });
    }

    const fn variant(&self, ask: PipelineAsk) -> &ClipVariant {
        match ask {
            PipelineAsk::Quad(draw) => self.quad.variant(draw),
            PipelineAsk::Mesh => &self.mesh,
            PipelineAsk::Image(form) => &self.image[form as usize],
            PipelineAsk::Curve => &self.curve,
            PipelineAsk::Raster(form) => self.raster.variant(form),
        }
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

    pub(crate) fn quad(self, draw: QuadDraw) -> &'a Pipeline {
        self.fmt.quad.get(draw, self.clipping)
    }

    pub(crate) fn mesh(self) -> &'a Pipeline {
        self.fmt.mesh.get(self.clipping)
    }

    pub(crate) fn image(self, form: ShapeForm) -> &'a Pipeline {
        self.fmt.image[form as usize].get(self.clipping)
    }

    pub(crate) fn curve(self) -> &'a Pipeline {
        self.fmt.curve.get(self.clipping)
    }

    pub(crate) fn effect(self, key: EffectKey) -> &'a Pipeline {
        self.effects[key.slot()].get(self.clipping)
    }

    pub(crate) fn raster(self) -> RasterPipelinePair<'a> {
        self.fmt.raster.pair(self.clipping, self.atlas)
    }

    pub(crate) const fn atlas(self) -> &'a wgpu::BindGroup {
        self.atlas
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::hidden_fragments::HiddenFragments;
    use crate::gpu::pipeline::clip_variant::Clipping;
    use crate::gpu::pipeline::format_pipelines::{FormatPipelines, PipelineAsk};

    impl FormatPipelines {
        /// The pipelines built, each half of a variant one.
        pub fn built(&self) -> usize {
            PipelineAsk::ahead(HiddenFragments::Dropped)
                .flat_map(|ask| Clipping::ALL.map(|clipping| self.variant(ask).cell(clipping)))
                .filter(|cell| cell.get().is_some())
                .count()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::device::hidden_fragments::HiddenFragments;
    use crate::gpu::pipeline::format_pipelines::PipelineAsk;
    use crate::gpu::pipeline::quad_pipeline::quad_draw::{QuadDraw, ShadowEntry};
    use crate::gpu::pipeline::raster_pipeline::RasterForm;
    use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
    use crate::renderer::render_buffer::shape_form::ShapeForm;

    /// Every pipeline a device draws through is built ahead, once: what most apps draw, its general
    /// shadow last, then the four few draw. A large fill's core is one only where the device drops
    /// what it hides.
    #[test]
    fn the_worker_builds_what_most_apps_draw_first() {
        let fill = |shape, brush| PipelineAsk::Quad(QuadDraw::Fill(FillForm::new(shape, brush)));
        let shadow = |entry| PipelineAsk::Quad(QuadDraw::Shadow(entry));
        let all = [
            fill(ShapeForm::Box, FillBrush::Solid),
            fill(ShapeForm::Box, FillBrush::Gradient),
            fill(ShapeForm::Triangle, FillBrush::Solid),
            PipelineAsk::Quad(QuadDraw::Core),
            shadow(ShadowEntry::Tables),
            shadow(ShadowEntry::TablesWide),
            PipelineAsk::Mesh,
            PipelineAsk::Image(ShapeForm::Rect),
            PipelineAsk::Curve,
            PipelineAsk::Raster(RasterForm::Flat),
            shadow(ShadowEntry::General),
            fill(ShapeForm::Triangle, FillBrush::Gradient),
            PipelineAsk::Image(ShapeForm::Box),
            PipelineAsk::Image(ShapeForm::Triangle),
            PipelineAsk::Raster(RasterForm::Spun),
        ];
        let ahead = |hidden| PipelineAsk::ahead(hidden).collect::<Vec<_>>();
        assert_eq!(ahead(HiddenFragments::Dropped), all);
        for draw in QuadDraw::ALL {
            assert!(all.contains(&PipelineAsk::Quad(draw)), "{draw:?}");
        }
        for form in ShapeForm::ALL {
            assert!(all.contains(&PipelineAsk::Image(form)), "{form:?}");
        }
        let mut shaded = all.to_vec();
        shaded.remove(3);
        assert_eq!(ahead(HiddenFragments::Shaded), shaded);
    }
}
