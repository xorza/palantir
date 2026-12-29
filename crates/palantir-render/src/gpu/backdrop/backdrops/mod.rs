//! A frame's backdrops on the device: their blurs, cached across frames, and the results their
//! quads composite.
//!
//! # Decisions
//!
//! - **Results live in the pool's half-float list.** A result within half a page shares the pages,
//!   one larger takes a scratch texture of its own, rounded on the scratch ladder, reused and
//!   expired as the pool's scratch is (`src/gpu/AGENTS.md`, Atlases), as does one the frame's own
//!   results leave no page for. The pool evicts the results no frame read this display frame or
//!   the last, past its soft budget, and at four full pages those this frame did not. Refused: the
//!   results atlas of its own, which doubled to the device's edge for one full-window glass and
//!   copied every result back when it shrank.
//! - **A composite binds the one texture its result lies in**, a page or a scratch texture, so a
//!   draw splits where its result's texture changes, as WebRender binds each batch's textures.
//!   Refused: every page and the scratch texture in one group, a choice among five in the shader,
//!   which V3D compiles in full, the B-spline five times: 619 → 1340 instructions, and the board's
//!   `modal/scrolling` +6.9 % (`docs/research/2026-11-12-atlas-pool-measurements.md`).

use crate::common::keyed_slab::KeyedSlab;
use crate::device::gpu::FilledBuffer;
use crate::device::gpu::Gpu;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_format::AtlasFormat;
use crate::gpu::atlas::atlas_handle::{AtlasHandle, Evicted, Placement};
use crate::gpu::atlas::atlas_textures::AtlasTextures;
use crate::gpu::atlas::error::AtlasError;
use crate::gpu::atlas::scratch_cache::{EvictedScratch, ScratchId};
use crate::gpu::atlas::tenant::{ItemOwner, Tenant};
use crate::gpu::backdrop::backdrop_blur::blur_pipelines::BlurPipelines;
use crate::gpu::backdrop::backdrop_blur::{BackdropBlur, BlurJob, ResultTarget, TargetSource};
use crate::gpu::backdrop::spectrum_tables::SpectrumTables;
use crate::gpu::pipeline::effect_pipeline::backdrop_groups::{
    BackdropGroups, CompositeBound, CompositeGroups, ResultTexture,
};
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::resource::dynamic_buffer::DynamicBuffer;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::texel::TargetFormat;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::backdrop_row::{BackdropRow, BackdropSource, MaterialLook};
use glam::{UVec2, Vec2};
use palantir_core::RgbaF32;
use palantir_core::parts::{BackdropKey, BackdropKeys, RgbaF16, SPECTRUM_SAMPLES};
use std::ops::Range;

/// How a backdrop's composite finds its result and, for a material, holds and covers it, as
/// `effect/backdrop.wgsl` declares `PalantirBackdrop`: the result's texel coordinate of the
/// lattice's first texel, the physical px of a texel (0 for a backdrop that shows `clear`), the
/// rect it reads `(min, max)`, and the material's look ([`MaterialLook`]).
#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BackdropSlot {
    pub offset: Vec2,
    pub lattice: f32,
    max_luminance: f32,
    clear: [f32; 3],
    min_luminance: f32,
    reads: [f32; 4],
    fill: [f32; 4],
    fill_axis: [f32; 4],
    border_color: [f32; 4],
    border_width: f32,
    fill_kind: u32,
    fill_lut_row: u32,
    /// WGSL rounds the struct's size up to its 16-byte alignment.
    pad: f32,
}

impl BackdropSlot {
    fn of(row: &BackdropRow, shown: Shown) -> Self {
        let (offset, lattice, clear) = match shown {
            Shown::Result(placed) => {
                let capture = row.capture;
                let apron = UVec2::splat(capture.plan.apron());
                let offset = (placed.origin + apron).as_vec2() - capture.region.min.as_vec2();
                (offset, capture.plan.lattice() as f32, [0.0; 3])
            }
            Shown::Clear(clear) => (Vec2::ZERO, 0.0, clear),
        };
        let look = row.look.unwrap_or(MaterialLook::PLAIN);
        let lanes = |color: RgbaF16| {
            let color = RgbaF32::from(color);
            [color.r, color.g, color.b, color.a]
        };
        Self {
            offset,
            lattice,
            max_luminance: look.max_luminance,
            clear,
            min_luminance: look.min_luminance,
            reads: [
                row.reads.min.x,
                row.reads.min.y,
                row.reads.max().x,
                row.reads.max().y,
            ],
            fill: lanes(look.fill.color),
            fill_axis: look.fill_axis.lanes(),
            border_color: lanes(look.border_color),
            border_width: look.border_width,
            fill_kind: look.fill.kind.0,
            fill_lut_row: look.fill.lut_row.0,
            pad: 0.0,
        }
    }
}

