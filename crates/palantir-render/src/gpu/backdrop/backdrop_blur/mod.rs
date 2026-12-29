//! The backdrop blur's passes on the device: each job's capture through its tents to the last
//! level, then the residual Gaussian across and down into the job's slot of the destination.

use crate::common::expiry_window::ExpiryWindow;
use crate::device::gpu::Gpu;
use crate::device::tiler_family::TilerFamily;
use crate::gpu::backdrop::backdrop_blur::blur_layout::{
    BlurLayout, BlurNeeds, LaidJob, LevelZeroFrom, LevelsExtent,
};
use crate::gpu::pipeline::effect_pipeline::backdrop_groups::ResultTexture;
use crate::gpu::resource::color_pass;
use crate::gpu::resource::decaying_texture::{DecayingTexture, Extent};
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::pipeline_recipe::PipelineRecipe;
use crate::gpu::resource::shader_body::{ShaderBody, ShaderConstant};
use crate::gpu::resource::staging_target::StagingTarget;
use crate::gpu::resource::texture_binding::{self, Filtering};
use crate::gpu::resource::viewed_texture::ViewedTexture;
use crate::gpu::texel::{self, TargetFormat, TargetSpec, TexelRegion};
use glam::{IVec2, UVec2};
use palantir_core::parts::{BlurPlan, URect};
use std::ops::Range;

mod blur_layout;

/// The format of every level past the capture and of the blurred result: float, so a blur keeps
/// the energy of bright detail and a 16-bit mantissa leaves no band an 8-bit target can show.
pub(crate) const LEVEL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The shape of the residual's loop, which only speed tells apart: one loop that mirrors each
/// read where the window crosses the level's edge, or one loop for a window inside the level and
/// one that mirrors every read. At σ 4 over 2048² (`atomic/backdrop_blur/gpu/4/2048`) a
/// VideoCore GPU takes 153 ms on one loop and 189 ms on two, the Apple laptop 14.3 ms and 5.0 ms,
/// and a mobile AMD iGPU 3.24 ms either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResidualLoop {
    One,
    Windowed,
}

impl ResidualLoop {
    /// One loop on Broadcom's VideoCore, two on every other device.
    pub(crate) fn of(info: &wgpu::AdapterInfo) -> Self {
        if TilerFamily::of(info) == Some(TilerFamily::VideoCore) {
            Self::One
        } else {
            Self::Windowed
        }
    }
}

const TAP_VEC4S: usize = BlurPlan::MAX_TAPS.div_ceil(4);

/// One pass's parameters, as `blur.wgsl` declares them.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct BlurParams {
    target_to_lattice: IVec2,
    level_size: IVec2,
    source_origin: IVec2,
    source_max: IVec2,
    radius: i32,
    pad: [i32; 3],
    taps: [[f32; 4]; TAP_VEC4S],
}

/// A [`BlurParams`] at its dynamic offset: WebGPU caps the offset alignment at 256 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ParamsSlot {
    params: BlurParams,
    pad: [u8; PARAMS_SLOT_BYTES - size_of::<BlurParams>()],
}

const PARAMS_SLOT_BYTES: usize = 256;
const _: () = assert!(size_of::<ParamsSlot>() == PARAMS_SLOT_BYTES);

/// One blur: what it blurs, where, and where its result lands.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlurJob {
    pub plan: BlurPlan,
    pub surface: UVec2,
    pub format: TargetFormat,
    /// The physical px of the surface the capture copies.
    pub footprint: URect,
    pub region: URect,
    pub dst: ResultTexture,
    /// Where the result's first texel lands in [`Self::dst`]: the region grown by the plan's
    /// apron.
    pub dst_origin: UVec2,
}

#[doc(hidden)]
impl BlurJob {
    pub(crate) const fn dst_rect(self) -> URect {
        let apron = self.plan.apron();
        URect {
            min: self.dst_origin,
            size: UVec2::new(
                self.region.size.x + 2 * apron,
                self.region.size.y + 2 * apron,
            ),
        }
    }
}

