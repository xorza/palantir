//! What a `GpuPaint` gets once, to build its pipelines.

use crate::text::shaper::TextShaper;

/// Handed once to [`GpuPaint::init`](crate::gpu_paint::GpuPaint::init).
#[derive(Debug)]
pub struct GpuInitCtx<'a> {
    /// The device to create resources and pipelines against.
    pub device: &'a wgpu::Device,
    /// The device's queue, for the first uploads.
    pub queue: &'a wgpu::Queue,
    /// The off-screen target's format (`Rgba8UnormSrgb`); match it in your pipeline.
    pub target_format: wgpu::TextureFormat,
    /// The window's text shaper. Clone and keep it; take a lease per batch in
    /// [`GpuPaint::paint`](crate::gpu_paint::GpuPaint::paint).
    pub text: &'a TextShaper,
}