/// One cell of `SpectrumTables` as `effect/backdrop.wgsl` declares `PalantirSpectrumCell`, each
/// `vec3` padded to WGSL's 16-byte alignment.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct SpectrumCell {
    weight: [f32; 4],
    cumulative: [f32; 4],
    moment: [f32; 4],
}

impl SpectrumCell {
    fn table() -> [Self; SPECTRUM_SAMPLES] {
        let tables = SpectrumTables::new();
        let pad = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
        std::array::from_fn(|j| Self {
            weight: pad(tables.weights[j]),
            cumulative: pad(tables.cumulative[j]),
            moment: pad(tables.moments[j]),
        })
    }
}

/// A new slot's edges round up to this many texels, so a backdrop that grows a few px a frame
/// keeps its slot.
const SLOT_GRANULE: u32 = 16;

#[doc(hidden)]
pub const RESULTS: AtlasFormat = AtlasFormat::Rgba16F;

/// What a kept result holds, under the plan and region its row names; the backdrop ledger says
/// what it blurred. The texels its blur may write, the result and its apron rounded up to
/// [`SLOT_GRANULE`], are the item's placement or the scratch texture's size.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept {
    Item(AtlasHandle),
    Scratch(ScratchId),
    /// The linear clear the backdrop shows, as the target holds it: its fill alone, or a result
    /// no texture this device makes holds.
    Clear([f32; 3]),
}

#[doc(hidden)]
impl Kept {
    pub fn placed(self, pool: &AtlasPool) -> Option<Placed> {
        match self {
            Self::Item(handle) => pool.placement(handle).map(Placed::page),
            Self::Scratch(id) => pool.scratch_size(id).map(|_| Placed::scratch(id)),
            Self::Clear(_) => None,
        }
    }

    fn holds(self, pool: &AtlasPool, size: UVec2) -> bool {
        match self {
            Self::Item(handle) => pool
                .placement(handle)
                .is_some_and(|held| held.size.as_uvec2().cmpge(size).all()),
            Self::Scratch(id) => pool.scratch_holds(id, size),
            Self::Clear(_) => false,
        }
    }

    /// Give the result's texels back to `pool`; an evicted item is nothing to give.
    fn release(self, pool: &mut AtlasPool) {
        match self {
            Self::Item(handle) => pool.release(handle),
            Self::Scratch(id) => pool.release_scratch(id),
            Self::Clear(_) => {}
        }
    }
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResultKey {
    pub owner: RenderOwnerId,
    pub key: BackdropKey,
}

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub texture: ResultTexture,
    pub origin: UVec2,
}

#[derive(Clone, Copy, Debug)]
enum Shown {
    Result(Placed),
    Clear([f32; 3]),
}

#[doc(hidden)]
#[derive(Debug)]
pub struct BackdropFrame<'a> {
    pub buffer: &'a RenderBuffer,
    pub owner: RenderOwnerId,
    pub format: TargetFormat,
    pub clear: RgbaF16,
    /// The backbuffer the main pass paints, where the frame paints through one; a pass can sample
    /// it, so the blurs read it in place of a capture.
    pub backbuffer: Option<FrameBackbuffer<'a>>,
}

/// A backbuffer the blurs read, and the group they read it through, kept beside its render
/// stream's: made on the first frame that blurs from it, dropped when the backbuffer is remade.
#[derive(Debug)]
pub struct FrameBackbuffer<'a> {
    pub(crate) view: &'a wgpu::TextureView,
    pub(crate) size: UVec2,
    pub(crate) source: &'a mut Option<TargetSource>,
}

