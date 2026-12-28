//! GPU side of quads: wgpu pipeline and instance buffer over `&[QuadInstance]`; its shader is
//! `quad.wgsl` and the files `QuadPipeline::SHADER` lists, one a concern.

pub(crate) mod cutout_placements;
pub(crate) mod cutout_plan;
pub(crate) mod cutout_tables;
pub(crate) mod quad_draw;

use crate::device::gpu::Gpu;
#[cfg(feature = "internals")]
use crate::device::hidden_fragments::HiddenFragments;
use crate::gpu::atlas::atlas_textures::AtlasTextures;
use crate::gpu::atlas::page_slots::PageSlots;
use crate::gpu::pipeline::atlas_binding::{ATLAS_GROUP, ATLAS_PAGES};
use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
use crate::gpu::pipeline::format_pipelines::PassPipelines;
use crate::gpu::pipeline::frame_variant::{FrameVariant, VariantTarget};
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacements;
use crate::gpu::pipeline::quad_pipeline::cutout_plan::CutoutPlan;
use crate::gpu::pipeline::quad_pipeline::cutout_tables::CutoutTables;
use crate::gpu::pipeline::quad_pipeline::quad_draw::ShadowEntry;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{DrawInput, QuadDraw, QuadDraws, ShapeCells};
use crate::gpu::pipeline::runs::Runs;
use crate::gpu::pipeline::shape_template::{self, TemplateIdxs};
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::{self, Pipeline, PipelineRecipe, vertex_attr};
use crate::gpu::resource::shader_body::{ShaderBody, ShaderConstant};
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::quad_draw_row::{QuadDrawRows, QuadInstance};
use crate::renderer::render_buffer::shadow_instance::{ShadowInstance, ShadowKind};
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::template_cover::TemplateCover;
use glam::Vec2;
use palantir_core::parts::{FillKind, LoweredShadowGeometry, RgbaF16, wgsl};
use palantir_core::{Rect, Span, Spread};
use std::mem::offset_of;
use std::ops::Range;

const fn draw_label(draw: QuadDraw) -> &'static str {
    match draw {
        QuadDraw::Fill(form) => FILL_LABELS[form.idx() as usize],
        QuadDraw::Core => "palantir.quad.pipeline.box_core",
        QuadDraw::Shadow(ShadowEntry::General) => "palantir.quad.pipeline.shadow",
        QuadDraw::Shadow(ShadowEntry::Tables) => "palantir.quad.pipeline.shadow_tables",
        QuadDraw::Shadow(ShadowEntry::TablesWide) => "palantir.quad.pipeline.shadow_tables_wide",
    }
}

const FILL_LABELS: [&str; FillForm::ALL.len()] = [
    "palantir.quad.pipeline.box_solid",
    "palantir.quad.pipeline.box_gradient",
    "palantir.quad.pipeline.triangle_solid",
    "palantir.quad.pipeline.triangle_gradient",
];

/// Every quad pipeline one swapchain format needs: one per fill form and one for a large fill's
/// core, none of which reads a page, and one per shadow entry and set of open mask-page slots its
/// cutout tables lie on.
#[derive(Debug)]
pub struct QuadVariants {
    fills: [ClipVariant; FillForm::ALL.len()],
    core: ClipVariant,
    /// By [`ShadowEntry`], then the open mask slots' [`PageSlots::idx`]. Every entry reads the
    /// baked cutouts ([`CutoutTables`]), the general one for a shadow whose corners mix tabled
    /// and untabled; apart from `fs` to keep the blur integral out of other quads.
    shadows: [[ClipVariant; PageSlots::COUNT]; ShadowEntry::COUNT],
}

impl QuadVariants {
    pub(crate) const NONE: Self = Self {
        fills: [const { ClipVariant::NONE }; FillForm::ALL.len()],
        core: ClipVariant::NONE,
        shadows: [const { [const { ClipVariant::NONE }; PageSlots::COUNT] }; ShadowEntry::COUNT],
    };

