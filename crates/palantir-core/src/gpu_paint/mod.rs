//! Raw `wgpu` in a widget, the recorded half of `GpuView`. An app implements [`GpuPaint`], keeps it
//! in a [`GpuPainter`](gpu_painter::GpuPainter), and shows it in views; each paints into a target
//! of its own, which composites through the image pipeline.
//!
//! A view's row is in the window's [`GpuViews`](gpu_views::GpuViews); the backend looks it up by
//! owner as it paints, and keeps the texture of a culled view by reading its retention roster from
//! the whole store.
//!
//! - **The painter's resources hang on its handle, not on its type.** iced keeps one pipeline for
//!   each primitive type
//!   ([`primitive.rs`](https://docs.rs/crate/iced_wgpu/0.14.0/source/src/primitive.rs)), which
//!   cannot keep two open scenes apart. Refused: egui's
//!   [`CallbackResources`](https://docs.rs/egui-wgpu/latest/egui_wgpu/trait.CallbackTrait.html),
//!   one store for all callbacks, where two scenes need keys of their own.
//! - **An edit tells the views.** `GpuPainter::edit` is the one way to the painter's data, so no
//!   view misses one. Refused: a scene revision in `Params`, or a flag to repaint, which an app
//!   forgets and nothing but the picture shows it.
//! - **A view is its node's**, one to a node, so the call that records it takes no id. Refused: an
//!   id beside it, which may name another node than the one that draws, and the backend then finds
//!   no row.

#![expect(
    clippy::disallowed_types,
    reason = "an app paints with wgpu itself; `clippy.toml` holds the rest of core off it"
)]

pub(crate) mod gpu_frame_ctx;
pub(crate) mod gpu_init_ctx;
pub(crate) mod gpu_painter;
pub(crate) mod gpu_views;
mod on_device;
pub(crate) mod painted_view;

use crate::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
use crate::gpu_paint::gpu_init_ctx::GpuInitCtx;

/// What draws raw `wgpu` content into GPU views, kept in a
/// [`GpuPainter`](crate::GpuPainter). It is the app's half, the scene as data; what it builds on
/// the device is [`Self::Shared`], once for every view, and a view adds its own [`Self::Params`]
/// and [`Self::View`].
///
/// `'static`, as a view paints after `App::record` has returned.
pub trait GpuPaint: 'static {
    /// What one view shows: its camera, its shading. A view paints again where they moved, and
    /// keeps its picture while they are equal.
    type Params: PartialEq + 'static;
    /// What every view draws with: pipelines, meshes. **What each view writes is no part of it**:
    /// wgpu applies every queue write before the frame's passes run, so of a buffer that two views
    /// write, both draw with the second's.
    type Shared: 'static;
    /// What one view keeps on the device: its uniforms, a depth buffer of its size. It starts at
    /// its default and goes with the view, or with the device. A resize keeps it, so
    /// [`Self::paint`] makes an attachment again where the texture of [`GpuFrameCtx::target`] has
    /// another size.
    type View: Default + 'static;

    /// Builds what the views share, ahead of the first paint. It runs once on each device, and
    /// again on the one a host attaches after a loss, so `self` keeps what it uploads, or the means
    /// to make it.
    fn init(&mut self, ctx: &GpuInitCtx<'_>) -> Self::Shared;

    /// Draws one view into its off-screen target, by render passes of its own on `ctx.encoder`.
    /// **Write premultiplied color**, as the composite samples the target like a registered image.
    fn paint(
        &mut self,
        shared: &mut Self::Shared,
        view: &mut Self::View,
        params: &Self::Params,
        ctx: &mut GpuFrameCtx<'_>,
    );
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu_paint::GpuPaint;
    use crate::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
    use crate::gpu_paint::gpu_init_ctx::GpuInitCtx;

    /// Draws nothing; its params are a number, for a view to change.
    #[derive(Debug)]
    pub struct NoopPaint;

    impl GpuPaint for NoopPaint {
        type Params = u32;
        type Shared = ();
        type View = ();

        fn init(&mut self, _: &GpuInitCtx<'_>) {}

        fn paint(&mut self, (): &mut (), (): &mut (), _: &u32, _: &mut GpuFrameCtx<'_>) {}
    }
}