/// The backdrops that capture at one break of the main pass, and their blurs, which run in one
/// set of passes.
#[derive(Clone, Debug)]
pub(crate) struct BlurBreak {
    pub(crate) barrier: u32,
    pub(crate) jobs: Range<usize>,
}

/// Every window's backdrops blurred into the pool's half-float list, a slot each, kept while what
/// lies under each holds, and the groups their quads read them through. The device side is made
/// once an effect that reads a backdrop is wanted ([`Self::make_ready`]), so an app with none pays
/// for no pipeline; its buffers grow to the largest frame seen, and the blur's textures expire
/// after idle.
///
/// Past its soft budget the pool evicts results no frame read this display frame or the last,
/// from any window; each submit's end lists them ([`Self::evicted`]) for each window's backdrop
/// ledger to drop. A result this frame's own leave no page for takes a scratch texture.
#[doc(hidden)]
#[derive(Debug)]
pub struct Backdrops {
    /// Each kept result; its pool item or scratch texture carries its entry's slot as its tag, so
    /// an eviction finds its backdrop.
    pub results: KeyedSlab<ResultKey, Kept>,
    evicted: Vec<ResultKey>,
    jobs: Vec<BlurJob>,
    breaks: Vec<BlurBreak>,
    pub slots: Vec<BackdropSlot>,
    /// The texture each of [`Self::slots`] reads; `None` for one that shows its clear.
    slot_reads: Vec<Option<ResultTexture>>,
    /// What a backdrop's composite group binds through ([`TextureBinding::backdrop_group`]).
    binding: TextureBinding,
    pub resources: Option<BackdropResources>,
}

/// What [`Backdrops`] holds on the device once a frame has a backdrop: the slot table, the
/// spectrum a lens spreads ([`SpectrumCell`]), the groups over them made after the pool's
/// commit, and the blur.
#[derive(Debug)]
pub struct BackdropResources {
    blur: BackdropBlur,
    slot_buffer: DynamicBuffer<BackdropSlot>,
    spectrum: wgpu::Buffer,
    pub groups: Option<CompositeGroups>,
}

impl BackdropResources {
    fn new(gpu: &Gpu, binding: &TextureBinding) -> Self {
        let spectrum_table = SpectrumCell::table();
        Self {
            blur: BackdropBlur::new(gpu, binding.sampler()),
            slot_buffer: DynamicBuffer::storage(gpu, "palantir.backdrop.slots", 4),
            spectrum: gpu.create_filled_buffer(
                FilledBuffer {
                    label: "palantir.backdrop.spectrum",
                    size: size_of_val(&spectrum_table) as u64,
                    usage: wgpu::BufferUsages::STORAGE,
                },
                &[bytemuck::cast_slice(&spectrum_table)],
            ),
            groups: None,
        }
    }

    fn group(
        &self,
        gpu: &Gpu,
        binding: &TextureBinding,
        result: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        binding.backdrop_group(gpu, result, &self.slot_buffer.buffer, &self.spectrum)
    }
}

#[doc(hidden)]
impl Backdrops {
    pub fn new(binding: &TextureBinding) -> Self {
        Self {
            results: KeyedSlab::default(),
            evicted: Vec::new(),
            jobs: Vec::new(),
            breaks: Vec::new(),
            slots: Vec::new(),
            slot_reads: Vec::new(),
            binding: binding.clone(),
            resources: None,
        }
    }

    pub const fn is_ready(&self) -> bool {
        self.resources.is_some()
    }

    /// Makes the device side ahead of the first frame with a backdrop, and hands out the blur's
    /// pipelines, which it leaves to build.
    pub(crate) fn make_ready(&mut self, gpu: &Gpu) -> &BlurPipelines {
        let resources = self
            .resources
            .get_or_insert_with(|| BackdropResources::new(gpu, &self.binding));
        &resources.blur.pipelines
    }

    /// The blur's pipelines, which a frame that blurs builds where nothing has; `None` before
    /// [`Self::make_ready`].
    pub(crate) fn passes(&self) -> Option<&BlurPipelines> {
        self.resources
            .as_ref()
            .map(|resources| &resources.blur.pipelines)
    }

