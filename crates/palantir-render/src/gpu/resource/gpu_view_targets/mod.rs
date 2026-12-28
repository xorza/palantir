//! The off-screen targets a `GpuView` paints into, and the
//! bind groups a draw samples them through.
//!
//! Registered images live in
//! [`WgpuImageStore`](crate::gpu::resource::wgpu_image_store::WgpuImageStore); both build against
//! one [`TextureBinding`], and
//! [`TextureId::reserve`](palantir_core::parts::TextureId::reserve) mints both
//! id populations, so an id is unambiguous.

mod view_target;

use crate::device::gpu::Gpu;
use crate::gpu::debug_marker;
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::resource::gpu_ctx::GpuCtx;
use crate::gpu::resource::gpu_view_targets::view_target::{AllocatedTarget, ViewTarget};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::renderer::render_buffer::render_target_draw::{FrameViews, RenderTargetDraw};
use palantir_core::parts::{GpuViews, TextureId, tracy};
use palantir_core::{GpuFrameCtx, GpuInitCtx, TextShaper};
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;
use std::time::Duration;

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The render stream painting views this submit, its frame time, and the shaper a view's init
/// receives so its text agrees with the UI around it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewSubmitter<'a> {
    pub(crate) owner: RenderOwnerId,
    pub(crate) now: Duration,
    pub(crate) text: &'a TextShaper,
}

#[derive(Debug)]
pub(crate) struct GpuViewTargets {
    /// One entry per view a live render stream still records: inserted on first paint, replaced on
    /// resize, removed by per-submit eviction or [`Self::retire_owner`].
    targets: FxHashMap<TextureId, ViewTarget>,
    binding: TextureBinding,
    /// The submitting window's retention roster: every view it recorded, painted or not, so an
    /// undamaged view keeps its texture. Kept across submits.
    live: Vec<TextureId>,
}

impl GpuViewTargets {
    pub(crate) fn new(binding: TextureBinding) -> Self {
        Self {
            targets: FxHashMap::default(),
            binding,
            live: Vec::new(),
        }
    }

    pub(crate) fn bind_group(&self, id: TextureId) -> Option<&wgpu::BindGroup> {
        self.targets
            .get(&id)
            .map(|target| &target.texture.bind_group)
    }

    /// Paint each of `views`' draws whose stamp changed, through its owner's callback in
    /// `callbacks`, the window's views, then drop the targets of this submitter's views that left.
    pub(crate) fn paint_gpu_views(
        &mut self,
        ctx: &mut GpuCtx<'_>,
        views: FrameViews<'_>,
        callbacks: &GpuViews,
        submitter: ViewSubmitter<'_>,
    ) {
        tracy::zone!();
        let ViewSubmitter { owner, now, text } = submitter;
        let FrameViews {
            draws,
            display_scale,
        } = views;
        callbacks.collect_live_targets(&mut self.live);
        // `live` is sorted; see `GpuViews::collect_live_targets`.
        debug_assert!(
            draws
                .iter()
                .all(|draw| self.live.binary_search(&draw.id).is_ok()),
            "a painted GpuView target is missing from the frame's live roster",
        );
        for draw in draws {
            let target = self.ensure(ctx.gpu, draw, owner);
            // A view composited again without a repaint (damage crossing a `repaint(false)` view)
            // keeps its painted pixels.
            let stamp = draw.stamp(display_scale);
            if target.painted == Some(stamp) {
                continue;
            }
            let mut paint = callbacks.view(draw.owner).paint.borrow_mut();
            if !target.initialized {
                tracy::zone!("GpuView::init");
                debug_marker::push(ctx.encoder, "palantir.gpu_view.init");
                paint.init(&GpuInitCtx {
                    device: ctx.gpu.device(),
                    queue: ctx.gpu.queue(),
                    target_format: TARGET_FORMAT,
                    text,
                });
                debug_marker::pop(ctx.encoder);
                target.initialized = true;
            }
            let dt = target
                .last_paint
                .map_or(Duration::ZERO, |last| now.saturating_sub(last));
            tracy::zone!("GpuView::paint");
            debug_marker::push(ctx.encoder, "palantir.gpu_view.paint");
            paint.paint(&mut GpuFrameCtx {
                device: ctx.gpu.device(),
                queue: ctx.gpu.queue(),
                encoder: ctx.encoder,
                target: &target.texture.view,
                physical_size: draw.used,
                physical_full_size: draw.full,
                physical_offset: draw.offset,
                scale_factor: display_scale,
                raster_factor: draw.raster_factor,
                dt,
            });
            debug_marker::pop(ctx.encoder);
            target.last_paint = Some(now);
            target.painted = Some(stamp);
        }
        // Keep an entry unless the submitting owner stopped recording it (`live` means still
        // recorded, not painted this frame). Another owner's entries survive, so a closed owner's
        // go through `retire_owner`, as it never has a submit to be absent from.
        let Self { targets, live, .. } = self;
        targets.retain(|id, target| target.owner != owner || live.binary_search(id).is_ok());
    }

    /// Drop every target of a render stream that will never submit again, freeing textures and bind
    /// groups. A submit keeps every other owner's entries, so a closed window's targets would
    /// otherwise outlive it.
    pub(crate) fn retire_owner(&mut self, owner: RenderOwnerId) {
        self.targets.retain(|_, target| target.owner != owner);
    }

    /// `draw`'s target, owned by `owner` and sized to its
    /// [`capacity`](RenderTargetDraw::capacity), allocated or resized as needed.
    fn ensure(
        &mut self,
        gpu: &Gpu,
        draw: &RenderTargetDraw,
        owner: RenderOwnerId,
    ) -> &mut ViewTarget {
        let size = draw.capacity();
        match self.targets.entry(draw.id) {
            Entry::Occupied(entry) => {
                let target = entry.into_mut();
                target.owner = owner;
                if target.texture.size != size {
                    target.texture = AllocatedTarget::new(gpu, &self.binding, size);
                    // A new texture holds no paint, whatever stamp the last one was painted at.
                    target.painted = None;
                }
                target
            }
            Entry::Vacant(entry) => entry.insert(ViewTarget {
                texture: AllocatedTarget::new(gpu, &self.binding, size),
                owner,
                initialized: false,
                last_paint: None,
                painted: None,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
