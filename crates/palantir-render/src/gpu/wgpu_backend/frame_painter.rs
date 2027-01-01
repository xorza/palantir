//! [`FramePainter`]: the passes of one frame, recorded over the backend's uploads.

use crate::gpu::backdrop::backdrop_blur::TargetSource;
use crate::gpu::frame::debug_overlay::OverlayDraw;
use crate::gpu::frame::frame_passes::{PassStep, TargetKind};
use crate::gpu::frame::gpu_timings::{BackdropPhase, GpuTimings, Mark};
use crate::gpu::frame::main_segment::MainSegment;
use crate::gpu::frame::schedule::ColorLoad;
use crate::gpu::frame::schedule::{RenderStep, RunSpan, Schedule};
use crate::gpu::pipeline::atlas_binding::ATLAS_GROUP;
use crate::gpu::pipeline::effect_pipeline::EffectBatch;
use crate::gpu::pipeline::format_pipelines::PassPipelines;
use crate::gpu::pipeline::image_pipeline::{ImageBatch, ImageTextures};
use crate::gpu::pipeline::mesh_pipeline::MeshBatch;
use crate::gpu::pipeline::pass_recorder::PassRecorder;
use crate::gpu::pipeline::quad_pipeline::QuadRun;
use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
use crate::gpu::pipeline::viewport_push::ViewportPush;
use crate::gpu::resource::color_pass;
use crate::gpu::surface::backbuffer::Backbuffer;
use crate::gpu::surface::damage_canvas::DamageCanvas;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::{DrawRun, Lane};
use crate::renderer::render_buffer::fill_form::FillForm;
use crate::renderer::render_buffer::paint_tier::PaintTier;
use crate::renderer::repaint_scissors::{PartialScissors, RepaintScissors};
use glam::UVec2;
use palantir_core::BatchKind;
use palantir_core::parts::{KindId, PassCounts, URect, tracy, wgsl};
use std::time::{Duration, Instant};

/// Where a frame's main pass paints, with what it paints through, built once per frame: the
/// plan derives from its kind ([`FrameShape::target`](crate::gpu::frame::frame_passes::FrameShape::target)), and each step reads its own resources.
/// Refused: the shape as bools beside an `Option` per resource, which each step took back out
/// with an `expect`.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameTarget<'a> {
    Direct {
        view: &'a wgpu::TextureView,
        texture: &'a wgpu::Texture,
    },
    Backbuffer {
        backbuffer: &'a Backbuffer,
        /// What the frame's blurs read it through; `None` where no frame blurred from it.
        blur_source: Option<&'a TargetSource>,
    },
    /// A partial frame's damage into a canvas at surface pixel `origin`, then each of `rects` into
    /// the backbuffer, then onto the target.
    Canvas {
        canvas: &'a DamageCanvas,
        backbuffer: &'a Backbuffer,
        origin: UVec2,
        rects: &'a PartialScissors,
    },
}

impl<'a> FrameTarget<'a> {
    pub(super) const fn kind(self) -> TargetKind {
        match self {
            Self::Direct { .. } => TargetKind::Direct,
            Self::Backbuffer { .. } => TargetKind::Backbuffer,
            Self::Canvas { .. } => TargetKind::Canvas,
        }
    }

    const fn color_view(self) -> &'a wgpu::TextureView {
        match self {
            Self::Direct { view, .. } => view,
            Self::Backbuffer { backbuffer, .. } => backbuffer.view(),
            Self::Canvas { canvas, .. } => canvas.view(),
        }
    }

    /// The texture [`Self::color_view`] views, which a backdrop's capture copies out of.
    const fn color(self) -> &'a wgpu::Texture {
        match self {
            Self::Direct { texture, .. } => texture,
            Self::Backbuffer { backbuffer, .. } => backbuffer.texture(),
            Self::Canvas { canvas, .. } => canvas.texture(),
        }
    }

    const fn origin(self) -> UVec2 {
        match self {
            Self::Direct { .. } | Self::Backbuffer { .. } => UVec2::ZERO,
            Self::Canvas { origin, .. } => origin,
        }
    }

    const fn backbuffer(self) -> Option<&'a Backbuffer> {
        match self {
            Self::Direct { .. } => None,
            Self::Backbuffer { backbuffer, .. } | Self::Canvas { backbuffer, .. } => {
                Some(backbuffer)
            }
        }
    }

    const fn blur_source(self) -> Option<&'a TargetSource> {
        match self {
            Self::Backbuffer { blur_source, .. } => blur_source,
            Self::Direct { .. } | Self::Canvas { .. } => None,
        }
    }
}