    /// The groups the last prepared frame's backdrops read through; `None` before the first.
    pub fn groups(&self) -> Option<BackdropGroups<'_>> {
        let groups = self.resources.as_ref()?.groups.as_ref()?;
        Some(BackdropGroups {
            groups,
            slot_reads: &self.slot_reads,
        })
    }

    /// Give each of the frame's backdrops its result: a blur into a slot of `pool`'s half-float
    /// list for one that captures, else the result it holds. Drops the results of the owner's
    /// backdrops that left and those the pool evicted.
    pub fn prepare(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        frame: BackdropFrame<'_>,
        pool: &mut AtlasPool,
    ) {
        let BackdropFrame {
            buffer,
            owner,
            format,
            clear,
            backbuffer,
        } = frame;
        self.evict(owner, &buffer.live_backdrops, pool);
        self.jobs.clear();
        self.breaks.clear();
        self.slots.clear();
        self.slot_reads.clear();
        if buffer.backdrops.is_empty() && self.resources.is_none() {
            return;
        }
        self.make_ready(ctx.gpu);
        // Every result the frame reads is stamped first, so making room for one never evicts
        // another, nor a purge takes one the frame drew. An evicted one is dropped below.
        for capture in buffer.backdrops.iter().map(|row| row.capture) {
            match self.results.get(&ResultKey {
                owner,
                key: capture.key,
            }) {
                Some(&Kept::Item(handle)) => {
                    let _ = pool.stamp(handle);
                }
                Some(&Kept::Scratch(id)) => {
                    let _ = pool.stamp_scratch(id);
                }
                Some(Kept::Clear(_)) | None => {}
            }
        }
        let surface = buffer.display.physical;
        let held_clear = held_clear(clear, format);
        for row in &buffer.backdrops {
            let BackdropRow {
                capture, source, ..
            } = *row;
            let at = ResultKey {
                owner,
                key: capture.key,
            };
            let shown = match source {
                BackdropSource::Capture { barrier } => {
                    let size = capture.region.size + UVec2::splat(2 * capture.plan.apron());
                    let kept = match self.slot_for(at, size, pool) {
                        Ok(kept) => kept,
                        // No frame finds room: the backdrop shows its clear until it changes.
                        Err(oversized) => {
                            log::warn!("a backdrop shows its clear: {oversized}");
                            self.file(at, Kept::Clear(held_clear));
                            self.push_slot(row, Shown::Clear(held_clear));
                            continue;
                        }
                    };
                    let placed = kept
                        .placed(pool)
                        .expect("a slot just found lies in the pool");
                    let job = self.jobs.len();
                    match self.breaks.last_mut() {
                        Some(last) if last.barrier == barrier => last.jobs.end = job + 1,
                        last => {
                            debug_assert!(
                                last.is_none_or(|last| last.barrier < barrier),
                                "backdrops stand in paint order"
                            );
                            self.breaks.push(BlurBreak {
                                barrier,
                                jobs: job..job + 1,
                            });
                        }
                    }
                    self.jobs.push(BlurJob {
                        plan: capture.plan,
                        surface,
                        format,
                        footprint: capture.footprint,
                        region: capture.region,
                        dst: placed.texture,
                        dst_origin: placed.origin,
                    });
                    Shown::Result(placed)
                }
                BackdropSource::Clear => {
                    self.drop_result(at, pool);
                    self.file(at, Kept::Clear(held_clear));
                    Shown::Clear(held_clear)
                }
                BackdropSource::Hidden => {
                    self.slots.push(BackdropSlot::default());
                    self.slot_reads.push(None);
                    continue;
                }
                BackdropSource::Held => {
                    let shown = self.results.get(&at).and_then(|&kept| match kept {
                        Kept::Clear(kept) => Some(Shown::Clear(kept)),
                        Kept::Item(_) | Kept::Scratch(_) => kept.placed(pool).map(Shown::Result),
                    });
                    if let Some(shown) = shown {
                        shown
                    } else {
                        // Evicted after this window's frame decided, by another window's frame
                        // or the pool: the frame shows the clear and its ledger captures again.
                        self.results.remove(&at);
                        self.evicted.push(at);
                        Shown::Clear(held_clear)
                    }
                }
            };
            self.push_slot(row, shown);
        }
        let resources = self.resources.as_mut().expect("made above");
        let blur = &mut resources.blur;
        let target = backbuffer.filter(|_| !self.jobs.is_empty()).map(
            |FrameBackbuffer { view, size, source }| {
                &*source.get_or_insert_with(|| blur.target_source(ctx.gpu, view, format, size))
            },
        );
        // Prepared on a frame with no job too, so its scratch decays.
        blur.prepare(
            ctx,
            &self.jobs,
            self.breaks.iter().map(|at| at.jobs.clone()),
            target,
        );
        resources.slot_buffer.upload_instances(ctx, &self.slots);
    }

    /// Make the composite groups follow `textures`, after the pool's commit: again where a view
    /// of the list or the slot table moved, and one per scratch texture this frame's results lie
    /// in that has none.
    pub fn follow(&mut self, gpu: &Gpu, textures: &AtlasTextures) {
        let Some(resources) = &mut self.resources else {
            return;
        };
        let bound = CompositeBound {
            generation: textures.generation(RESULTS),
            capacity: resources.slot_buffer.capacity(),
        };
        let stale = resources
            .groups
            .as_ref()
            .is_none_or(|groups| groups.bound != bound);
        if stale {
            let binding = &self.binding;
            resources.groups = Some(CompositeGroups {
                absent: resources.group(gpu, binding, textures.absent_view(RESULTS)),
                pages: std::array::from_fn(|idx| {
                    textures
                        .page_view(RESULTS, idx)
                        .map(|view| resources.group(gpu, binding, view))
                }),
                scratch: Vec::new(),
                bound,
            });
        }
        for read in self.slot_reads.iter().flatten() {
            let ResultTexture::Scratch(id) = *read else {
                continue;
            };
            let slot = id.idx as usize;
            let groups = resources.groups.as_ref().expect("made above");
            if groups.scratch.get(slot).is_none_or(Option::is_none) {
                let view = textures
                    .scratch_view(id)
                    .expect("a held scratch was committed");
                let group = resources.group(gpu, &self.binding, view);
                let scratch = &mut resources.groups.as_mut().expect("made above").scratch;
                if scratch.len() <= slot {
                    scratch.resize_with(slot + 1, || None);
                }
                scratch[slot] = Some(group);
            }
        }
    }

    /// File `row`'s slot of the table, showing `shown`.
    fn push_slot(&mut self, row: &BackdropRow, shown: Shown) {
        self.slots.push(BackdropSlot::of(row, shown));
        self.slot_reads.push(match shown {
            Shown::Result(placed) => Some(placed.texture),
            Shown::Clear(_) => None,
        });
    }

    /// Drop the blur's textures, and the composite groups, as the pool's purge freed textures they
    /// bind; the next frame's [`Self::follow`] makes them again. Not a follow, which would make the
    /// last frame's scratch groups over textures the purge may have dropped.
    pub(crate) fn purge(&mut self) {
        let Some(resources) = &mut self.resources else {
            return;
        };
        resources.groups = None;
        resources.blur.purge();
    }

    /// Drop the results the pool evicted since the last drain, and list each for its window's
    /// ledger: at the end of each submit after the pool's decay, and after a purge, so a window's
    /// next frame captures again what either took. Refused: the drain in [`Self::prepare`] alone,
    /// which showed a result the decay or a purge took as its clear for a frame.
    pub fn drop_evicted(&mut self, pool: &mut AtlasPool) {
        let Self {
            results, evicted, ..
        } = self;
        // A slot whose result went before the drain holds another's, or none.
        let mut drop_taken = |tag: u32, gone: Kept| {
            evicted.extend(results.remove_slot_if(tag, |&kept| kept == gone));
        };
        for Evicted { handle, tag } in pool.drain_evicted(Tenant::Backdrops) {
            drop_taken(tag, Kept::Item(handle));
        }
        for EvictedScratch { id, tag } in pool.drain_evicted_scratch(Tenant::Backdrops) {
            drop_taken(tag, Kept::Scratch(id));
        }
    }

    /// Drop the results of `owner`'s backdrops not in `live`.
    fn evict(&mut self, owner: RenderOwnerId, live: &BackdropKeys, pool: &mut AtlasPool) {
        self.results.retain(|at, kept| {
            let keep = at.owner != owner || live.contains(at.key);
            if !keep {
                kept.release(pool);
            }
            keep
        });
    }

    pub fn retire(&mut self, owner: RenderOwnerId, pool: &mut AtlasPool) {
        self.evict(owner, &BackdropKeys::default(), pool);
        self.forget_evicted(owner);
    }

    /// Texels for a blur of `size` for backdrop `at`: its cached result's when they hold it, in a
    /// scratch texture still near its size, else new ones rounded up to [`SLOT_GRANULE`], on a page
    /// or, past half a page or where this frame's items fill the pages, a scratch texture, which
    /// only the device's edge refuses, [`AtlasError::Oversized`].
    pub fn slot_for(
        &mut self,
        at: ResultKey,
        size: UVec2,
        pool: &mut AtlasPool,
    ) -> Result<Kept, AtlasError> {
        let size = size.map(|edge| edge.next_multiple_of(SLOT_GRANULE));
        if let Some(&kept) = self.results.get(&at)
            && kept.holds(pool, size)
        {
            return Ok(kept);
        }
        self.drop_result(at, pool);
        let scratch = pool.list(RESULTS).prefers_scratch(size);
        let filed = self.results.try_insert_with(at, |tag| {
            let owner = ItemOwner {
                tenant: Tenant::Backdrops,
                tag,
            };
            let kept = if scratch {
                Kept::Scratch(pool.acquire_scratch(RESULTS, owner, size)?)
            } else {
                match pool.allocate(RESULTS, owner, size) {
                    Ok(allocation) => Kept::Item(allocation.handle),
                    Err(AtlasError::Full) => {
                        Kept::Scratch(pool.acquire_scratch(RESULTS, owner, size)?)
                    }
                    Err(oversized @ AtlasError::Oversized { .. }) => {
                        unreachable!("a result within half a page fits a page: {oversized}")
                    }
                }
            };
            Ok(kept)
        });
        filed.copied()
    }

    fn file(&mut self, at: ResultKey, kept: Kept) {
        if let Some(held) = self.results.get_mut(&at) {
            *held = kept;
        } else {
            self.results.insert(at, kept);
        }
    }

    pub fn drop_result(&mut self, at: ResultKey, pool: &mut AtlasPool) {
        if let Some(kept) = self.results.remove(&at) {
            kept.release(pool);
        }
    }

    pub fn evicted(&self, owner: RenderOwnerId) -> impl Iterator<Item = BackdropKey> {
        self.evicted
            .iter()
            .filter(move |at| at.owner == owner)
            .map(|at| at.key)
    }

    pub fn forget_evicted(&mut self, owner: RenderOwnerId) {
        self.evicted.retain(|at| at.owner != owner);
    }

    pub(crate) fn breaks(&self) -> &[BlurBreak] {
        &self.breaks
    }

    /// Copy the footprints of break `at`'s backdrops out of `color`, the main pass's target, into
    /// their capture, for a frame whose blurs do not read the target itself.
    pub(crate) fn copy_break(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        at: &BlurBreak,
        color: &wgpu::Texture,
    ) {
        let blur = self.blur();
        for job in at.jobs.clone() {
            blur.copy_capture(encoder, job, color);
        }
    }

    /// Record the blurs of break `at`, which read `source`, the main pass's target, where it is
    /// sampled, else what [`Self::copy_break`] copied.
    pub(crate) fn blur_break(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        at: &BlurBreak,
        source: Option<&TargetSource>,
        textures: &AtlasTextures,
    ) {
        let pages = textures.views(RESULTS);
        let committed = "a result's texture was committed";
        self.blur()
            .encode(encoder, at.jobs.clone(), source, |dst| match dst {
                ResultTexture::Page(page) => ResultTarget {
                    texture: textures
                        .page_texture(RESULTS, usize::from(page))
                        .expect(committed),
                    view: pages[usize::from(page)],
                },
                ResultTexture::Scratch(id) => ResultTarget {
                    texture: textures.scratch_texture(id).expect(committed),
                    view: textures.scratch_view(id).expect(committed),
                },
            });
    }

    const fn blur(&self) -> &BackdropBlur {
        &self
            .resources
            .as_ref()
            .expect("a frame that blurs made its blur")
            .blur
    }
}