    pub(super) const fn variant(&self, draw: QuadDraw, slots: PageSlots) -> &ClipVariant {
        match draw {
            QuadDraw::Fill(form) => &self.fills[form.idx() as usize],
            QuadDraw::Core => &self.core,
            QuadDraw::Shadow(entry) => &self.shadows[entry as usize][slots.idx()],
        }
    }

    pub(super) const fn variant_mut(
        &mut self,
        draw: QuadDraw,
        slots: PageSlots,
    ) -> &mut ClipVariant {
        match draw {
            QuadDraw::Fill(form) => &mut self.fills[form.idx() as usize],
            QuadDraw::Core => &mut self.core,
            QuadDraw::Shadow(entry) => &mut self.shadows[entry as usize][slots.idx()],
        }
    }

    /// The pipeline a quad of `draw` draws through, which the frame's census built.
    pub(crate) const fn get(
        &self,
        draw: QuadDraw,
        clipping: Clipping,
        slots: PageSlots,
    ) -> &Pipeline {
        self.variant(draw, slots).get(clipping)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct QuadRun {
    pub(crate) draw: QuadDraw,
    pub(crate) instances: Span,
}

/// What a frame draws through the quad pipeline besides its quads, laid out after them in the one
/// instance stream. Refused: a buffer per kind, four in all, and a one-quad buffer that kept its
/// quad across frames, so a frame that forgot its pre-clear drew the last one's.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuadExtras<'a> {
    /// The partial repaint's pre-clear, drawn first inside each damage scissor so `LoadOp::Load`
    /// leaks no last-frame AA fringe.
    pub(crate) clear: Option<QuadInstance>,
    pub(crate) dim: Option<QuadInstance>,
    pub(crate) outlines: &'a [QuadInstance],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ExtraSpans {
    clear: Option<u32>,
    dim: Option<u32>,
    outlines: Span,
}

impl ExtraSpans {
    /// Lays `extras` into `tail`, which follows `base` quads, as clear, dim, outlines. An absent
    /// extra takes no instance.
    fn lay(base: u32, extras: QuadExtras<'_>, tail: &mut Vec<QuadInstance>) -> Self {
        let QuadExtras {
            clear,
            dim,
            outlines,
        } = extras;
        tail.clear();
        let mut push = |items: &[QuadInstance]| {
            let span = Span::new(base + tail.len() as u32, items.len() as u32);
            tail.extend_from_slice(items);
            span
        };
        Self {
            clear: clear.map(|quad| push(&[quad]).start),
            dim: dim.map(|quad| push(&[quad]).start),
            outlines: push(outlines),
        }
    }
}

/// The partial repaint's pre-clear: full-viewport, opaque `color`, no border or rounding.
pub(crate) fn pre_clear(viewport: Vec2, color: RgbaF16) -> QuadInstance {
    debug_assert!(
        color.is_opaque(),
        "a translucent pre-clear blends over last frame"
    );
    QuadInstance {
        fill: color,
        ..QuadInstance::of_rect(Rect::new(0.0, 0.0, viewport.x, viewport.y))
    }
}

#[doc(hidden)]
#[derive(Debug)]
pub struct QuadPipeline {
    instance_buffer: DynamicBuffer<QuadInstance>,
    draws: Vec<QuadDraw>,
    taken: QuadDraws,
    tail: Vec<QuadInstance>,
    extras: ExtraSpans,
    shader: wgpu::ShaderModule,
    /// The main pass's shared layout, which fills and shadows build over
    /// ([`AtlasGroup::pipeline_layout`](crate::gpu::pipeline::atlas_binding::AtlasGroup::pipeline_layout)).
    layout: wgpu::PipelineLayout,
    cutouts: CutoutTables,
    /// How shadows draw (`vs_shadow`): [`ShapeCells::OneQuad`] only in internals.
    shadow_cells: ShapeCells,
    /// How the forms draw (`vs_template`): [`ShapeCells::OneQuad`] only in internals.
    shape_cells: ShapeCells,
}

#[doc(hidden)]
impl QuadPipeline {
    pub const SHADER: ShaderBody = ShaderBody {
        label: "palantir.quad.shader",
        wgsl: include_str!("quad.wgsl"),
        includes: &[
            wgsl::FRAME,
            ATLAS_PAGES,
            wgsl::GRADIENT_LUT,
            wgsl::GRADIENT_FILL,
            include_str!("paint.wgsl"),
            wgsl::SHAPE_TEMPLATE,
            include_str!("template.wgsl"),
            include_str!("reference.wgsl"),
            include_str!("shadow.wgsl"),
            include_str!("cutout_bake.wgsl"),
        ],
        constants: SHADER_CONSTANTS,
    };

