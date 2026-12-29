//! User-driven GPU rendering: the frontend half of
//! `GpuView`. App code implements [`GpuPaint`] on its
//! renderer and hands it to the widget each frame; the framework runs it into an off-screen
//! target and composites it through the image pipeline.
//!
//! The callback lives in the `Ui`'s [`GpuViews`](crate::gpu_paint::gpu_views::GpuViews)
//! store; the backend looks it up by owner as it paints, and keeps the texture of a culled
//! unchanged view by reading its retention roster from the whole store.
//!
//! **A view is its node's**, one to a node, so the call that records it takes no id. Refused: an id
//! beside it, which may name another node than the one that draws, and the painter then finds no
//! row.

#![expect(
    clippy::disallowed_types,
    reason = "an app paints with wgpu itself; `clippy.toml` holds the rest of core off it"
)]

pub(crate) mod gpu_frame_ctx;
pub(crate) mod gpu_init_ctx;
pub(crate) mod gpu_views;

use crate::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
use crate::gpu_paint::gpu_init_ctx::GpuInitCtx;
use std::fmt;

/// Implemented by app code on its persistent renderer to draw raw `wgpu` content into a
/// `GpuView`. `'static` because rendering happens after
/// `App::record` returns.
///
/// **Write premultiplied color into the target**, as the composite samples it like a registered
/// image.
pub trait GpuPaint: 'static {
    /// Builds GPU resources. Called **once** per view; resizes do not re-run it, so recreate your
    /// depth/MSAA attachments in [`Self::paint`] when the size of [`GpuFrameCtx::target`]'s
    /// texture changes. It runs again after the view is gone and returns, and on a new device
    /// after the host recovers from a lost one: replace everything an earlier call built.
    fn init(&mut self, ctx: &GpuInitCtx<'_>) {
        let _ = ctx;
    }

    /// Renders into the off-screen target with your own pass(es) on `ctx.encoder`.
    fn paint(&mut self, ctx: &mut GpuFrameCtx<'_>);
}

/// By name, so a widget that holds a renderer derives `Debug`.
impl fmt::Debug for dyn GpuPaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GpuPaint")
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::gpu_paint::GpuPaint;
    use crate::gpu_paint::gpu_frame_ctx::GpuFrameCtx;

    #[derive(Debug)]
    pub struct NoopPaint;

    impl GpuPaint for NoopPaint {
        fn paint(&mut self, _ctx: &mut GpuFrameCtx<'_>) {}
    }
}
