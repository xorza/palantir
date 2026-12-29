//! The wgpu backend: the one GPU renderer, the render stream it opens for each window, and the
//! pipeline sets it builds per swapchain format.
//!
//! # One frame
//!
//! [`WgpuBackend::submit`] runs two halves that cannot overlap: an upload phase
//! (`&mut self`) recording every texture and dynamic-buffer write, then the render
//! passes, which read `self.pipelines` through a shared borrow. The passes run as
//! [`FramePasses`] plans them, and every step of a main pass records through one [`FramePainter`].
//!
//! Each group's quads draw first, then its text, so a child quad declared after a
//! label occludes it.
//!
//! # Damage
//!
//! - [`Damage::Full`](palantir_core::parts::Damage::Full): one `LoadOp::Clear(clear)` pass
//!   paints every run at its native scissor.
//! - [`Damage::Partial(region)`](palantir_core::parts::Damage::Partial): one render pass that
//!   `LoadOp::Load`s the backbuffer and replays the runs once per rect, each run's
//!   scissor narrowed to the rect (scaled, padded for AA bleed, clamped; zero-area rects
//!   dropped). On a device whose pass loads and stores its whole target
//!   ([`PassTraffic::WholeTarget`]), the pass instead clears a [`DamageCanvas`] of the rects'
//!   bounds under the surface's viewport moved onto it, and each rect is copied into the
//!   backbuffer.
//!
//! A backdrop that captures breaks the main pass at its barrier: the pass ends, the backdrop's
//! footprint is copied out of the target and blurred, and the next pass loads the target. On a
//! Partial frame the footprint joins the scissors, as the target there holds the last frame's
//! backdrop.
//!
//! The `dim_undamaged` debug mode adds a pre-pass on Partial frames in its own pass.
//!
//! # The staging belt
//!
//! The main encoder opens before the first upload, and every dynamic-buffer upload
//! routes through `staging`, which records its copies on that encoder instead of
//! a Metal blit encoder per `queue.write_buffer`. wgpu serializes in record order, so
//! copies land before the passes that read them. `UploadStaging::finish` must precede
//! `encoder.finish()`.
//!
//! # The clear
//!
//! The surface clear is the bottom paint layer, so its alpha is forced to 1: there
//! are no transparent windows and the occlusion prune assumes an opaque clear. A
//! root quad folded into the clear (`RenderBuffer::clear_override`) replaces the
//! plan's clear for the Full pass and the Partial pre-clear quad.
//!
//! # GPU timestamps
//!
//! The frame's timings close just before `encoder.finish()` ([`GpuTimings::finish`]); `after_submit`
//! publishes any earlier frame that landed.

use crate::device::ahead_builds::AheadBuilds;
use crate::device::gpu::Gpu;
use crate::device::pass_traffic::PassTraffic;
use crate::gpu::atlas::page_list::PURGE_ROUNDS_MAX;
use crate::gpu::atlas::row_texture::RowTexture;
use crate::gpu::backdrop::backdrops::{BackdropFrame, Backdrops};
use crate::gpu::frame::debug_overlay::{self, DebugOverlay};
use crate::gpu::frame::frame_passes::{FramePasses, FrameShape};
use crate::gpu::frame::gpu_timings::{FrameTiming, GpuTimings};
use crate::gpu::frame::submission::{Route, Submission};
use crate::gpu::pipeline::blit_pipeline::BlitPipeline;
use crate::gpu::pipeline::clip_variant::{Clipping, VariantTarget};
use crate::gpu::pipeline::curve_pipeline::CurvePipeline;
use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::WgpuEffectStore;
use crate::gpu::pipeline::effect_pipeline::{EffectPipeline, EffectStores, EffectUpload};
use crate::gpu::pipeline::format_pipelines::{FormatPipelines, PipelineCensus, Programs};
use crate::gpu::pipeline::image_pipeline::ImagePipeline;
use crate::gpu::pipeline::mesh_pipeline::{MeshPipeline, MeshUpload};
use crate::gpu::pipeline::quad_pipeline::cutout_placements::{CutoutPlacements, CutoutPlacing};
use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
use crate::gpu::pipeline::quad_pipeline::{self, QuadExtras, QuadPipeline};
use crate::gpu::pipeline::raster_pipeline::{RasterDraws, RasterPipeline};
use crate::gpu::pipeline::shape_template::TemplateIdxs;
use crate::gpu::pipeline::viewport_push::ViewportPush;
use crate::gpu::raster::icon_backend::IconBackend;
use crate::gpu::raster::text_backend::{TextBackend, TextBatchInput};
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::resource::frame_group::FrameGroup;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::gpu_view_targets::{GpuViewTargets, ViewSubmitter};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::resource::upload_staging::UploadStaging;
use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
use crate::gpu::surface::capture::{Capture, CaptureBlit, CaptureSource, ChannelOrder};
use crate::gpu::surface::damage_canvas::DamageCanvas;
use crate::gpu::surface::render_target::{self, RenderTarget};
use crate::gpu::texel::TargetFormat;
use crate::gpu::wgpu_backend::atlases::Atlases;
use crate::gpu::wgpu_backend::backend_resources::BackendResources;
use crate::gpu::wgpu_backend::display_frames::DisplayFrames;
use crate::gpu::wgpu_backend::frame_painter::{FramePainter, FrameTarget};
use crate::gpu::wgpu_backend::render_stream::{RenderStream, StreamPasses};
use crate::gpu::wgpu_backend::submits_in_flight::SubmitsInFlight;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::Lane;
use crate::renderer::render_buffer::fill_form::FillForm;
use crate::renderer::render_buffer::paint_tier::PaintTier;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::repaint_scissors::{PartialScissors, RepaintScissors};
use palantir_core::RgbaF32;
use palantir_core::parts::{BackdropKey, EffectRegistry, RgbaF16, URect, Worker, tracy};
use rustc_hash::FxHashMap;
use std::iter;
use std::rc::Rc;