    pub(crate) fn draw_clear<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipeline: &'a Pipeline,
        idxs: &'a TemplateIdxs,
    ) {
        let at = self
            .extras
            .clear
            .expect("a frame that pre-clears uploads its clear quad");
        self.draw_boxes(rec, pipeline, idxs, at..at + 1);
    }

    pub(crate) fn draw_boxes<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipeline: &'a Pipeline,
        idxs: &'a TemplateIdxs,
        instances: Range<u32>,
    ) {
        self.bind(rec, pipeline);
        self.draw_shapes(
            rec,
            idxs,
            self.shape_cells,
            FillForm::BOX_SOLID.shape(),
            instances,
        );
    }

    fn draw_shapes<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        idxs: &'a TemplateIdxs,
        cells: ShapeCells,
        form: ShapeForm,
        instances: Range<u32>,
    ) {
        match cells {
            ShapeCells::Template => {
                idxs.draw(rec, form, TemplateCover::Whole, instances);
            }
            #[cfg(feature = "internals")]
            ShapeCells::OneQuad => rec.draw(0..4, instances),
        }
    }

    fn bind<'a>(&'a self, rec: &mut PassRecorder<'a>, pipeline: &'a Pipeline) {
        rec.pipeline(pipeline);
        rec.vertex(0, &self.instance_buffer.buffer);
    }

    pub(crate) const fn dim(&self) -> Range<u32> {
        let at = self
            .extras
            .dim
            .expect("a frame that dims uploads its dim quad");
        at..at + 1
    }

    pub(crate) const fn outlines(&self) -> Range<u32> {
        self.extras.outlines.u32_range()
    }

    pub(crate) fn new(gpu: &Gpu, layout: &wgpu::PipelineLayout) -> Self {
        let shader = Self::SHADER.module(gpu);
        let cutouts = CutoutTables::new(gpu, &shader);

        let instance_buffer =
            DynamicBuffer::<QuadInstance>::vertex(gpu, "palantir.quad.instances", 256);

        Self {
            instance_buffer,
            draws: Vec::new(),
            taken: QuadDraws::default(),
            tail: Vec::new(),
            extras: ExtraSpans::default(),
            shader,
            layout: layout.clone(),
            cutouts,
            shadow_cells: ShapeCells::Template,
            shape_cells: ShapeCells::Template,
        }
    }

    /// The half of `draw`'s pipeline `target` binds.
    pub(super) fn build(&self, gpu: &Gpu, target: VariantTarget, draw: QuadDraw) -> Pipeline {
        let VariantTarget {
            format,
            variant: FrameVariant { clipping, slots },
        } = target;
        let instance = [Some(INSTANCE_LAYOUT)];
        let label = draw_label(draw);
        match draw {
            QuadDraw::Fill(form) => clipping.build(
                gpu,
                &PipelineRecipe {
                    vertex_entry: match self.shape_cells {
                        ShapeCells::Template => "vs_template",
                        #[cfg(feature = "internals")]
                        ShapeCells::OneQuad => "vs",
                    },
                    fragment_entry: match self.shape_cells {
                        ShapeCells::Template => "fs_template",
                        #[cfg(feature = "internals")]
                        ShapeCells::OneQuad => "fs",
                    },
                    constants: &[
                        ("SHAPE_FORM", f64::from(form.shape() as u32)),
                        ("FILL_BRUSH", f64::from(form.brush() as u32)),
                    ],
                    vertex_buffers: &instance,
                    topology: self.shape_cells.topology(),
                    ..PipelineRecipe::color(label, &self.shader, &self.layout, format)
                },
            ),
            QuadDraw::Core => {
                let form = FillForm::BOX_SOLID;
                clipping.build(
                    gpu,
                    &PipelineRecipe {
                        vertex_entry: "vs_template",
                        fragment_entry: "fs_core",
                        constants: &[
                            ("SHAPE_FORM", f64::from(form.shape() as u32)),
                            ("FILL_BRUSH", f64::from(form.brush() as u32)),
                        ],
                        vertex_buffers: &instance,
                        blend: None,
                        ..PipelineRecipe::color(label, &self.shader, &self.layout, format)
                    },
                )
            }
            QuadDraw::Shadow(entry) => {
                let (fragment_entry, series) = match entry {
                    ShadowEntry::General => ("fs_shadow", false),
                    ShadowEntry::Tables => ("fs_shadow_tables", false),
                    ShadowEntry::TablesWide => ("fs_shadow_tables", true),
                };
                clipping.build(
                    gpu,
                    &PipelineRecipe {
                        vertex_entry: "vs_shadow",
                        fragment_entry,
                        constants: &[
                            (
                                "SHADOW_TEMPLATE",
                                f64::from(u8::from(self.shadow_cells == ShapeCells::Template)),
                            ),
                            ("TABLES_SERIES", f64::from(u8::from(series))),
                            slots.mask_constant(),
                        ],
                        vertex_buffers: &[
                            Some(SHADOW_INSTANCE_LAYOUT),
                            Some(CutoutTables::CORNER_LAYOUT),
                        ],
                        topology: self.shadow_cells.topology(),
                        ..PipelineRecipe::color(label, &self.shader, &self.layout, format)
                    },
                )
            }
        }
    }

    pub(crate) fn upload(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        quads: &QuadDrawRows,
        cutouts: &CutoutPlan,
        extras: QuadExtras<'_>,
    ) {
        self.extras = ExtraSpans::lay(quads.len() as u32, extras, &mut self.tail);
        debug_assert!(
            quads
                .key()
                .iter()
                .zip(quads.instance())
                .all(|(key, quad)| key.holds_shape(&quad.header)),
            "a box quad left its points or its depth at their default (`QuadInstance::of_rect`)"
        );
        debug_assert!(
            self.tail.iter().all(|quad| quad.header.is_box()),
            "an extra is a box (`QuadInstance::of_rect`)"
        );
        self.instance_buffer
            .upload_parts(ctx, &[quads.instance(), &self.tail]);
        self.taken = quad_draw::fill(
            &mut self.draws,
            DrawInput {
                quads,
                entries: cutouts.entries(),
                shadow_cells: self.shadow_cells,
                hidden: match self.shape_cells {
                    ShapeCells::Template => ctx.gpu.hidden_fragments(),
                    // One quad has no interior to draw apart.
                    #[cfg(feature = "internals")]
                    ShapeCells::OneQuad => HiddenFragments::Shaded,
                },
            },
        );
    }

    pub(crate) const fn taken(&self) -> QuadDraws {
        self.taken
    }

    /// Uploads the shadows' corner stream and bakes the tables `cutouts` plans into `atlas`'s mask
    /// pages where `placements` notes them unbaked, after the pool's commit and before the main
    /// pass reads them.
    pub(crate) fn prepare_cutouts(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        cutouts: &CutoutPlan,
        placements: &mut CutoutPlacements,
        atlas: &AtlasTextures,
    ) {
        self.cutouts.prepare(ctx, cutouts, placements, atlas);
    }

    /// Drop the target the cutouts bake through, as the system runs short of memory.
    pub(crate) fn purge(&mut self) {
        self.cutouts.purge();
    }

    pub(crate) fn runs(&self, instances: Span) -> Runs<impl Fn(u32) -> QuadDraw + '_> {
        Runs::new(instances, |i| self.draws[i as usize])
    }

    /// Binds the pipeline `run`'s draw picks and the groups it reads past the frame group, and
    /// draws it through `idxs`; a shadow reads the cutout tables and draws its rim around the
    /// hole (`vs_shadow`).
    pub(crate) fn draw_run<'a>(
        &'a self,
        rec: &mut PassRecorder<'a>,
        pipelines: PassPipelines<'a>,
        idxs: &'a TemplateIdxs,
        run: QuadRun,
    ) {
        let QuadRun { draw, instances } = run;
        if instances.len == 0 {
            return;
        }
        self.bind(rec, pipelines.quad(draw));
        let instances = instances.u32_range();
        match draw {
            // One by one: the next core paints over this one's rim.
            QuadDraw::Core => {
                let rim = pipelines.quad(QuadDraw::Fill(FillForm::BOX_SOLID));
                for at in instances {
                    self.bind(rec, pipelines.quad(QuadDraw::Core));
                    idxs.draw_interior(rec, at..at + 1);
                    self.bind(rec, rim);
                    idxs.draw(rec, ShapeForm::Box, TemplateCover::Rim, at..at + 1);
                }
            }
            QuadDraw::Fill(form) => {
                self.draw_shapes(rec, idxs, self.shape_cells, form.shape(), instances);
            }
            QuadDraw::Shadow(_) => {
                self.cutouts.bind(rec, pipelines.atlas());
                self.draw_shapes(rec, idxs, self.shadow_cells, ShapeForm::Box, instances);
            }
        }
    }
}

