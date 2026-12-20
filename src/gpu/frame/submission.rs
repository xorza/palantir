//! One frame of work handed to the backend.

use crate::damage::Damage;
use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::gpu_paint::gpu_views::GpuViews;
use crate::primitives::paint::color::rgba_f16::RgbaF16;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::repaint_scissors::RepaintScissors;
use crate::shape::record_store::RecordStore;

/// What [`WgpuBackend::submit`](crate::gpu::wgpu_backend::WgpuBackend::submit) draws: the frame's
/// draw list and record store, the scissors it repaints inside, and how it reaches the target.
#[derive(Debug)]
pub(crate) struct Submission<'a> {
    pub(crate) stats: &'a mut GpuPassStats,
    pub(crate) store: &'a RecordStore,
    /// The host's effects; the pipelines take their changes before any pass.
    pub(crate) effects: &'a EffectRegistry,
    pub(crate) buffer: &'a RenderBuffer,
    pub(crate) gpu_views: &'a GpuViews,
    /// The opaque clear ([`RenderBuffer::frame_clear`]).
    pub(crate) clear: RgbaF16,
    /// What the frame repaints inside; a partial frame loads the target and repaints the rects.
    pub(crate) scissors: &'a RepaintScissors,
    pub(crate) route: Route,
    pub(crate) overlay: FrameOverlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Direct,
    /// Painted into the window's backbuffer, then copied.
    ViaBackbuffer,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameOverlay {
    pub(crate) dim_undamaged: bool,
    /// Damage to outline, where the damage-rect overlay is on.
    pub(crate) damage: Option<Damage>,
}

impl Submission<'_> {
    /// Only a partial frame keeps anything undamaged.
    pub(crate) const fn dims_undamaged(&self) -> bool {
        self.overlay.dim_undamaged && self.scissors.is_partial()
    }
}
