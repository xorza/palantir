//! What a `GpuPaint` gets for each view it paints.

use std::fmt;
use std::time::Duration;

use glam::UVec2;

/// Handed to [`GpuPaint::paint`](crate::gpu_paint::GpuPaint::paint) for each view it paints.
pub struct GpuFrameCtx<'a> {
    /// The device to create resources against.
    pub device: &'a wgpu::Device,
    /// The device's queue, for uploads. The framework submits [`Self::encoder`] itself.
    pub queue: &'a wgpu::Queue,
    /// The main command encoder: record your render pass(es) here.
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// The off-screen color target. Render into its top-left [`Self::physical_size`] with the
    /// viewport set to that: the texture is a size bucket larger than what it shows, so a scroll
    /// does not reallocate it, and the composite reads only that corner. Size other attachments
    /// to `target.texture().size()`, as wgpu requires.
    pub target: &'a wgpu::TextureView,
    /// What the target shows, in physical pixels, after the widget's composed transform and
    /// downsampling for the device texture cap. Set your viewport to it.
    ///
    /// **What is on screen, not always the whole view**: a widget's rect may reach past the window
    /// or a scroll's backdrop, and nothing is allocated for the unseen part. Then
    /// [`Self::physical_full_size`] is the whole and [`Self::physical_offset`] places this in it.
    pub physical_size: UVec2,
    /// The whole view in the same pixels (equal to [`Self::physical_size`] when nothing clips).
    /// Derive your projection's shape from this: it does not change as a scroll slides.
    pub physical_full_size: UVec2,
    /// Where [`Self::physical_size`] begins within [`Self::physical_full_size`]; `ZERO` when
    /// nothing clips. Skew your projection by it, as a tile renderer does. **Not optional for a
    /// picked view**: hit-testing is reported against `physical_full_size`, so framing to
    /// `physical_size` would appear to zoom as a scroll slides.
    pub physical_offset: UVec2,
    /// Logical→physical scale of this window: the system scale times the user scale, the window's
    /// [`Display::scale_factor`](crate::Display::scale_factor).
    pub scale_factor: f32,
    /// Logical→target scale: [`Self::scale_factor`] with composed transforms and downsampling.
    pub raster_factor: f32,
    /// Wall-clock time since this view last painted (`Duration::ZERO` on its first), the frames it
    /// sat out included. So a motion that starts after a rest would jump by the whole rest: it
    /// takes its state from [`Window::now`](crate::Window::now) in the record instead.
    pub dt: Duration,
}

impl fmt::Debug for GpuFrameCtx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuFrameCtx")
            .field("physical_size", &self.physical_size)
            .field("scale_factor", &self.scale_factor)
            .field("raster_factor", &self.raster_factor)
            .field("dt", &self.dt)
            .finish_non_exhaustive()
    }
}