const QUAD_INSTANCE_ATTRS: [wgpu::VertexAttribute; 12] = {
    let h = shape_template::HEADER_ATTRS;
    let at = shape_template::HEADER_LOCATIONS;
    [
        h[0],
        h[1],
        h[2],
        h[3],
        h[4],
        h[5],
        vertex_attr(
            at,
            wgpu::VertexFormat::Uint32x2,
            offset_of!(QuadInstance, fill),
        ),
        vertex_attr(
            at + 1,
            wgpu::VertexFormat::Uint32x2,
            offset_of!(QuadInstance, border_color),
        ),
        vertex_attr(
            at + 2,
            wgpu::VertexFormat::Float32,
            offset_of!(QuadInstance, border_width),
        ),
        vertex_attr(
            at + 3,
            wgpu::VertexFormat::Uint32,
            offset_of!(QuadInstance, fill_kind),
        ),
        vertex_attr(
            at + 4,
            wgpu::VertexFormat::Uint32,
            offset_of!(QuadInstance, fill_lut_row),
        ),
        vertex_attr(
            at + 5,
            wgpu::VertexFormat::Uint32x2,
            offset_of!(QuadInstance, fill_axis),
        ),
    ]
};

const _: () = assert!(offset_of!(QuadInstance, header) == 0);