mod atlases;
pub(crate) mod backend_resources;
mod display_frames;
mod frame_painter;
pub(crate) mod render_stream;
mod submits_in_flight;

/// Wgpu renderer owning its device/queue handles, pipelines and text backend.
/// The text side holds the same [`TextShaper`](palantir_core::TextShaper) the
/// `Ui` measures against, so measurement and rasterization share one buffer cache.
#[derive(Debug)]
pub struct WgpuBackend {
    gpu: Gpu,
    /// Routes per-frame dynamic-buffer uploads onto the main encoder, collapsing N
    /// `queue.write_buffer` calls (each a Metal blit encoder) into one.
    staging: UploadStaging,
    submits: SubmitsInFlight,
    /// The display frame every submit's per-frame scratch ages against.
    frames: DisplayFrames,
    /// The texture of the pool's gradient rows, which the frame group every color pipeline reads
    /// binds.
    gradient: RowTexture,
    atlases: Atlases,
    /// Where the mask pages hold each shadow cutout key's table, lent with the pool to each
    /// window's plan for the frame it plans.
    cutout_placements: CutoutPlacements,
    programs: Programs,
    backdrops: Backdrops,
    /// The registered images, written through the host's `ImageRegistry` over this `Rc`.
    image_store: Rc<WgpuImageStore>,
    effect_store: WgpuEffectStore,
    gpu_view_targets: GpuViewTargets,
    blit: BlitPipeline,
    icon: IconBackend,
    text: TextBackend,
    debug: DebugOverlay,
    /// The layouts and sampler every sampled texture binds through, so a group built for one binds
    /// in every pipeline that samples any.
    texture_binding: TextureBinding,
    /// The frame group the main pass binds once: the gradient rows and the frame's rounded
    /// clips.
    frame_group: FrameGroup,
    passes: FramePasses,
    /// Render pipelines keyed by swapchain color format, made by [`Self::prepare_format`] as a
    /// window notes a target. The surface texture handed to `submit` selects the set.
    pipelines: FxHashMap<TargetFormat, FormatPipelines>,
    /// Who builds what no frame has drawn yet, on this device.
    ahead: AheadBuilds,
    /// The sets met since the last [`Self::build_ahead`]; always empty where nobody calls it. The
    /// effect store holds its own.
    unqueued: Vec<AheadSet>,
    /// What timing this device can do; `Some` when the host opted in, and a device without
    /// timestamps then times frames on the CPU clock ([`GpuTimings`]).
    timing: Option<TimingSupport>,
}

#[derive(Clone, Copy, Debug)]
struct TimingSupport {
    period_ns: f32,
    features: wgpu::Features,
}

/// The canvas a partial frame paints: its rect, and the frame's scissors, each copied out of it.
#[derive(Clone, Copy, Debug)]
struct CanvasCut<'a> {
    rect: URect,
    rects: &'a PartialScissors,
}

/// A set of pipelines a worker builds what is left of.
#[derive(Clone, Copy, Debug)]
enum AheadSet {
    Format(TargetFormat),
    Blur,
}

/// What [`WgpuBackend::upload_frame`] uploads for: the submission, its stream, the target's
/// format, whether its draws name rounded clips, and the display frame.
#[derive(Debug)]
struct FrameUpload<'s, 'a> {
    submission: &'s Submission<'a>,
    stream: &'s mut RenderStream,
    format: TargetFormat,
    clipping: Clipping,
    frame: u64,
}