impl Placed {
    fn page(placement: Placement) -> Self {
        Self {
            texture: ResultTexture::Page(placement.page),
            origin: placement.origin.as_uvec2(),
        }
    }

    const fn scratch(id: ScratchId) -> Self {
        Self {
            texture: ResultTexture::Scratch(id),
            origin: UVec2::ZERO,
        }
    }
}

/// The linear color a target of `format` holds where cleared to `clear`, as a backdrop's capture
/// reads it back, rounded to `f16` as its blur stores it: an 8-bit sRGB target rounds to its
/// byte, so the backdrop matches the clear around it. A float target keeps the `f16` clear; a
/// narrower one, `Rg11b10Ufloat`, rounds again where the backdrop writes.
pub fn held_clear(clear: RgbaF16, format: TargetFormat) -> [f32; 3] {
    let clear = RgbaF32::from(clear);
    let held = if format.get().has_srgb_suffix() {
        RgbaF32::from(RgbaF32::from(clear.to_srgba8()).to_f16())
    } else {
        clear
    };
    [held.r, held.g, held.b]
}

#[doc(hidden)]
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::atlas_memory::AtlasUse;
    use crate::gpu::backdrop::backdrops::Backdrops;
    use crate::gpu::resource::staging_target::StagingTarget;

    impl Backdrops {
        pub(crate) fn blur_staging(&self) -> Option<&StagingTarget> {
            self.resources
                .as_ref()
                .map(|resources| resources.blur.staging())
        }

        pub(crate) fn blur_memory(&self) -> AtlasUse {
            const BLUR: &str = "backdrop blur";
            self.resources.as_ref().map_or_else(
                || AtlasUse::scratch(BLUR, None),
                |resources| resources.blur.memory(BLUR),
            )
        }

        pub const fn blurs(&self) -> usize {
            self.jobs.len()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::backdrop::backdrops::{BackdropSlot, SpectrumCell};
    use crate::gpu::resource::shader_body::ShaderBody;
    use palantir_core::internals::contract;
    use std::mem::offset_of;

    /// `BackdropSlot` lies as the backdrop effect contract declares `PalantirBackdrop`, and
    /// `SpectrumCell` as it declares `PalantirSpectrumCell`, which storage bindings read unchecked:
    /// the slot's clear, a `vec3` aligned to 16 bytes, starts at 16 after the lattice and the
    /// ceiling, and `reads` at 32 after the floor; a cell's three `vec3`s take 16 bytes each, 48.
    #[test]
    fn the_backdrop_buffers_lie_as_the_shader_reads_them() {
        let contract = ShaderBody {
            label: "palantir.effect.backdrop",
            wgsl: contract::BACKDROP,
            includes: &[include_str!(
                "../../../../../palantir-core/src/effect/contract.wgsl"
            )],
            constants: &[],
        };
        contract.assert_struct_layout(
            "PalantirSpectrumCell",
            size_of::<SpectrumCell>(),
            &[
                ("weight", offset_of!(SpectrumCell, weight)),
                ("cumulative", offset_of!(SpectrumCell, cumulative)),
                ("moment", offset_of!(SpectrumCell, moment)),
            ],
        );
        let members = [
            ("offset", offset_of!(BackdropSlot, offset)),
            ("lattice", offset_of!(BackdropSlot, lattice)),
            ("max_luminance", offset_of!(BackdropSlot, max_luminance)),
            ("clear", offset_of!(BackdropSlot, clear)),
            ("min_luminance", offset_of!(BackdropSlot, min_luminance)),
            ("reads", offset_of!(BackdropSlot, reads)),
            ("fill", offset_of!(BackdropSlot, fill)),
            ("fill_axis", offset_of!(BackdropSlot, fill_axis)),
            ("border_color", offset_of!(BackdropSlot, border_color)),
            ("border_width", offset_of!(BackdropSlot, border_width)),
            ("fill_kind", offset_of!(BackdropSlot, fill_kind)),
            ("fill_lut_row", offset_of!(BackdropSlot, fill_lut_row)),
        ];
        assert_eq!(offset_of!(BackdropSlot, clear), 16);
        assert_eq!(offset_of!(BackdropSlot, reads), 32);
        assert_eq!(offset_of!(BackdropSlot, fill_kind), 100);
        assert_eq!(size_of::<BackdropSlot>(), 112);
        contract.assert_struct_layout("PalantirBackdrop", size_of::<BackdropSlot>(), &members);
    }
}