/// A job's result texture: the view a pass draws into, and the texture a staged job's copy lands
/// in.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResultTarget<'v> {
    pub texture: &'v wgpu::Texture,
    pub view: &'v wgpu::TextureView,
}

#[derive(Debug)]
pub(crate) struct Sampled {
    pub held: ViewedTexture,
    group: wgpu::BindGroup,
}

/// The surface's pixels behind a batch's backdrops (level 0) from the batch's capture origin,
/// grown to the largest batch seen so every window shares one.
#[derive(Debug)]
pub(crate) struct CaptureTarget {
    format: TargetFormat,
    filtering: Filtering,
    /// Held while a frame of the current expiry window read it; the step-down drops it with its
    /// texture.
    texture: DecayingTexture<Sampled>,
}

impl CaptureTarget {
    pub(crate) fn target(&self) -> &Sampled {
        self.texture
            .get()
            .expect("a kept capture holds its texture")
    }
}

/// A target the frame's blurs read as level 0 where it is sampled, in place of a capture.
#[derive(Debug)]
pub(crate) struct TargetSource {
    group: wgpu::BindGroup,
    size: UVec2,
    filtering: Filtering,
}

#[derive(Clone, Copy, Debug)]
struct LevelZero<'a> {
    group: &'a wgpu::BindGroup,
    filtering: Filtering,
}

/// The passes that read their source through one bind layout: filtering for the levels and
/// captures whose format filters, loading for one that does not (`Rgba32Float` without
/// `FLOAT32_FILTERABLE`).
#[derive(Debug)]
struct SourcePasses {
    tent: wgpu::RenderPipeline,
    horizontal: wgpu::RenderPipeline,
}

/// The bind layouts a pass reads its source through, one per [`Filtering`], and the sampler the
/// filtered one binds.
#[derive(Debug)]
struct SourceLayouts {
    filtered: wgpu::BindGroupLayout,
    loaded: wgpu::BindGroupLayout,
    /// The backend's one sampler.
    sampler: wgpu::Sampler,
}

impl SourceLayouts {
    fn group(&self, gpu: &Gpu, view: &wgpu::TextureView, filtering: Filtering) -> wgpu::BindGroup {
        let texture = wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let sampler = wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(&self.sampler),
        };
        let (layout, entries) = match filtering {
            Filtering::Filtered => (&self.filtered, &[texture, sampler][..]),
            Filtering::Loaded => (&self.loaded, &[texture][..]),
        };
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("palantir.backdrop.blur.source"),
            layout,
            entries,
        })
    }

    fn sampled(&self, gpu: &Gpu, spec: SampledSpec) -> Sampled {
        let SampledSpec {
            label,
            format,
            size,
            filtering,
        } = spec;
        let spec = TargetSpec {
            label,
            size: size.max(UVec2::ONE),
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
        };
        let held = ViewedTexture::new(gpu, spec);
        let group = self.group(gpu, &held.view, filtering);
        Sampled { held, group }
    }
}

fn filtering_of(gpu: &Gpu, format: TargetFormat) -> Filtering {
    if format
        .get()
        .guaranteed_format_features(gpu.device.features())
        .flags
        .contains(wgpu::TextureFormatFeatureFlags::FILTERABLE)
    {
        Filtering::Filtered
    } else {
        Filtering::Loaded
    }
}

/// Levels `1..` in one texture, mip `k − 1` holding level `k` of a batch's backdrops from the
/// batch's levels origin, grown to the largest batch seen.
#[derive(Debug)]
struct Levels {
    texture: wgpu::Texture,
    views: Vec<wgpu::TextureView>,
    groups: Vec<wgpu::BindGroup>,
}