impl WgpuBackend {
    pub fn new(
        gpu: Gpu,
        resources: BackendResources<'_>,
        timing: FrameTiming,
        ahead: AheadBuilds,
    ) -> Self {
        let ahead = ahead.on(gpu.pipeline_builds());
        let image_store = Rc::clone(resources.image_store);
        let texture_binding = resources.texture_binding;
        let effect_store = WgpuEffectStore::new(&gpu, &texture_binding);
        let atlases = Atlases::new(&gpu);
        let gradient = RowTexture::new(&gpu, atlases.pool.rows().capacity());
        let frame_group = FrameGroup::new(&gpu, texture_binding.clone(), gradient.row_view());
        let backdrops = Backdrops::new(&texture_binding);
        let layout = atlases.group.pipeline_layout(&gpu, &texture_binding);
        let quad = QuadPipeline::new(&gpu, &layout);
        let mesh = MeshPipeline::new(&gpu, &layout);
        let image = ImagePipeline::new(&gpu, &texture_binding);
        let gpu_view_targets = GpuViewTargets::new(texture_binding.clone());
        let curve = CurvePipeline::new(&gpu, &layout);
        let raster = RasterPipeline::new(&gpu, &layout);
        let idxs = TemplateIdxs::new(&gpu);
        let effect = EffectPipeline::new(&gpu);
        let blit = BlitPipeline::new(&gpu, &texture_binding);
        let text = TextBackend::new(&gpu, resources.text.clone());
        let icon = IconBackend::new(&gpu, resources.icons.clone());
        let debug = DebugOverlay::default();
        // 1 MiB chunks, above the resize-drag upload peak, so steady state uses 1-2 chunks.
        let staging = UploadStaging::new(1 << 20);
        let timestamp_period = gpu.queue.get_timestamp_period();
        // A device whose timestamps have no period times frames on the CPU clock.
        let timing = (timing == FrameTiming::On).then(|| TimingSupport {
            period_ns: timestamp_period,
            features: if timestamp_period > 0.0 {
                gpu.device.features()
            } else {
                wgpu::Features::empty()
            },
        });
        Self {
            gpu,
            staging,
            submits: SubmitsInFlight::new(),
            frames: DisplayFrames::default(),
            gradient,
            atlases,
            cutout_placements: CutoutPlacements::default(),
            programs: Programs {
                quad,
                mesh,
                image,
                curve,
                raster,
                effect,
                idxs,
            },
            backdrops,
            image_store,
            effect_store,
            gpu_view_targets,
            blit,
            icon,
            text,
            debug,
            texture_binding,
            frame_group,
            passes: FramePasses::default(),
            pipelines: FxHashMap::default(),
            ahead,
            unqueued: Vec::new(),
            timing,
        }
    }

    pub fn open_stream(&self, owner: RenderOwnerId) -> RenderStream {
        let timings = self.timing.map_or(GpuTimings::Off, |support| {
            GpuTimings::new(&self.gpu, support.period_ns, support.features)
        });
        RenderStream::new(owner, timings)
    }

    /// Make the pipeline set for `format`, where none is, as a window notes a target of it, and
    /// build what most apps draw of it, unless a worker will ([`AheadBuilds`]). Only
    /// `wgpu::RenderPipeline`s carry the color-target format, so a new format costs a few pipeline
    /// compiles and no image re-upload or glyph re-rasterization.
    pub fn prepare_format(&mut self, format: TargetFormat, effects: &EffectRegistry) {
        if !self.pipelines.contains_key(&format) {
            let pipelines = FormatPipelines::new(format.get());
            match self.ahead {
                AheadBuilds::UpFront => pipelines.build_common(&self.gpu, &self.programs),
                AheadBuilds::OnWorker => self.unqueued.push(AheadSet::Format(format)),
            }
            self.pipelines.insert(format, pipelines);
        }
        self.blit.ensure(&self.gpu, format.get());
        self.effect_store.note_format(effects, format.get());
    }

    /// Queue on `worker` what the frames since the last call left to build: all a format they met
    /// lacks, the effects a load or a theme wants, and the blur's passes. After a frame, so what it
    /// draws is built by then, over all cores. Nothing is left on a backend that builds up front.
    pub fn build_ahead(&mut self, effects: &EffectRegistry, worker: &Worker) {
        if self.ahead == AheadBuilds::UpFront {
            return;
        }
        let gpu = &self.gpu;
        for set in self.unqueued.drain(..) {
            match set {
                AheadSet::Format(format) => {
                    self.pipelines[&format].build_ahead(gpu, &self.programs, worker);
                }
                AheadSet::Blur => self
                    .backdrops
                    .passes()
                    .expect("queued once they are ready")
                    .build_ahead(gpu, worker),
            }
        }
        self.effect_store.build_ahead(gpu, effects, worker);
    }