const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<QuadInstance>(),
    wgpu::VertexStepMode::Instance,
    &QUAD_INSTANCE_ATTRS,
);

/// A shadow's header, then its own lanes, over the same stream at the same stride; the cutout
/// tables follow at the next location (`CutoutTables::CORNER_LAYOUT`).
const SHADOW_INSTANCE_ATTRS: [wgpu::VertexAttribute; 9] = {
    let h = shape_template::HEADER_ATTRS;
    let at = shape_template::HEADER_LOCATIONS;
    [
        h[0],
        h[1],
        h[2],
        h[3],
        h[4],
        h[5],
        vertex_attr(
            at,
            wgpu::VertexFormat::Uint32x2,
            offset_of!(ShadowInstance, color),
        ),
        vertex_attr(
            at + 1,
            wgpu::VertexFormat::Uint32,
            offset_of!(ShadowInstance, kind),
        ),
        vertex_attr(
            at + 2,
            wgpu::VertexFormat::Uint32x2,
            offset_of!(ShadowInstance, geometry),
        ),
    ]
};

const SHADOW_INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = pipeline_recipe::vertex_layout(
    size_of::<ShadowInstance>(),
    wgpu::VertexStepMode::Instance,
    &SHADOW_INSTANCE_ATTRS,
);