impl Levels {
    fn new(gpu: &Gpu, sources: &SourceLayouts, extent: LevelsExtent, ceiling: u32) -> Self {
        let LevelsExtent { first: size, mips } = extent;
        debug_assert!(
            size.max_element() <= ceiling,
            "levels of {size} pass the device's {ceiling} edge"
        );
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("palantir.backdrop.levels"),
            size: texel::extent(size),
            mip_level_count: u32::from(mips),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LEVEL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let views: Vec<_> = (0..u32::from(mips))
            .map(|mip| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("palantir.backdrop.level"),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let groups = views
            .iter()
            .map(|view| sources.group(gpu, view, Filtering::Filtered))
            .collect();
        Self {
            texture,
            views,
            groups,
        }
    }
}

const fn capture_spec(format: TargetFormat, size: UVec2, filtering: Filtering) -> SampledSpec {
    SampledSpec {
        label: "palantir.backdrop.capture",
        format: format.get(),
        size,
        filtering,
    }
}

const fn scratch_spec(size: UVec2) -> SampledSpec {
    SampledSpec {
        label: "palantir.backdrop.scratch",
        format: LEVEL_FORMAT,
        size,
        filtering: Filtering::Filtered,
    }
}

/// The device side of the backdrop blur: its pipelines, the capture, the levels and the scratch
/// the passes write. Textures grow to the largest batch seen, with slack, so a steady frame
/// allocates nothing. Each steps down to what the last
/// [`EXPIRY_FRAMES`](crate::common::expiry_window::EXPIRY_FRAMES) display frames read and goes
/// where none read it, so one full-screen backdrop does not hold its textures for the session.
#[doc(hidden)]
#[derive(Debug)]
pub(crate) struct BackdropBlur {
    filtered: SourcePasses,
    loaded: SourcePasses,
    vertical: wgpu::RenderPipeline,
    sources: SourceLayouts,
    params_layout: wgpu::BindGroupLayout,
    params: DynamicBuffer<ParamsSlot>,
    params_group: wgpu::BindGroup,
    params_bound: usize,
    slots: Vec<ParamsSlot>,
    layout: BlurLayout,
    pub captures: Vec<CaptureTarget>,
    levels: DecayingTexture<Levels, LevelsExtent>,
    scratch: DecayingTexture<Sampled>,
    staging: StagingTarget,
    /// The current expiry window, which every texture of the blur steps down at the end of.
    window: ExpiryWindow,
    ceiling: u32,
}

#[derive(Clone, Copy, Debug)]
struct SampledSpec {
    label: &'static str,
    format: wgpu::TextureFormat,
    size: UVec2,
    filtering: Filtering,
}

#[doc(hidden)]
impl BackdropBlur {
    pub(crate) const SHADER: ShaderBody = ShaderBody {
        label: "palantir.backdrop.blur.shader",
        wgsl: include_str!("blur.wgsl"),
        includes: &[],
        constants: SHADER_CONSTANTS,
    };

    pub(crate) fn new(gpu: &Gpu, sampler: &wgpu::Sampler) -> Self {
        Self::with_loop(gpu, sampler, ResidualLoop::of(&gpu.device.adapter_info()))
    }

