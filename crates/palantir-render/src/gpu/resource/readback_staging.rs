//! [`ReadbackStaging`]: a buffer a texture region is copied into and read back from.

use crate::device::gpu::Gpu;
use crate::gpu::resource::map_state::MapState;
use crate::gpu::resource::read_buffer::ReadBuffer;
use glam::UVec2;

/// A buffer that holds `size` texels of `texel` bytes, its rows at the device's
/// [`CopyPitch`](crate::device::copy_pitch::CopyPitch) stride as a texture-to-buffer copy
/// lays them, and the state of its read map. [`Capture`](crate::gpu::surface::capture::Capture) and
/// [`TexelReadback`](crate::gpu::surface::texel_readback::TexelReadback) read back through it.
#[derive(Debug)]
pub(crate) struct ReadbackStaging {
    read: ReadBuffer,
    size: UVec2,
    /// One row's bytes.
    row: u32,
    /// A row's stride in the buffer.
    stride: u32,
}

impl ReadbackStaging {
    /// # Panics
    ///
    /// Where the rows pass the device's largest buffer: the caller picked the size.
    pub(crate) fn new(gpu: &Gpu, label: &'static str, size: UVec2, texel: u32) -> Self {
        let row = size.x * texel;
        let stride = gpu.copy_pitch().stride(row);
        // A map covers whole `COPY_BUFFER_ALIGNMENT` units, which packed rows need not fill.
        let bytes =
            (u64::from(stride) * u64::from(size.y)).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let bytes_max = gpu.device.limits().max_buffer_size;
        assert!(
            bytes <= bytes_max,
            "a read-back of {}x{} takes {bytes} bytes, past the device's largest buffer of \
             {bytes_max}",
            size.x,
            size.y
        );
        Self {
            read: ReadBuffer::new(gpu, label, bytes),
            size,
            row,
            stride,
        }
    }

    /// The buffer as a texture-to-buffer copy writes it.
    pub(crate) const fn copy_info(&self) -> wgpu::TexelCopyBufferInfo<'_> {
        wgpu::TexelCopyBufferInfo {
            buffer: self.read.buffer(),
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.stride),
                rows_per_image: Some(self.size.y),
            },
        }
    }

    /// Start mapping the buffer for reading, once the submit that fills it is made.
    pub(crate) fn map_read(&self) {
        self.read.map_read();
    }

    pub(crate) const fn map(&self) -> &MapState {
        self.read.map()
    }

    /// The texels the buffer holds, per side.
    pub(crate) const fn size(&self) -> UVec2 {
        self.size
    }

    /// Abort a map still in flight, so the next can map the buffer again.
    pub(crate) fn abort(&self) {
        self.read.discard();
    }

    /// The mapped rows into `out`, top down with no bytes between them, then unmap, leaving the
    /// map idle for the next read.
    ///
    /// # Panics
    ///
    /// Unless the map [landed](MapState::is_mapped).
    pub(crate) fn rows_into(&self, out: &mut Vec<u8>) {
        out.clear();
        self.read.read(|view| {
            out.reserve_exact(self.row as usize * self.size.y as usize);
            for line in view
                .chunks_exact(self.stride as usize)
                .take(self.size.y as usize)
            {
                out.extend_from_slice(&line[..self.row as usize]);
            }
        });
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::device::gpu::Gpu;
    use crate::gpu::resource::read_buffer::ReadBuffer;
    use crate::gpu::resource::readback_staging::ReadbackStaging;
    use glam::UVec2;

    impl ReadbackStaging {
        /// A one-texel staging whose map never lands, as one the device is still running.
        pub(crate) fn never_landing(gpu: &Gpu) -> Self {
            let staging = Self::new(gpu, "palantir.staging.test", UVec2::ONE, 4);
            Self {
                read: ReadBuffer::never_landing(gpu, staging.read.buffer().size()),
                ..staging
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::resource::readback_staging::ReadbackStaging;
    use crate::gpu::test_gpu::headless_test_gpu;
    use glam::UVec2;
    use palantir_core::suite_internals::panic_probe;

    /// A read-back past the device's largest buffer names its size and its bytes, 2²⁰ rows of
    /// 4 · 2²⁰ = 2⁴² bytes, rather than fail in the device.
    #[test]
    fn a_read_back_past_the_device_names_its_size() {
        let gpu = headless_test_gpu();
        let read_back = "a read-back of 1048576x1048576 takes 4398046511104 bytes";
        panic_probe::assert_panics_with(read_back, || {
            ReadbackStaging::new(&gpu, "test.read_back", UVec2::splat(1 << 20), 4)
        });
    }
}
