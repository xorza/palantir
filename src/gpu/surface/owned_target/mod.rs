//! [`OwnedTarget`]: a render target texture made on a [`Gpu`] and kept with it, for the hosts,
//! harnesses and benches that own the texture they draw into.

use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::resource::viewed_texture::ViewedTexture;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::surface::texel_readback::TexelReadback;
use crate::gpu::texel::{self, TargetFormat, TargetSpec};
use glam::UVec2;

/// A single-sample 2D texture and the device it lives on.
#[derive(Debug)]
pub struct OwnedTarget {
    /// With its view, made once, so a frame into this target makes none.
    held: ViewedTexture,
    gpu: Gpu,
    readback: Option<TexelReadback>,
}

impl OwnedTarget {
    /// What a window's target allows: draw into it, copy either way.
    pub const USAGES: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT
        .union(wgpu::TextureUsages::COPY_DST)
        .union(wgpu::TextureUsages::COPY_SRC);

    /// A texture on `gpu` as `spec` describes it.
    ///
    /// # Panics
    ///
    /// Unless each side of `spec.size` is in `1..=` the device's largest 2D texture, which wgpu
    /// would panic on deep inside.
    pub fn new(gpu: &Gpu, spec: TargetSpec<'_>) -> Self {
        let size = spec.size;
        let max = gpu.max_texture_dimension().get();
        assert!(
            size.min_element() > 0 && size.max_element() <= max,
            "a target's size is 1..={max} physical pixels per side, got {size}",
        );
        Self {
            held: ViewedTexture::new(gpu, spec),
            gpu: gpu.clone(),
            readback: None,
        }
    }

    /// A window's target of `size` in `format`, with [`Self::USAGES`].
    ///
    /// # Panics
    ///
    /// As [`Self::new`].
    pub fn window(gpu: &Gpu, label: &str, size: UVec2, format: TargetFormat) -> Self {
        Self::new(
            gpu,
            TargetSpec {
                label,
                size,
                format: format.get(),
                usage: Self::USAGES,
            },
        )
    }

    /// The target a host renders into.
    ///
    /// # Panics
    ///
    /// As [`RenderTarget::new`], for a texture that is not a render target.
    pub fn as_target(&self) -> RenderTarget<'_> {
        RenderTarget::with_view(&self.held.texture, &self.held.view)
    }

    /// Physical pixels.
    pub fn size(&self) -> UVec2 {
        texel::size(&self.held.texture)
    }

    /// A target like this one, at `size`.
    ///
    /// # Panics
    ///
    /// As [`Self::new`].
    pub(crate) fn resized(&self, label: &str, size: UVec2) -> Self {
        Self::new(
            &self.gpu,
            TargetSpec {
                label,
                size,
                format: self.held.texture.format(),
                usage: self.held.texture.usage(),
            },
        )
    }

    /// Every texel as the texture holds it, in its own format, copied back and waited for:
    /// `texels` takes the rows top down, unpadded. Returns how the wait ended, as
    /// [`TexelReadback::read`] says. The staging buffer stays for the next copy, also after a
    /// failed one, whose pending map the read aborts.
    ///
    /// # Panics
    ///
    /// As [`TexelReadback::new`].
    pub(crate) fn copy_texels(&mut self, texels: &mut Vec<u8>) -> GpuWait {
        self.readback
            .get_or_insert_with(|| TexelReadback::new(&self.gpu, &self.held.texture))
            .read(&self.gpu, &self.held.texture, texels)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::device::gpu_wait::GpuWait;
    use crate::gpu::surface::capture::ChannelOrder;
    use crate::gpu::surface::owned_target::OwnedTarget;
    use crate::gpu::surface::texel_readback::TexelReadback;
    use crate::primitives::paint::image::Image;

    impl OwnedTarget {
        /// The pixels in RGBA order, copied back from the device and waited for: a BGRA texture is
        /// swizzled. An sRGB texture's bytes are its encoded values, as an image file holds them.
        ///
        /// # Panics
        ///
        /// For a texture not in 8-bit RGBA or BGRA, or made without `COPY_SRC`, and when the device
        /// is lost before the copy maps or does not finish it.
        pub fn read_back(&self) -> Image {
            const COPIED: &str = "the read-back copy comes back";
            let format = self.held.texture.format();
            let order = ChannelOrder::of(format)
                .unwrap_or_else(|| panic!("a read-back of a {format:?} texture"));
            let size = self.size();
            let mut pixels = Vec::new();
            let waited = TexelReadback::new(&self.gpu, &self.held.texture).read(
                &self.gpu,
                &self.held.texture,
                &mut pixels,
            );
            assert_eq!(waited, GpuWait::Done, "{COPIED}");
            order.to_rgba(&mut pixels);
            Image::from_srgba8(size, pixels).expect("one RGBA pixel per texel of the texture")
        }

        pub(crate) const fn view(&self) -> &wgpu::TextureView {
            &self.held.view
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::surface::owned_target::OwnedTarget;

    impl OwnedTarget {
        pub(crate) const fn texture(&self) -> &wgpu::Texture {
            &self.held.texture
        }
    }
}

#[cfg(test)]
mod tests;