    fn with_loop(gpu: &Gpu, sampler: &wgpu::Sampler, residual: ResidualLoop) -> Self {
        let one_loop = vec![(
            "ONE_LOOP",
            f64::from(u8::from(residual == ResidualLoop::One)),
        )];
        let filtered_layout =
            gpu.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("palantir.backdrop.blur.source.filtered.bind_group_layout"),
                    entries: &[
                        texture_binding::texture_entry(0, Filtering::Filtered),
                        texture_binding::sampler_entry(1),
                    ],
                });
        let loaded_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("palantir.backdrop.blur.source.loaded.bind_group_layout"),
                entries: &[texture_binding::texture_entry(0, Filtering::Loaded)],
            });
        let params_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("palantir.backdrop.blur.params.bind_group_layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(size_of::<BlurParams>() as u64),
                    },
                    count: None,
                }],
            });
        let shader = Self::SHADER.module(gpu);
        let pipeline_layout = |source_layout: &wgpu::BindGroupLayout| {
            gpu.pipeline_layout(
                "palantir.backdrop.blur.pipeline_layout",
                &[Some(source_layout), Some(&params_layout)],
            )
        };
        let filtered_pipeline_layout = pipeline_layout(&filtered_layout);
        let loaded_pipeline_layout = pipeline_layout(&loaded_layout);
        let recipe = |label, layout, fragment_entry, constants| PipelineRecipe {
            fragment_entry,
            constants,
            blend: None,
            ..PipelineRecipe::color(label, &shader, layout, LEVEL_FORMAT)
        };
        let tent = "palantir.backdrop.blur.tent";
        let horizontal = "palantir.backdrop.blur.horizontal";
        let recipes = [
            recipe(tent, &filtered_pipeline_layout, "fs_tent", Vec::new()),
            recipe(
                horizontal,
                &filtered_pipeline_layout,
                "fs_horizontal",
                one_loop.clone(),
            ),
            recipe(tent, &loaded_pipeline_layout, "fs_tent_loads", Vec::new()),
            recipe(
                horizontal,
                &loaded_pipeline_layout,
                "fs_horizontal",
                one_loop.clone(),
            ),
            recipe(
                "palantir.backdrop.blur.vertical",
                &filtered_pipeline_layout,
                "fs_vertical",
                one_loop,
            ),
        ];
        let built = gpu
            .pipeline_builds()
            .run(&recipes, |recipe| recipe.build(gpu).pipeline);
        let [
            filtered_tent,
            filtered_horizontal,
            loaded_tent,
            loaded_horizontal,
            vertical,
        ] = <[_; 5]>::try_from(built).expect("a pipeline a recipe");
        let params = DynamicBuffer::uniform(gpu, "palantir.backdrop.blur.params", 16);
        let params_group = params_group(gpu, &params_layout, &params.buffer);
        let ceiling = gpu.max_texture_dimension().get();
        Self {
            filtered: SourcePasses {
                tent: filtered_tent,
                horizontal: filtered_horizontal,
            },
            loaded: SourcePasses {
                tent: loaded_tent,
                horizontal: loaded_horizontal,
            },
            vertical,
            sources: SourceLayouts {
                filtered: filtered_layout,
                loaded: loaded_layout,
                sampler: sampler.clone(),
            },
            params_layout,
            params_bound: params.capacity(),
            params,
            params_group,
            slots: Vec::new(),
            layout: BlurLayout::within(ceiling, gpu.pass_traffic()),
            captures: Vec::new(),
            levels: DecayingTexture::new(),
            scratch: DecayingTexture::new(),
            staging: StagingTarget::new("palantir.backdrop.staging", LEVEL_FORMAT),
            window: ExpiryWindow::default(),
            ceiling,
        }
    }

    fn ensure_capture(&mut self, gpu: &Gpu, format: TargetFormat, size: UVec2) -> usize {
        let at = self
            .captures
            .iter()
            .position(|capture| capture.format == format)
            .unwrap_or_else(|| {
                self.captures.push(CaptureTarget {
                    format,
                    filtering: filtering_of(gpu, format),
                    texture: DecayingTexture::new(),
                });
                self.captures.len() - 1
            });
        let sources = &self.sources;
        let capture = &mut self.captures[at];
        let filtering = capture.filtering;
        capture.texture.reserve(size, self.ceiling, |size| {
            sources.sampled(gpu, capture_spec(format, size, filtering))
        });
        at
    }

    /// Lay out `jobs` in `batches` (the jobs [`Self::encode`] records together), make room for
    /// them once at the most a batch reads, end an expiry window every
    /// [`EXPIRY_FRAMES`](crate::common::expiry_window::EXPIRY_FRAMES) display frames, and write
    /// their parameters, ahead of the copies and passes. `target` is the one the main pass paints,
    /// where the jobs read it in place of a capture; [`Self::encode`] takes the same.
    pub(crate) fn prepare(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        jobs: &[BlurJob],
        batches: impl Iterator<Item = Range<usize>>,
        target: Option<&TargetSource>,
    ) {
        let zero = match target {
            Some(_) => LevelZeroFrom::Target,
            None => LevelZeroFrom::Capture,
        };
        let needs = self.layout.lay_out(jobs, batches, zero);
        self.make_room(ctx.gpu, needs);
        self.staging.decay(ctx.gpu, ctx.frame);
        self.expire(ctx);
        // After the step-down, at the window's peak, so each pass's `source_max` bounds the
        // texture it binds.
        self.write_params(ctx, target);
    }

    fn make_room(&mut self, gpu: &Gpu, needs: BlurNeeds) {
        if let Some((format, size)) = needs.capture {
            self.ensure_capture(gpu, format, size);
        }
        let (sources, ceiling) = (&self.sources, self.ceiling);
        if needs.levels != LevelsExtent::NONE {
            self.levels.reserve(needs.levels, ceiling, |extent| {
                Levels::new(gpu, sources, extent, ceiling)
            });
        }
        if needs.scratch != UVec2::ZERO {
            self.scratch.reserve(needs.scratch, ceiling, |size| {
                sources.sampled(gpu, scratch_spec(size))
            });
        }
        if needs.staging != UVec2::ZERO {
            self.staging.reserve(gpu, needs.staging);
        }
    }

    /// At the end of an expiry window, remake each shared texture at what the window's frames read
    /// at most, or drop it where none read it; [`Self::make_room`] notes each frame's needs.
    fn expire(&mut self, ctx: &GpuCtx<'_>) {
        if !self.window.ends(ctx.frame) {
            return;
        }
        let gpu = ctx.gpu;
        let (sources, ceiling) = (&self.sources, self.ceiling);
        for capture in &mut self.captures {
            let (format, filtering) = (capture.format, capture.filtering);
            capture.texture.step_down(ceiling, |size| {
                sources.sampled(gpu, capture_spec(format, size, filtering))
            });
        }
        self.captures
            .retain(|capture| capture.texture.get().is_some());
        self.levels
            .step_down(ceiling, |extent| Levels::new(gpu, sources, extent, ceiling));
        self.scratch
            .step_down(ceiling, |size| sources.sampled(gpu, scratch_spec(size)));
    }

    /// Drop every texture, as the system runs short of memory; the next frame that blurs makes what
    /// it needs.
    pub(super) fn purge(&mut self) {
        self.captures.clear();
        self.levels.purge();
        self.scratch.purge();
        self.staging.purge();
    }

    fn write_params(&mut self, ctx: &mut GpuCtx<'_>, target: Option<&TargetSource>) {
        self.slots.clear();
        for at in 0..self.layout.jobs().len() {
            let laid = self.layout.jobs()[at];
            debug_assert_eq!(
                laid.layout.first_slot,
                self.slots.len(),
                "a job's parameters start at its first slot"
            );
            self.push_params(laid, target);
        }
        self.params.upload_instances(ctx, &self.slots);
        if self.params.capacity() != self.params_bound {
            self.params_group = params_group(ctx.gpu, &self.params_layout, &self.params.buffer);
            self.params_bound = self.params.capacity();
        }
    }

    /// Copy the footprint of prepared job `at` of `color`, the target the main pass paints, into
    /// its capture past the batch's capture origin, for a frame whose jobs do not read the target
    /// itself.
    pub(crate) fn copy_capture(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        at: usize,
        color: &wgpu::Texture,
    ) {
        let LaidJob { job, layout } = self.layout.jobs()[at];
        let footprint = job.footprint;
        let capture = self.capture_of(job.format);
        debug_assert!(
            footprint.max().x <= color.width() && footprint.max().y <= color.height(),
            "a footprint lies on its surface"
        );
        let into = footprint.min - layout.capture_origin;
        debug_assert!(
            into.x + footprint.size.x <= capture.target().held.texture.width()
                && into.y + footprint.size.y <= capture.target().held.texture.height(),
            "the capture holds its batch's footprints"
        );
        TexelRegion {
            texture: color,
            rect: footprint,
        }
        .copy_onto(encoder, &capture.target().held.texture, into);
    }

    /// What prepared job `job` reads as level 0: `target` where sampled, else its capture.
    fn level_zero<'a>(&'a self, job: &BlurJob, target: Option<&'a TargetSource>) -> LevelZero<'a> {
        if let Some(target) = target {
            return LevelZero {
                group: &target.group,
                filtering: target.filtering,
            };
        }
        let capture = self.capture_of(job.format);
        LevelZero {
            group: &capture.target().group,
            filtering: capture.filtering,
        }
    }

    /// The group `view`, a painted target of `format`, is read through as level 0.
    pub(crate) fn target_source(
        &self,
        gpu: &Gpu,
        view: &wgpu::TextureView,
        format: TargetFormat,
        size: UVec2,
    ) -> TargetSource {
        let filtering = filtering_of(gpu, format);
        TargetSource {
            group: self.sources.group(gpu, view, filtering),
            size,
            filtering,
        }
    }

    fn capture_of(&self, format: TargetFormat) -> &CaptureTarget {
        self.captures
            .iter()
            .find(|c| c.format == format)
            .expect("a prepared job has its capture")
    }

    /// Record the passes of prepared jobs `batch`, which read one capture, or `target` where they
    /// were prepared to: their tents a level to
    /// a pass, then per scratch round the residual across into it and down into each job's
    /// texels of its [`BlurJob::dst`], which `dsts` gives, a pass a destination. A staged job's
    /// down goes into its place of the staging target, one pass for the round, then a copy onto
    /// its destination. Every pass draws each job under its own scissor.
    pub(crate) fn encode<'v>(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        batch: Range<usize>,
        target: Option<&TargetSource>,
        dsts: impl Fn(ResultTexture) -> ResultTarget<'v>,
    ) {
        let jobs = &self.layout.jobs()[batch];
        let first = &jobs[0];
        debug_assert!(
            jobs.iter().all(|laid| laid.job.format == first.job.format
                && laid.job.surface == first.job.surface
                && laid.layout.capture_origin == first.layout.capture_origin
                && laid.layout.levels_origin == first.layout.levels_origin),
            "jobs encoded together are one batch, which reads one capture and one set of levels"
        );
        let zero = self.level_zero(&first.job, target);
        let level_groups = self.levels.get().map(|l| &*l.groups);
        let level_views = self.levels.get().map(|l| &*l.views);
        let source_of = |level: u8| match level {
            0 => zero.group,
            k => &level_groups.expect("a blurred level has its levels")[usize::from(k) - 1],
        };
        let passes_of = |level: u8| {
            if level == 0 && zero.filtering == Filtering::Loaded {
                &self.loaded
            } else {
                &self.filtered
            }
        };
        let deepest = jobs
            .iter()
            .map(|laid| laid.job.plan.levels())
            .max()
            .unwrap_or(0);
        for k in 1..=deepest {
            let view = &level_views.expect("a blurred level has its levels")[usize::from(k) - 1];
            let draws = jobs.iter().filter(|laid| laid.job.plan.levels() >= k).map(
                |&LaidJob { job, layout }| {
                    let written =
                        blur_layout::level_region(job.region, job.plan.levels(), k, job.surface);
                    Draw {
                        pipeline: &passes_of(k - 1).tent,
                        source: source_of(k - 1),
                        slot: layout.first_slot + usize::from(k) - 1,
                        scissor: URect {
                            min: written.min - layout.origin(k),
                            size: written.size,
                        },
                    }
                },
            );
            self.pass(encoder, view, draws);
        }
        let residual =
            |laid: &LaidJob| laid.layout.first_slot + usize::from(laid.job.plan.levels());
        let scratch = self.scratch.get().expect("prepared");
        for round in jobs.chunk_by(|a, b| a.layout.scratch_round == b.layout.scratch_round) {
            let across = round.iter().map(|laid| Draw {
                pipeline: &passes_of(laid.job.plan.levels()).horizontal,
                source: source_of(laid.job.plan.levels()),
                slot: residual(laid),
                scissor: URect {
                    min: laid.layout.scratch_origin,
                    size: laid.job.region.size,
                },
            });
            self.pass(encoder, &scratch.held.view, across);
            let staged_rect = |laid: &LaidJob| URect {
                min: laid.layout.scratch_origin,
                size: laid.job.dst_rect().size,
            };
            if round.iter().any(|laid| laid.layout.staged) {
                {
                    let mut pass = self.staging.begin_pass(encoder);
                    let down = round
                        .iter()
                        .filter(|laid| laid.layout.staged)
                        .map(|laid| Draw {
                            pipeline: &self.vertical,
                            source: &scratch.group,
                            slot: residual(laid) + 1,
                            scissor: staged_rect(laid),
                        });
                    self.draw(&mut pass, down);
                }
                for laid in round.iter().filter(|laid| laid.layout.staged) {
                    let dst = dsts(laid.job.dst);
                    self.staging.copy_to(
                        encoder,
                        staged_rect(laid),
                        dst.texture,
                        laid.job.dst_origin,
                    );
                }
            }
            // Rounds are few jobs, so a scan beats a sort that would reorder the slots.
            for (at, laid) in round.iter().enumerate() {
                let dst = laid.job.dst;
                if laid.layout.staged || round[..at].iter().any(|before| before.job.dst == dst) {
                    continue;
                }
                let down = round[at..]
                    .iter()
                    .filter(|other| other.job.dst == dst)
                    .map(|other| Draw {
                        pipeline: &self.vertical,
                        source: &scratch.group,
                        slot: residual(other) + 1,
                        scissor: other.job.dst_rect(),
                    });
                self.pass(encoder, dsts(dst).view, down);
            }
        }
    }

    fn push_params(&mut self, laid: LaidJob, target: Option<&TargetSource>) {
        let LaidJob {
            job:
                BlurJob {
                    plan,
                    surface,
                    format,
                    region,
                    dst_origin,
                    ..
                },
            layout,
        } = laid;
        let scratch_origin = layout.scratch_origin;
        let levels = plan.levels();
        let capture_max = target.map_or_else(
            || texel::size(&self.capture_of(format).target().held.texture),
            |target| target.size,
        );
        let mip_max = |level: u8| {
            let levels = self.levels.get().expect("a blurred level has its levels");
            texel::size(&levels.texture) >> u32::from(level - 1)
        };
        let source_max = |level: u8| match level {
            0 => capture_max,
            k => mip_max(k).max(UVec2::ONE),
        };
        let mut slot = |params: BlurParams| {
            self.slots.push(ParamsSlot {
                params,
                pad: [0; PARAMS_SLOT_BYTES - size_of::<BlurParams>()],
            });
        };
        for k in 1..=levels {
            slot(BlurParams {
                target_to_lattice: layout.origin(k).as_ivec2(),
                level_size: blur_layout::level_extent(surface, k - 1).as_ivec2(),
                source_origin: layout.origin(k - 1).as_ivec2(),
                source_max: last_texel(source_max(k - 1)),
                ..BlurParams::EMPTY
            });
        }
        let taps = taps_of(plan);
        let radius = i32::from(plan.radius());
        let level_size = blur_layout::level_extent(surface, levels).as_ivec2();
        let to_scratch = region.min.as_ivec2() - scratch_origin.as_ivec2();
        slot(BlurParams {
            target_to_lattice: to_scratch,
            level_size,
            source_origin: layout.origin(levels).as_ivec2(),
            source_max: last_texel(source_max(levels)),
            radius,
            taps,
            ..BlurParams::EMPTY
        });
        let apron = plan.apron() as i32;
        // A read past the region lands on another job's scratch texels or none, outside the
        // support of every texel the backdrop shows.
        let lands = if layout.staged {
            scratch_origin
        } else {
            dst_origin
        };
        slot(BlurParams {
            target_to_lattice: region.min.as_ivec2() - IVec2::splat(apron) - lands.as_ivec2(),
            level_size,
            source_origin: to_scratch,
            source_max: last_texel(scratch_origin + region.size),
            radius,
            taps,
            pad: [0; 3],
        });
    }

    fn pass<'a>(
        &'a self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        draws: impl Iterator<Item = Draw<'a>>,
    ) {
        let mut pass = color_pass::begin(
            encoder,
            "palantir.backdrop.blur",
            target,
            wgpu::LoadOp::Load,
        );
        self.draw(&mut pass, draws);
    }

    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'_>, draws: impl Iterator<Item = Draw<'a>>) {
        for draw in draws {
            let Draw {
                pipeline,
                source,
                slot,
                scissor,
            } = draw;
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, source, &[]);
            pass.set_bind_group(
                1,
                &self.params_group,
                &[(slot * PARAMS_SLOT_BYTES) as wgpu::DynamicOffset],
            );
            pass.set_scissor_rect(scissor.min.x, scissor.min.y, scissor.size.x, scissor.size.y);
            pass.draw(0..3, 0..1);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Draw<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    source: &'a wgpu::BindGroup,
    slot: usize,
    scissor: URect,
}