const SHADER_CONSTANTS: &[ShaderConstant] = &[
    ShaderConstant::uint("ATLAS_GROUP", ATLAS_GROUP),
    ShaderConstant::uint("FILL_TAG_MASK", FillKind::TAG_MASK),
    ShaderConstant::uint("SPREAD_SHIFT", FillKind::SPREAD_SHIFT),
    ShaderConstant::uint("SPREAD_MASK", FillKind::SPREAD_MASK),
    ShaderConstant::uint("FILL_LINEAR", FillKind::TAG_LINEAR),
    ShaderConstant::uint("FILL_RADIAL", FillKind::TAG_RADIAL),
    ShaderConstant::uint("SHADOW_DROP", ShadowKind::DROP.bits()),
    ShaderConstant::uint("SHADOW_INSET", ShadowKind::INSET.bits()),
    ShaderConstant::uint("SHAPE_FORM_TRIANGLE", ShapeForm::Triangle as u32),
    ShaderConstant::uint("FILL_BRUSH_GRADIENT", FillBrush::Gradient as u32),
    shape_template::CONSTANT,
    // `Pad` isn't pinned: it is `palantir_apply_spread`'s fallback, also right for unknown modes.
    ShaderConstant::uint("SPREAD_REPEAT", Spread::Repeat as u32),
    ShaderConstant::uint("SPREAD_REFLECT", Spread::Reflect as u32),
    ShaderConstant::float("SHADOW_REACH_SIGMAS", LoweredShadowGeometry::REACH_SIGMAS),
    ShaderConstant::float("CUTOUT_MIN_SIGMA", CutoutPlan::MIN_SIGMA),
    ShaderConstant::float("FILTER_SERIES_MIN_SIGMA", CutoutPlan::SERIES_MIN_SIGMA),
    ShaderConstant::float("CUTOUT_TEXELS_PER_SIGMA", CutoutPlan::TEXELS_PER_SIGMA),
    ShaderConstant::uint("CUTOUT_COORD_BITS", CutoutPlan::COORD_BITS),
    ShaderConstant::uint("CUTOUT_SIDE_SHIFT", CutoutPlan::SIDE_SHIFT),
    ShaderConstant::uint("CUTOUT_PAGE_SHIFT", CutoutPlan::PAGE_SHIFT),
    ShaderConstant::uint("NO_CUTOUT_TABLE", CutoutPlan::NONE),
    ShaderConstant::uint("CUTOUT_NODES", CutoutPlan::SHADED_NODES),
    ShaderConstant::uint("CUTOUT_BAKE_NODES", CutoutPlan::BAKED_NODES),
];

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
    use crate::gpu::pipeline::quad_pipeline::quad_draw::ShapeCells;
    use crate::gpu::resource::staging_target::StagingTarget;

    impl QuadPipeline {
        pub(crate) const fn cutout_staging(&self) -> &StagingTarget {
            self.cutouts.staging()
        }

        /// Draws every shadow as one quad of the full form, the reference the template is compared
        /// with. Affects variants built afterwards.
        pub(crate) const fn disable_shadow_template(&mut self) {
            self.shadow_cells = ShapeCells::OneQuad;
        }

        /// Draws every box, circle and triangle as one quad that measures its distance at each
        /// pixel, the reference the template is compared with. Affects variants built afterwards.
        pub(crate) const fn disable_shape_template(&mut self) {
            self.shape_cells = ShapeCells::OneQuad;
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::gpu::Gpu;
    use crate::gpu::atlas::page_slots::PageSlots;
    use crate::gpu::pipeline::clip_variant::Clipping;
    use crate::gpu::pipeline::frame_variant::{FrameVariant, VariantTarget};
    use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
    use crate::gpu::pipeline::quad_pipeline::{QuadPipeline, QuadVariants};

    impl QuadVariants {
        pub const fn is_built(&self, draw: QuadDraw, clipping: Clipping, slots: PageSlots) -> bool {
            self.variant(draw, slots).is_built(clipping)
        }
    }

    impl QuadPipeline {
        /// Builds `draw`'s half where `variants` lacks it, with no backend around it.
        pub fn ensure_draw(
            &self,
            variants: &mut QuadVariants,
            gpu: &Gpu,
            target: VariantTarget,
            draw: QuadDraw,
        ) {
            let FrameVariant { clipping, slots } = target.variant;
            let variant = variants.variant_mut(draw, slots.mask);
            if !variant.is_built(clipping) {
                variant.place(clipping, self.build(gpu, target, draw));
            }
        }
    }
}

#[cfg(test)]
mod tests;