/// What recording the main pass cost, and the calls it recorded.
#[derive(Clone, Copy, Debug)]
pub(super) struct MainPassRecord {
    pub(super) cpu: Duration,
    pub(super) counts: PassCounts,
}

/// One pass of the main pass: its place among them, the runs it draws and how it opens.
#[derive(Clone, Copy, Debug)]
struct Segment {
    segment: MainSegment,
    runs: RunSpan,
    load: ColorLoad,
}

/// What one pass's draws record through, with the timings each batch marks.
#[derive(Debug)]
struct DrawCtx<'a, 'p> {
    rec: &'p mut PassRecorder<'a>,
    timings: &'p mut GpuTimings,
}

impl DrawCtx<'_, '_> {
    /// Record `body`, a batch of `kind`, under its timing mark and its debug group.
    fn batch(&mut self, kind: BatchKind, body: impl FnOnce(&mut Self)) {
        self.timings.mark(self.rec, kind);
        self.rec.push_marker(kind.label());
        body(self);
        self.rec.pop_marker();
    }
}

/// The backend read, and what the frame fixes for all of its passes: built by
/// [`WgpuBackend::submit`] once the uploads are in.
#[derive(Debug)]
pub(super) struct FramePainter<'a> {
    pub(super) backend: &'a WgpuBackend,
    pub(super) pipelines: PassPipelines<'a>,
    pub(super) effect_kinds: &'a [KindId],
    pub(super) blit: &'a wgpu::RenderPipeline,
    pub(super) buffer: &'a RenderBuffer,
    /// The surface's, which every pass but a main pass on a damage canvas pushes as it is.
    pub(super) viewport: ViewportPush,
    /// What the main pass paints into, whose texture a backdrop's capture copies out of; a damage
    /// canvas moves the viewport and every scissor by its origin.
    pub(super) target: FrameTarget<'a>,
    /// What the backbuffer is put out on.
    pub(super) out: RenderTarget<'a>,
    /// `Some` where a pass writes `out` itself.
    pub(super) surface_view: Option<&'a wgpu::TextureView>,
    pub(super) clear: wgpu::Color,
    pub(super) scissors: &'a RepaintScissors,
}