    /// Render one frame of `stream` into `target`. Skip frames never reach this method.
    ///
    /// [`Submission::route`] picks the path: [`Route::ViaBackbuffer`] renders into the stream's
    /// backbuffer and copies onto `target`, whose texture needs `COPY_DST` or draws it on;
    /// [`Route::Direct`] renders straight into `target`, a partial frame loading what it holds,
    /// which only a target that keeps its pixels may take. The scissors are the effective plan:
    /// escalations were sealed before the draw list was built.
    pub fn submit(
        &mut self,
        stream: &mut RenderStream,
        target: RenderTarget<'_>,
        submission: Submission<'_>,
    ) {
        tracy::zone!();
        let Submission {
            buffer,
            scissors: repaint_scissors,
            route,
            ..
        } = submission;
        let via_backbuffer = route == Route::ViaBackbuffer;
        if via_backbuffer {
            let made = stream.ensure_backbuffer(&self.gpu, &self.texture_binding, target);
            // A partial arrives un-escalated only onto a fresh backbuffer, so a new one means that
            // broke; the list was already culled for the partial, so escalating cannot fix it.
            debug_assert!(
                !made || !repaint_scissors.is_partial(),
                "backbuffer made under a partial frame whose draw list was culled for it"
            );
        }
        stream.mark_painted(route);
        let frame = self.frames.advance(stream.owner());
        self.atlases.pool.advance_to(frame);
        let format = render_target::format(target);
        // One encoder: the belt's copies must land before the passes that read them.
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("palantir.renderer.main"),
            });

        let clipping = if buffer.clips_drawn {
            Clipping::On
        } else {
            Clipping::Off
        };
        self.upload_frame(
            &mut encoder,
            FrameUpload {
                submission: &submission,
                stream: &mut *stream,
                format,
                clipping,
                frame,
            },
        );

        stream.expire_canvases(frame);
        let canvas_cut = self.canvas_cut(&submission, target);
        if let Some(CanvasCut { rect, .. }) = canvas_cut {
            stream.ensure_canvas(
                &self.gpu,
                target.texture().format(),
                DamageCanvas::class(rect, render_target::size(target)),
                frame,
            );
        }

        let outlines_damage = submission.overlay.damage.is_some();
        // At most one surface view, only where a pass writes it: a direct frame's main pass and
        // the outline. The normal backbuffer path takes none, and a target that keeps its view
        // makes none.
        let surface_view = (!via_backbuffer || outlines_damage).then(|| target.view());
        let StreamPasses {
            backbuffer,
            blur_source,
            canvas,
            timings,
        } = stream.passes();
        let frame_target = if via_backbuffer {
            let backbuffer = backbuffer.expect("a frame through the backbuffer made it");
            match canvas_cut {
                Some(CanvasCut { rect, rects }) => FrameTarget::Canvas {
                    canvas: canvas.expect("made for the frame"),
                    backbuffer,
                    origin: rect.min,
                    rects,
                },
                None => FrameTarget::Backbuffer {
                    backbuffer,
                    blur_source,
                },
            }
        } else {
            FrameTarget::Direct {
                view: surface_view
                    .as_ref()
                    .expect("a direct frame makes the target's view"),
                texture: target.texture(),
            }
        };
        self.passes.plan(
            FrameShape {
                target: frame_target.kind(),
                partial: repaint_scissors.is_partial(),
                dims_undamaged: submission.dims_undamaged(),
                outlines_damage,
            },
            self.backdrops.breaks().iter().map(|at| at.barrier),
        );
        debug_assert_eq!(
            self.passes.writes_target(frame_target.kind()),
            surface_view.is_some(),
            "a view of the target exactly where a pass writes it"
        );
        self.ensure_pipelines(format, buffer, clipping);
        if submission.dims_undamaged() || outlines_damage {
            self.pipelines[&format].ensure(
                &self.gpu,
                &self.programs,
                &[PipelineCensus::overlays()],
            );
        }
        let effects = self
            .effect_store
            .for_format(format.get())
            .expect("a window notes its target's format before it records");
        let main_pass = FramePainter {
            backend: self,
            pipelines: self.pipelines[&format].for_frame(
                clipping,
                &effects.effects,
                self.atlases.group.group(),
            ),
            effect_kinds: self.effect_store.kinds(),
            blit: self.blit.get(format.get()),
            buffer,
            viewport: ViewportPush::for_buffer(buffer),
            target: frame_target,
            out: target,
            surface_view: surface_view.as_deref(),
            clear: wgpu_color(submission.clear),
            scissors: repaint_scissors,
        }
        .record(&mut encoder, timings);

        timings.finish(&mut encoder);
        self.staging.finish(&encoder, frame);
        self.send(encoder);
        // Every frame, timing on or off, as it costs two `Instant::now()` calls.
        let stats = submission.stats;
        stats.main_pass_cpu = Some(main_pass.cpu);
        stats.pass_counts = main_pass.counts;
        timings.after_submit(&self.gpu, stats);

        // After the frame's draws, before the tenants drain, so they learn of the decay's
        // evictions this submit.
        self.atlases.pool.end_submit();
        self.drop_evicted();
        self.text.end_frame(&self.atlases.pool);
        self.icon.end_frame(&mut self.atlases.pool);
    }

    /// Hand every tenant the items the pool evicted since the last drain, each dropping the keys it
    /// held them under: at the end of each submit and after a purge, so no tenant decides on an
    /// item gone.
    fn drop_evicted(&mut self) {
        self.text.drop_evicted(&mut self.atlases.pool);
        self.icon.drop_evicted(&mut self.atlases.pool);
        self.cutout_placements.drop_evicted(&mut self.atlases.pool);
        self.backdrops.drop_evicted(&mut self.atlases.pool);
    }

    /// Where a pass loads and stores its whole target, the canvas a partial frame paints the size
    /// of its damage, as a pass on the backbuffer would move the whole surface to keep what lies
    /// around it. A backdrop that captures reads the target where the canvas does not reach, so
    /// this runs after the upload, which plans the breaks.
    fn canvas_cut<'a>(
        &self,
        submission: &Submission<'a>,
        target: RenderTarget<'_>,
    ) -> Option<CanvasCut<'a>> {
        match submission.scissors {
            RepaintScissors::Partial(rects)
                if submission.route == Route::ViaBackbuffer
                    && !submission.dims_undamaged()
                    && self.backdrops.breaks().is_empty()
                    && self.gpu.pass_traffic() == PassTraffic::WholeTarget =>
            {
                DamageCanvas::rect(rects.bounds(), render_target::size(target))
                    .map(|rect| CanvasCut { rect, rects })
            }
            _ => None,
        }
    }

    /// The pipelines this frame draws through and the set of `format` lacks, built before its
    /// passes borrow it: the pre-clear and a core's rim draw solid quads.
    fn ensure_pipelines(&self, format: TargetFormat, buffer: &RenderBuffer, clipping: Clipping) {
        self.pipelines
            .get(&format)
            .expect("a window notes its target's format before it records")
            .ensure(
                &self.gpu,
                &self.programs,
                &[PipelineCensus {
                    clipping,
                    quads: self
                        .programs
                        .quad
                        .taken()
                        .with(QuadDraw::Fill(FillForm::BOX_SOLID)),
                    meshes: !buffer.meshes.is_empty(),
                    images: {
                        let mut forms = [false; ShapeForm::ALL.len()];
                        for &form in buffer.images.key() {
                            forms[form as usize] = true;
                        }
                        forms
                    },
                    curves: !buffer.curves.is_empty(),
                    rasters: RasterDraws::of(
                        !buffer.texts.is_empty() || !buffer.icons.is_empty(),
                        self.text.turns_rasters() || self.icon.turns_rasters(),
                    ),
                }],
            );
    }

    fn upload_frame(&mut self, encoder: &mut wgpu::CommandEncoder, upload: FrameUpload<'_, '_>) {
        let FrameUpload {
            submission,
            stream,
            format,
            clipping,
            frame,
        } = upload;
        let Submission {
            store,
            effects,
            buffer,
            gpu_views,
            clear,
            scissors,
            route,
            overlay,
            ..
        } = *submission;
        let owner = stream.owner();
        let mut ctx = GpuCtx::new(&self.gpu, &mut self.staging, encoder, frame);

        self.gradient
            .upload(&mut ctx, self.atlases.pool.rows_mut().flush());
        self.frame_group
            .upload(&mut ctx, self.gradient.row_view(), &buffer.rounded_clips);

        // Damage-rect overlay quads (debug): uploaded now, drawn last after the backbuffer copy.
        if let Some(damage) = overlay.damage {
            self.debug.build_outlines(damage, buffer);
        } else {
            self.debug.clear_outlines();
        }
        let viewport = buffer.display.physical_size().as_vec2();
        self.programs.quad.upload(
            &mut ctx,
            &buffer.quads,
            stream.cutouts(),
            QuadExtras {
                clear: scissors
                    .is_partial()
                    .then(|| quad_pipeline::pre_clear(viewport, clear)),
                dim: submission
                    .dims_undamaged()
                    .then(|| debug_overlay::dim_quad(viewport)),
                outlines: self.debug.outlines(),
            },
        );
        self.programs.mesh.upload(
            &mut ctx,
            MeshUpload {
                vertices: &store.mesh_vertices,
                idxs: &store.mesh_idxs,
                instances: buffer.meshes.instance(),
            },
        );
        self.programs
            .image
            .upload(&mut ctx, buffer.images.instance());
        // Paint every GpuView composited this frame into its off-screen target before
        // the main pass samples it, then free this submitter's targets its window no longer
        // records (a wider set than those painted, so an unchanged view keeps its texture). Eviction is owner-scoped because the backend serves every window.
        self.gpu_view_targets.paint_gpu_views(
            &mut ctx,
            buffer.frame_views(),
            gpu_views,
            ViewSubmitter {
                owner,
                now: buffer.time,
                text: self.text.shaper(),
            },
        );
        self.programs.curve.upload(&mut ctx, &buffer.curves);
        self.effect_store.prepare(
            ctx.gpu,
            effects,
            buffer.effects.key(),
            VariantTarget {
                format: format.get(),
                clipping,
            },
            self.ahead,
        );
        if !self.backdrops.is_ready() && self.effect_store.wants_backdrop() {
            let passes = self.backdrops.make_ready(ctx.gpu);
            match self.ahead {
                AheadBuilds::UpFront => passes.ensure(ctx.gpu),
                AheadBuilds::OnWorker => self.unqueued.push(AheadSet::Blur),
            }
        }
        self.programs.effect.upload(
            &mut ctx,
            EffectStores {
                effects: &self.effect_store,
                images: &self.image_store,
            },
            EffectUpload {
                instances: buffer.effects.instance(),
                images: buffer.effects.images(),
                textures: &store.effect_images,
                words: &store.effect_params,
            },
        );

        // Every frame, so a backdrop that left frees its cached result.
        self.backdrops.prepare(
            &mut ctx,
            BackdropFrame {
                buffer,
                owner,
                format,
                clear,
                backbuffer: if route == Route::ViaBackbuffer {
                    stream.frame_backbuffer()
                } else {
                    None
                },
            },
            &mut self.atlases.pool,
        );

        {
            tracy::zone!(
                "text.prepare_batches",
                value = buffer
                    .runs
                    .iter()
                    .filter(|run| run.lane == Lane::Text)
                    .count() as u64
            );
            let interned_text = store.text.interned();
            for run in buffer.runs.iter().filter(|run| run.lane == Lane::Text) {
                self.text.prepare_batch(
                    &mut self.atlases.pool,
                    TextBatchInput {
                        idx: run.batch as usize,
                        runs: &buffer.texts[run.rows.range()],
                        scale: buffer.display.scale_factor(),
                        interned_text,
                    },
                );
            }
        }
        {
            let icons = Lane::Tier(PaintTier::Icon);
            tracy::zone!(
                "icon.prepare_batches",
                value = buffer.runs.iter().filter(|run| run.lane == icons).count() as u64
            );
            for run in buffer.runs.iter().filter(|run| run.lane == icons) {
                self.icon.prepare_batch(
                    &mut self.atlases.pool,
                    run.batch as usize,
                    &buffer.icons[run.rows.range()],
                );
            }
        }

        // Both tenants' inserts are in, so the pages take their final size: the textures follow,
        // a grow's copy first, then the groups over them, then each tenant's quads and the rasters
        // it queued, staged through the belt.
        self.atlases.commit(&mut ctx);
        self.backdrops.follow(ctx.gpu, &self.atlases.textures);
        self.programs.quad.prepare_cutouts(
            &mut ctx,
            stream.cutouts(),
            &mut self.cutout_placements,
            &self.atlases.textures,
        );
        self.text.flush(&mut ctx, &self.atlases.textures);
        self.icon.flush(&mut ctx, &self.atlases.textures);
    }

    pub const fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Skip path: the target still needs valid pixels. A `Skip` requires the previous
    /// frame submitted at this size and format (`FrameSchedule::plan` forces `Full`
    /// otherwise), so a missing or mismatched backbuffer crashes rather than present
    /// undefined pixels.
    pub fn copy_backbuffer_to_surface(&mut self, stream: &RenderStream, target: RenderTarget<'_>) {
        let backbuffer = stream
            .backbuffer()
            .expect("a skip follows a frame painted through the backbuffer");
        let blit = self.blit.get(render_target::format(target).get());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("palantir.renderer.skip"),
            });
        backbuffer.present_onto(&mut encoder, target, blit, self.gpu.backbuffer_out());
        self.send(encoder);
    }

    /// Start copying `region` of `stream`'s backbuffer, which its last submit painted, for a
    /// screenshot.
    pub fn capture(&mut self, stream: &RenderStream, region: URect) -> Capture {
        let backbuffer = stream
            .backbuffer()
            .expect("a frame with a screenshot request paints through the backbuffer");
        let needs_blit = ChannelOrder::of(backbuffer.texture().format()).is_none();
        if needs_blit {
            self.blit.ensure(&self.gpu, Capture::FORMAT);
        }
        let blit = needs_blit.then(|| CaptureBlit {
            pipeline: self.blit.get(Capture::FORMAT),
            binding: &self.texture_binding,
        });
        let source = CaptureSource {
            texture: backbuffer.texture(),
            blit,
        };
        let capture = Capture::start(&self.gpu, source, region);
        self.image_store.note_submitted();
        capture
    }

    /// Hand `owner`'s backdrop ledger, through `forget`, each backdrop whose result the shared
    /// atlas evicted, before its next frame decides what its backdrops hold.
    pub fn drain_evicted_backdrops(
        &mut self,
        owner: RenderOwnerId,
        mut forget: impl FnMut(BackdropKey),
    ) {
        self.backdrops.evicted(owner).for_each(&mut forget);
        self.backdrops.forget_evicted(owner);
    }

    /// Release what the backend keeps for `stream`'s owner, its `GpuView` targets, backdrop results
    /// and pins on the cutout tables, as its window closes; the stream itself drops with the
    /// window. Per-submit eviction is owner-scoped, so without this survivors would hold its
    /// textures until shutdown and its tables would stay out of the pool's clock.
    pub fn retire_stream(&mut self, stream: &mut RenderStream) {
        let owner = stream.owner();
        self.frames.retire(owner);
        self.gpu_view_targets.retire_owner(owner);
        self.backdrops.retire(owner, &mut self.atlases.pool);
        stream.release_cutouts(&mut self.cutout_placing());
    }

    /// Give back all the atlas pool can at once, as the system runs short of memory, between two
    /// frames: the pool purges and its textures follow, the purge's moves first and the row texture
    /// last, so freed textures leave every group that binds them and their memory returns at the
    /// device's next maintain. A purge whose drain moved items commits them and purges again, a
    /// submission a round, as the move draw writes each commit's rectangles from the start of one
    /// buffer. A commit goes before the first purge, so a page a build opened whose submit was
    /// dropped has the texture its items may move from. Every tenant drops what it took at once, as
    /// a window's next frame decides what its backdrops hold before any submit.
    pub fn purge_atlases(&mut self) {
        self.commit_atlases(RowUpload::Skip);
        let mut more = true;
        for _ in 0..PURGE_ROUNDS_MAX {
            more = self.atlases.pool.purge();
            if !more {
                break;
            }
            self.commit_atlases(RowUpload::Skip);
        }
        debug_assert!(!more, "a purge lands within its rounds");
        self.commit_atlases(RowUpload::Upload);
        self.frame_group.follow(&self.gpu, self.gradient.row_view());
        self.drop_evicted();
        self.backdrops.purge();
        self.programs.quad.purge();
        self.text.purge();
        self.icon.purge();
        self.staging.purge();
    }

    /// Makes the atlas textures follow the pool between two frames, on the pool's display frame and
    /// an encoder of their own, through the belt every frame writes through.
    fn commit_atlases(&mut self, rows: RowUpload) {
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("palantir.atlas.purge"),
            });
        let frame = self.atlases.pool.frame();
        let mut ctx = GpuCtx::new(&self.gpu, &mut self.staging, &mut encoder, frame);
        self.atlases.commit(&mut ctx);
        match rows {
            RowUpload::Skip => {}
            RowUpload::Upload => self
                .gradient
                .upload(&mut ctx, self.atlases.pool.rows_mut().flush()),
        }
        self.staging.finish(&encoder, frame);
        self.send(encoder);
    }

    /// Block until at most two submits are in flight, for a host whose target holds it back by no
    /// swapchain: each holds its staging until the GPU is done with it.
    pub fn make_room(&mut self) {
        self.submits.make_room(&self.gpu);
    }

    /// Submit what `encoder` recorded, and with it every image write before it.
    fn send(&mut self, encoder: wgpu::CommandEncoder) {
        // A lost device submits nothing.
        if let Some(submit) = self.gpu.queue.submit(iter::once(encoder.finish())) {
            self.submits.push(submit);
        }
        self.image_store.note_submitted();
    }

    /// The display frame `owner`'s next submit will belong to, which a build of it that paints
    /// moves the pool to first.
    pub fn next_frame(&self, owner: RenderOwnerId) -> u64 {
        self.frames.next(owner)
    }

    /// Where the mask pages hold each key's table, with the pool they live in: a frame's build
    /// registers its gradients in the pool's row table, then its plan places its tables.
    pub const fn cutout_placing(&mut self) -> CutoutPlacing<'_> {
        CutoutPlacing {
            placements: &mut self.cutout_placements,
            pool: &mut self.atlases.pool,
        }
    }
}

