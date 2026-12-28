//! One frame of work handed to the backend.

use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::repaint_scissors::RepaintScissors;
use palantir_core::GpuPassStats;
use palantir_core::parts::{Damage, EffectRegistry, GpuViews, RecordStore, RgbaF16};

/// What [`WgpuBackend::submit`](crate::gpu::wgpu_backend::WgpuBackend::submit) draws: the frame's
/// draw list and record store, the scissors it repaints inside, and how it reaches the target.
#[doc(hidden)]
#[derive(Debug)]
pub struct Submission<'a> {
    pub stats: &'a mut GpuPassStats,
    pub store: &'a RecordStore,
    /// The host's effects; the pipelines take their changes before any pass.
    pub effects: &'a EffectRegistry,
    pub buffer: &'a RenderBuffer,
    pub gpu_views: &'a GpuViews,
    /// The opaque clear ([`RenderBuffer::frame_clear`]).
    pub clear: RgbaF16,
    /// What the frame repaints inside; a partial frame loads the target and repaints the rects.
    pub scissors: &'a RepaintScissors,
    pub route: Route,
    pub overlay: FrameOverlay,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Direct,
    /// Painted into the window's backbuffer, then copied.
    ViaBackbuffer,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct FrameOverlay {
    pub dim_undamaged: bool,
    /// Damage to outline, where the damage-rect overlay is on.
    pub damage: Option<Damage>,
}

impl Submission<'_> {
    /// Only a partial frame keeps anything undamaged.
    pub(crate) const fn dims_undamaged(&self) -> bool {
        self.overlay.dim_undamaged && self.scissors.is_partial()
    }
}
