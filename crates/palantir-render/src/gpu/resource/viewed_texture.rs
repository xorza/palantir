//! [`ViewedTexture`]: a texture with its view.

use crate::gpu::texel::TargetSpec;
use palantir_core::Gpu;

/// A texture and its default view, made together and replaced together.
#[derive(Debug)]
pub struct ViewedTexture {
    pub texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
}

impl ViewedTexture {
    pub(crate) fn new(gpu: &Gpu, spec: TargetSpec<'_>) -> Self {
        let texture = spec.texture(gpu);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }
}