/// Whether a commit of the atlases also uploads the gradient rows, which a purge does once, after
/// its last round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowUpload {
    Skip,
    Upload,
}

fn wgpu_color(clear: RgbaF16) -> wgpu::Color {
    let clear = RgbaF32::from(clear);
    wgpu::Color {
        r: f64::from(clear.r),
        g: f64::from(clear.g),
        b: f64::from(clear.b),
        a: f64::from(clear.a),
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::device::hidden_fragments::HiddenFragments;
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::atlas_memory::{AtlasMemory, AtlasUse};
    use crate::gpu::pipeline::format_pipelines::FormatPipelines;
    use crate::gpu::resource::staging_target::StagingTarget;
    use crate::gpu::texel::TargetFormat;
    use crate::gpu::wgpu_backend::WgpuBackend;
    use crate::renderer::row_table::RowTable;

    impl WgpuBackend {
        /// The pool's gradient row table, for a build outside a painted frame, which the next
        /// submit flushes.
        pub const fn rows_mut(&mut self) -> &mut RowTable {
            self.atlases.pool.rows_mut()
        }

        pub fn atlas_memory(&self) -> AtlasMemory {
            let masks =
                self.atlases
                    .textures
                    .memory(&self.atlases.pool, AtlasFormat::R8, "mask pages");
            let colors =
                self.atlases
                    .textures
                    .memory(&self.atlases.pool, AtlasFormat::Rgba8, "color pages");
            let results = self.atlases.textures.memory(
                &self.atlases.pool,
                AtlasFormat::Rgba16F,
                "half-float pages and scratch",
            );
            let blur = self.backdrops.blur_memory();
            let staging = [
                Some(self.programs.quad.cutout_staging()),
                self.backdrops.blur_staging(),
            ];
            AtlasMemory {
                uses: [
                    masks,
                    colors,
                    results,
                    blur,
                    self.gradient.memory(self.atlases.pool.rows().live_rows()),
                    AtlasUse::scratch(
                        "page staging",
                        staging
                            .into_iter()
                            .flatten()
                            .filter_map(StagingTarget::texture),
                    ),
                ],
            }
        }

        /// Draw every shadow as one quad of the full form instead of its template: the reference
        /// the template is compared with. Builds every format's pipelines again.
        pub fn disable_shadow_template(&mut self) {
            self.programs.quad.disable_shadow_template();
            self.rebuild_pipelines();
        }

        /// Draw every box, circle and triangle as one quad that measures its distance at each
        /// pixel instead of its template: the reference the template is compared with. Builds
        /// every format's pipelines again.
        pub fn disable_shape_template(&mut self) {
            self.programs.quad.disable_shape_template();
            self.rebuild_pipelines();
        }

        /// Draw as a device that treats hidden fragments as `hidden` says, whatever the device is.
        pub const fn hide_fragments_as(&mut self, hidden: HiddenFragments) {
            self.gpu.hide_fragments_as(hidden);
        }

        fn rebuild_pipelines(&mut self) {
            let formats: Vec<TargetFormat> = self.pipelines.keys().copied().collect();
            self.pipelines.clear();
            for format in formats {
                let pipelines = FormatPipelines::new(format.get());
                pipelines.build_common(&self.gpu, &self.programs);
                self.pipelines.insert(format, pipelines);
            }
        }

        pub fn has_format_pipelines(&self, format: TargetFormat) -> bool {
            self.pipelines.contains_key(&format)
        }

        pub fn gpu_image_cache_len(&self) -> usize {
            self.image_store.resident()
        }

        pub fn gpu_image_uploads(&self) -> u32 {
            self.image_store.uploads()
        }

        pub const fn backdrop_blurs(&self) -> usize {
            self.backdrops.blurs()
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::backbuffer_out::BackbufferOut;
    use crate::device::pass_traffic::PassTraffic;
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::atlas::page_list::MAX_PAGES;
    use crate::gpu::atlas::page_list::PageList;
    use crate::gpu::backdrop::backdrop_blur::blur_pipelines::BlurPipelines;
    use crate::gpu::frame::gpu_timings::FrameTiming;
    use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::WgpuEffectStore;
    use crate::gpu::pipeline::format_pipelines::FormatPipelines;
    use crate::gpu::raster::raster_atlas::counters::AtlasCounts;
    use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
    use crate::gpu::texel::TargetFormat;
    use crate::gpu::wgpu_backend::WgpuBackend;
    use crate::renderer::row_table::RowTable;
    use std::rc::Rc;

    impl WgpuBackend {
        /// The upload staging's chunks, wherever they are.
        pub const fn upload_chunks(&self) -> usize {
            self.staging.chunks()
        }

        /// The registered images, which the next device's backend holds too.
        pub const fn image_store(&self) -> &Rc<WgpuImageStore> {
            &self.image_store
        }

        /// Whether this backend times frames, which the next device's does too.
        pub const fn frame_timing(&self) -> FrameTiming {
            if self.timing.is_some() {
                FrameTiming::On
            } else {
                FrameTiming::Off
            }
        }

        pub const fn rows(&self) -> &RowTable {
            self.atlases.pool.rows()
        }

        pub const fn text_atlas_counts(&self) -> AtlasCounts {
            self.text.atlas_counts()
        }

        pub fn atlas_pages(&self, format: AtlasFormat) -> usize {
            let list = self.atlases.pool.list(format);
            (0..MAX_PAGES)
                .filter(|&idx| list.page(idx).is_some())
                .count()
        }

        /// The blur's passes built.
        pub fn blur_passes_built(&self) -> usize {
            self.backdrops.passes().map_or(0, BlurPipelines::built)
        }

        pub const fn effect_store(&self) -> &WgpuEffectStore {
            &self.effect_store
        }

        pub fn format_pipelines(&self, format: TargetFormat) -> &FormatPipelines {
            &self.pipelines[&format]
        }

        /// The shadow cutout tables the mask pages hold baked in part or whole.
        pub fn baked_cutout_tables(&self) -> usize {
            self.cutout_placements.baked_len()
        }

        /// The texels of `format`'s scratch textures, held or idle.
        pub fn atlas_list(&self, format: AtlasFormat) -> &PageList {
            self.atlases.pool.list(format)
        }

        pub const fn atlas_decayed(&self) -> bool {
            self.atlases.pool.has_decayed()
        }

        /// Paint as a device whose passes move `traffic` paints, whatever the device is.
        pub const fn paint_as(&mut self, traffic: PassTraffic) {
            self.gpu.paint_as(traffic);
        }

        /// Put the backbuffer out by `out`, whatever the device is.
        pub const fn put_backbuffer_by(&mut self, out: BackbufferOut) {
            self.gpu.put_backbuffer_by(out);
        }
    }
}