impl<'a> FramePainter<'a> {
    /// Record the passes [`FramePasses`](crate::gpu::frame::frame_passes::FramePasses) planned.
    pub(super) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timings: &mut GpuTimings,
    ) -> MainPassRecord {
        let backend = self.backend;
        let mut main_pass_cpu = Duration::ZERO;
        let mut counts = PassCounts::ZERO;
        for &step in backend.passes.steps() {
            match step {
                PassStep::Dim => self.run_dim_pass(encoder),
                PassStep::Main {
                    segment,
                    runs,
                    load,
                } => {
                    let started = Instant::now();
                    counts.add(self.run_main_segment(
                        Segment {
                            segment,
                            runs,
                            load,
                        },
                        encoder,
                        &mut *timings,
                    ));
                    main_pass_cpu += started.elapsed();
                }
                PassStep::Break { at } => {
                    let breaks = &backend.backdrops.breaks()[at];
                    let mark = |phase| Mark::Backdrop { at, phase };
                    let source = self.target.blur_source();
                    timings.encoder_mark(encoder, mark(BackdropPhase::CaptureStart));
                    if source.is_none() {
                        let color = self.target.color();
                        backend.backdrops.copy_break(encoder, breaks, color);
                    }
                    timings.encoder_mark(encoder, mark(BackdropPhase::BlurStart));
                    backend.backdrops.blur_break(
                        encoder,
                        breaks,
                        source,
                        &backend.atlases.textures,
                    );
                    timings.encoder_mark(encoder, mark(BackdropPhase::BlurEnd));
                }
                PassStep::CanvasOut => {
                    let FrameTarget::Canvas {
                        canvas,
                        backbuffer,
                        origin,
                        rects,
                    } = self.target
                    else {
                        unreachable!("the plan copies a canvas out only from a canvas");
                    };
                    for rect in rects {
                        canvas.copy_into(encoder, backbuffer.texture(), rect, origin);
                    }
                }
                PassStep::BackbufferOut => {
                    let backbuffer = self
                        .target
                        .backbuffer()
                        .expect("the plan puts a backbuffer out only through one");
                    timings.encoder_mark(encoder, Mark::CopyOutStart);
                    backbuffer.present_onto(
                        encoder,
                        self.out,
                        self.blit,
                        backend.gpu.backbuffer_out(),
                    );
                    timings.encoder_mark(encoder, Mark::CopyOutEnd);
                }
                PassStep::Overlay => {
                    let view = self.surface_view.expect("the outline writes the target");
                    self.run_overlay_pass(view, encoder);
                }
            }
        }
        MainPassRecord {
            cpu: main_pass_cpu,
            counts,
        }
    }

    /// Full-viewport pass drawing a translucent black quad over the backbuffer when `dim_undamaged`
    /// is on, in a pass of its own before the partial passes.
    fn run_dim_pass(&self, encoder: &mut wgpu::CommandEncoder) {
        let pass = color_pass::begin(
            encoder,
            "palantir.renderer.dim.pass",
            self.target.color_view(),
            wgpu::LoadOp::Load,
        );
        self.overlay_draw()
            .quads(pass, self.backend.programs.quad.dim());
    }

    fn overlay_draw(&self) -> OverlayDraw<'a> {
        let backend = self.backend;
        let pipelines = self.pipelines.unclipped();
        OverlayDraw {
            quad: &backend.programs.quad,
            pipeline: pipelines.quad(QuadDraw::Fill(FillForm::BOX_SOLID)),
            idxs: &backend.programs.idxs,
            frame_group: backend.frame_group.group(),
            atlas: pipelines.atlas(),
            viewport: self.viewport,
        }
    }

    /// One pass of the main pass: its runs, walked once per repaint scissor (once, unscissored,
    /// on Full). The scissors are disjoint ([`RepaintScissors::new`]), as a later pass paints over
    /// what the one before it left. Timestamps open with the first pass and close with the last,
    /// the breaks between count in no category, and each pass adds its pipeline statistics.
    fn run_main_segment(
        &self,
        segment: Segment,
        encoder: &mut wgpu::CommandEncoder,
        timings: &mut GpuTimings,
    ) -> PassCounts {
        tracy::zone!();
        let Segment {
            segment,
            runs,
            load,
        } = segment;
        let origin = self.target.origin();
        let canvas = self.target.kind() == TargetKind::Canvas;
        let load_op = match load {
            ColorLoad::Clear => wgpu::LoadOp::Clear(self.clear),
            ColorLoad::Load => wgpu::LoadOp::Load,
        };
        // The descriptor covers basic mode; with `TIMESTAMP_QUERY_INSIDE_PASSES` we write inline
        // via `segment_begin` / `segment_end` for one gap-free stream.
        let timestamp_writes = timings.pass_writes(segment);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("palantir.renderer.main.pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: self.target.color_view(),
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        timings.segment_begin(&mut pass, segment);
        if canvas {
            // The surface's viewport, moved so its `origin` lands on the canvas's pixel 0: the
            // same clip space as on the backbuffer, a whole number of pixels away.
            let size = self.viewport.size;
            pass.set_viewport(
                -(origin.x as f32),
                -(origin.y as f32),
                size.x,
                size.y,
                0.0,
                1.0,
            );
        }
        // One for the pass: what a scissor replay leaves bound stays bound for the next, the frame
        // group first of all, which every pipeline of the pass reads at the same slot.
        let mut rec = PassRecorder::new(pass, self.viewport.with_origin(origin));
        rec.group(wgsl::FRAME_GROUP, self.backend.frame_group.group());
        let mut ctx = DrawCtx {
            rec: &mut rec,
            timings: &mut *timings,
        };
        let schedule = |damage_scissor| Schedule {
            buffer: self.buffer,
            damage_scissor,
            runs,
            load,
        };
        match self.scissors {
            RepaintScissors::Full => self.render_runs(&mut ctx, schedule(None)),
            RepaintScissors::Partial(rects) => {
                for r in rects {
                    self.render_runs(&mut ctx, schedule(Some(r)));
                }
            }
        }
        timings.segment_end(&mut rec, segment);
        rec.counts()
    }

    /// Dispatch each step of `schedule` ([`Schedule::steps`]) to the pass; ordering lives in the
    /// schedule module so tests assert it without a GPU.
    fn render_runs(&self, ctx: &mut DrawCtx<'a, '_>, schedule: Schedule<'a>) {
        tracy::zone!();
        let Self {
            backend,
            pipelines,
            buffer,
            ..
        } = *self;
        let origin = self.target.origin();
        let images = backend.image_store.read();
        let effect_groups = backend.image_store.read_effect_groups();
        let textures = ImageTextures {
            images: &images,
            targets: &backend.gpu_view_targets,
        };
        // Read at a raster draw, as a frame that draws none builds no raster pipeline.
        let raster = move || pipelines.raster();
        let idxs = &backend.programs.idxs;
        // Every family over the main pass's shared layout reads the atlas group or binds it all the
        // same, as its layout takes it; the recorder elides it while it stays bound, which an
        // image's or an effect's group at its slot undoes.
        let atlas = |rec: &mut PassRecorder<'a>| rec.group(ATLAS_GROUP, pipelines.atlas());
        for step in schedule.steps() {
            match step {
                RenderStep::PreClear => ctx.batch(BatchKind::PreClear, |ctx| {
                    // Through the recorder, so the viewport is pushed before the draw; else the clear
                    // quad reads stale immediates (zero on a partial pass's first PreClear) and
                    // clears nothing.
                    let solid = pipelines.quad(QuadDraw::Fill(FillForm::BOX_SOLID));
                    atlas(ctx.rec);
                    backend.programs.quad.draw_clear(ctx.rec, solid, idxs);
                }),
                RenderStep::SetScissor(r) => {
                    ctx.rec.scissor(URect {
                        min: r.min - origin,
                        size: r.size,
                    });
                }
                RenderStep::Draw(DrawRun {
                    lane: Lane::Quad,
                    rows,
                    ..
                }) => {
                    for run in backend.programs.quad.runs(rows) {
                        ctx.batch(run.key.batch_kind(), |ctx| {
                            atlas(ctx.rec);
                            backend.programs.quad.draw_run(
                                ctx.rec,
                                pipelines,
                                idxs,
                                QuadRun {
                                    draw: run.key,
                                    instances: run.instances,
                                },
                            );
                        });
                    }
                }
                RenderStep::Draw(DrawRun {
                    lane: Lane::Text,
                    batch,
                    ..
                }) => ctx.batch(BatchKind::Text, |ctx| {
                    backend
                        .text
                        .pass
                        .render_batch(ctx.rec, batch as usize, raster());
                }),
                RenderStep::Draw(DrawRun {
                    lane: Lane::Tier(tier),
                    rows: items,
                    batch,
                    ..
                }) => {
                    // The timing bucket and label come from the tier, so a new tier cannot reach the
                    // pass untimed.
                    ctx.batch(batch_kind(tier), |ctx| match tier {
                        PaintTier::Mesh => {
                            atlas(ctx.rec);
                            backend.programs.mesh.draw_batch(
                                ctx.rec,
                                pipelines.mesh(),
                                MeshBatch {
                                    draws: buffer.meshes.draw(),
                                    items,
                                },
                            );
                        }
                        PaintTier::Image => backend.programs.image.draw_batch(
                            ctx.rec,
                            |form| pipelines.image(form),
                            ImageBatch {
                                ids: buffer.images.id(),
                                keys: buffer.images.key(),
                                items,
                                idxs,
                            },
                            textures,
                        ),
                        PaintTier::Icon => {
                            backend
                                .icon
                                .pass
                                .render_batch(ctx.rec, batch as usize, raster());
                        }
                        PaintTier::Curve => {
                            atlas(ctx.rec);
                            backend
                                .programs
                                .curve
                                .draw_batch(ctx.rec, pipelines.curve(), items);
                        }
                        PaintTier::Effect => backend.programs.effect.draw_batch(
                            ctx.rec,
                            |key| pipelines.effect(key),
                            EffectBatch {
                                keys: buffer.effects.key(),
                                instances: buffer.effects.instance(),
                                kinds: self.effect_kinds,
                                items,
                                groups: &effect_groups,
                                backdrops: backend.backdrops.groups(),
                                idxs,
                            },
                        ),
                    });
                }
            }
        }
    }

    /// Draw the damage-rect debug overlay onto the swapchain texture after the
    /// backbuffer-to-surface copy, so it never lands on the backbuffer and leaves no
    /// ghost stroke.
    fn run_overlay_pass(
        &self,
        surface_view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        let pass = color_pass::begin(
            encoder,
            "palantir.renderer.overlay.damage_rect",
            surface_view,
            wgpu::LoadOp::Load,
        );
        self.overlay_draw()
            .quads(pass, self.backend.programs.quad.outlines());
    }
}

/// The timing bucket and debug label a [`PaintTier`] replay lands in; exhaustive, so a new tier
/// cannot go untimed.
const fn batch_kind(tier: PaintTier) -> BatchKind {
    match tier {
        PaintTier::Mesh => BatchKind::Mesh,
        PaintTier::Image => BatchKind::Image,
        PaintTier::Icon => BatchKind::Icon,
        PaintTier::Curve => BatchKind::Curve,
        PaintTier::Effect => BatchKind::Effect,
    }
}