impl BlurParams {
    const EMPTY: Self = Self {
        target_to_lattice: IVec2::ZERO,
        level_size: IVec2::ONE,
        source_origin: IVec2::ZERO,
        source_max: IVec2::ZERO,
        radius: 0,
        pad: [0; 3],
        taps: [[0.0; 4]; TAP_VEC4S],
    };
}

fn taps_of(plan: BlurPlan) -> [[f32; 4]; TAP_VEC4S] {
    let mut taps = [[0.0; 4]; TAP_VEC4S];
    for (i, w) in plan.taps().into_iter().enumerate() {
        taps[i / 4][i % 4] = w;
    }
    taps
}

const fn last_texel(size: UVec2) -> IVec2 {
    IVec2::new(size.x as i32 - 1, size.y as i32 - 1)
}

fn params_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    params: &wgpu::Buffer,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("palantir.backdrop.blur.params"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: params,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<BlurParams>() as u64),
            }),
        }],
    })
}

/// The numbers [`BackdropBlur::SHADER`] takes from the Rust types that own them.
const SHADER_CONSTANTS: &[ShaderConstant] = &[ShaderConstant::uint(
    "TAP_VEC4S",
    BlurPlan::MAX_TAPS.div_ceil(4) as u32,
)];

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::device::gpu::Gpu;
    use crate::gpu::atlas_memory::AtlasUse;
    use crate::gpu::backdrop::backdrop_blur::{BackdropBlur, BlurJob, ResultTarget};
    use crate::gpu::resource::gpu_ctx::GpuCtx;
    use crate::gpu::resource::staging_target::StagingTarget;
    use crate::gpu::texel::TargetFormat;
    use glam::UVec2;
    use std::iter;

    impl BackdropBlur {
        pub(crate) fn memory(&self, name: &'static str) -> AtlasUse {
            let captures = self
                .captures
                .iter()
                .map(|capture| &capture.target().held.texture);
            let levels = self.levels.get().map(|levels| &levels.texture);
            let scratch = self.scratch.get().map(|scratch| &scratch.held.texture);
            AtlasUse::scratch(name, captures.chain(levels).chain(scratch))
        }

        pub(crate) const fn staging(&self) -> &StagingTarget {
            &self.staging
        }

        /// The capture a surface of `size` and `format` renders into, grown to fit.
        pub(crate) fn capture_view(
            &mut self,
            gpu: &Gpu,
            format: TargetFormat,
            size: UVec2,
        ) -> &wgpu::TextureView {
            let at = self.ensure_capture(gpu, format, size);
            &self.captures[at].target().held.view
        }

        /// Blur each of `jobs` from its capture into its slot of `dst`, a `LEVEL_FORMAT` target
        /// every job's destination names. The capture must hold each job's region grown by its
        /// plan's reach.
        pub(crate) fn run(
            &mut self,
            ctx: &mut GpuCtx<'_>,
            jobs: &[BlurJob],
            dst: ResultTarget<'_>,
        ) {
            let all = 0..jobs.len();
            self.prepare(ctx, jobs, iter::once(all.clone()), None);
            self.encode(ctx.encoder, all, None, |_| dst);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod bench;

#[cfg(test)]
mod tests;
