//! [`TexelReadback`]: a texture's texels copied back whole, through a staging buffer kept for the
//! next copy.

use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::resource::readback_staging::ReadbackStaging;
use crate::gpu::texel;
use std::iter;

/// A staging buffer sized for one texture's texels. Its owner keeps it, so a recording that copies
/// every frame back makes one buffer, not one a frame.
#[derive(Debug)]
pub(crate) struct TexelReadback {
    staging: ReadbackStaging,
}

impl TexelReadback {
    /// A staging buffer for `texture`'s first layer.
    ///
    /// # Panics
    ///
    /// For a texture made without `COPY_SRC`, or in a format with blocks of more than one texel
    /// or of more than one aspect.
    pub(crate) fn new(gpu: &Gpu, texture: &wgpu::Texture) -> Self {
        let format = texture.format();
        assert!(
            texture.usage().contains(wgpu::TextureUsages::COPY_SRC),
            "a copy reads a texture made with COPY_SRC"
        );
        assert_eq!(
            format.block_dimensions(),
            (1, 1),
            "a texel copy of a {format:?} texture"
        );
        let texel = format
            .block_copy_size(None)
            .expect("a color format has one aspect");
        Self {
            staging: ReadbackStaging::new(
                gpu,
                "palantir.texel_readback",
                texel::size(texture),
                texel,
            ),
        }
    }

    /// Every texel of `texture`'s first layer as the texture holds it, copied back and waited for:
    /// `texels` takes the rows top down with no padding between them. Returns how the wait ended;
    /// `texels` is left empty unless [`GpuWait::Done`].
    pub(crate) fn read(&self, gpu: &Gpu, texture: &wgpu::Texture, texels: &mut Vec<u8>) -> GpuWait {
        let size = self.staging.size();
        debug_assert_eq!(
            texel::size(texture),
            size,
            "a readback reads the texture it was made for"
        );
        texels.clear();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("palantir.texel_readback"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            self.staging.copy_info(),
            texel::extent(size),
        );
        gpu.queue.submit(iter::once(encoder.finish()));
        self.staging.map_read();
        let map = self.staging.map();
        match gpu.wait_until(&|| !map.is_pending()) {
            GpuWait::Done if map.is_mapped() => {}
            GpuWait::Done => {
                debug_assert!(gpu.is_lost(), "a map fails only on a lost device");
                return GpuWait::DeviceLost;
            }
            waited => {
                self.staging.abort();
                return waited;
            }
        }
        self.staging.rows_into(texels);
        GpuWait::Done
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::device::gpu_wait::GpuWait;
    use crate::gpu::surface::texel_readback::TexelReadback;
    use crate::gpu::test_gpu::{headless_test_gpu, isolated_headless_test_gpu};
    use crate::gpu::texel::TargetSpec;
    use glam::UVec2;

    /// A readback reads, unmaps and leaves its map idle, so the next read of the kept buffer
    /// maps it again and reads the texels written since: a 3 × 2 texture cleared to red, then
    /// to blue, reads six red then six blue texels.
    #[test]
    fn a_kept_readback_reads_again_from_an_idle_map() {
        let gpu = isolated_headless_test_gpu();
        let texture = TargetSpec {
            label: "palantir.test.readback",
            size: UVec2::new(3, 2),
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        }
        .texture(&gpu);
        let readback = TexelReadback::new(&gpu, &texture);
        let mut texels = Vec::new();
        for (color, texel) in [
            (wgpu::Color::RED, [255, 0, 0, 255]),
            (wgpu::Color::BLUE, [0, 0, 255, 255]),
        ] {
            gpu.clear(&texture, color);
            assert_eq!(readback.read(&gpu, &texture, &mut texels), GpuWait::Done);
            assert_eq!(texels, texel.repeat(6));
            assert!(readback.staging.map().is_idle(), "unmapped and idle");
        }
    }

    /// A readback returns each texel of the texture once, at the aligned pitch and at the
    /// device's own, packed where it has the feature: an `R8Unorm` 1 × 1 and 3 × 2, whose packed
    /// rows of 1 and 3 bytes leave the buffer short of its 4-byte map units, read `[9]` and
    /// `[1, 2, 3, 4, 5, 6]`, never the bytes that round the buffer up.
    #[test]
    fn a_readback_reads_each_texel_once_at_either_pitch() {
        let device = headless_test_gpu();
        for gpu in device.at_each_copy_pitch() {
            let pitch = gpu.copy_pitch();
            for (size, texels) in [
                (UVec2::ONE, &[9][..]),
                (UVec2::new(3, 2), &[1, 2, 3, 4, 5, 6][..]),
            ] {
                let texture = TargetSpec {
                    label: "palantir.test.readback.r8",
                    size,
                    format: wgpu::TextureFormat::R8Unorm,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                }
                .texture(&gpu);
                gpu.queue.write_texture(
                    texture.as_image_copy(),
                    texels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size.x),
                        rows_per_image: None,
                    },
                    texture.size(),
                );
                assert_eq!(gpu.read_texture(&texture), texels, "{pitch:?} {size}");
            }
        }
    }
}
