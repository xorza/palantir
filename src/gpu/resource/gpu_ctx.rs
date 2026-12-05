//! Per-frame GPU handles bundled so callers thread one `&mut GpuCtx`, built right after the main
//! encoder; dropping it releases the borrows.

use crate::gpu::device::copy_pitch::CopyPitch;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::resource::upload_staging::{StagedBytes, UploadStaging};
use crate::gpu::texel;
use glam::UVec2;

#[derive(Debug)]
pub(crate) struct GpuCtx<'a> {
    pub(crate) gpu: &'a Gpu,
    staging: &'a mut UploadStaging,
    pub(crate) encoder: &'a mut wgpu::CommandEncoder,
    /// The backend's display frame, one round in which each live render owner submits once:
    /// the clock every piece of per-frame scratch ages against
    /// ([`ExpiryWindow`](crate::common::expiry_window::ExpiryWindow)).
    pub(crate) frame: u64,
}

impl<'a> GpuCtx<'a> {
    pub(crate) const fn new(
        gpu: &'a Gpu,
        staging: &'a mut UploadStaging,
        encoder: &'a mut wgpu::CommandEncoder,
        frame: u64,
    ) -> Self {
        Self {
            gpu,
            staging,
            encoder,
            frame,
        }
    }

    /// Schedule a belt-backed copy from staging to `dst@offset`. Empty `bytes` is a no-op; `offset` and length must be multiples of `COPY_BUFFER_ALIGNMENT` (4).
    pub(crate) fn write(&mut self, dst: &wgpu::Buffer, offset: u64, bytes: &[u8]) {
        let Some(mut view) = self.write_view(dst, offset, bytes.len() as u64) else {
            return;
        };
        view.copy_from_slice(bytes);
    }

    /// `bytes` of mapped belt staging at an offset aligned to `alignment`, for a copy the caller
    /// records itself, as into a texture, which [`Self::write`] cannot reach; `bytes` must be a
    /// multiple of `COPY_BUFFER_ALIGNMENT` (4) and `alignment` a power of two.
    ///
    /// `None` for no bytes, and on a lost device, whose belt allocations do not map: the loss can
    /// come inside the frame, before any call reports it, and the copy would be dropped as every
    /// call on a lost device is.
    pub(crate) fn stage(&mut self, bytes: u64, alignment: u64) -> Option<Staged<'_>> {
        let size = wgpu::BufferSize::new(bytes)?;
        debug_assert!(
            alignment.is_power_of_two(),
            "a staging alignment is a power of two, not {alignment}"
        );
        let alignment = wgpu::BufferSize::new(alignment).expect("a power of two is not zero");
        let StagedBytes {
            view,
            buffer,
            offset,
        } = self.staging.allocate(&self.gpu.device, size, alignment)?;
        Some(Staged {
            view,
            buffer,
            offset,
            encoder: self.encoder,
        })
    }

    /// Stage every copy's rows in the belt once, at the device's [`CopyPitch`] stride and each
    /// copy from a whole texel of its texture, as a buffer-to-texture copy reads them, and record
    /// one copy a rectangle on the frame's encoder, ahead of every pass. Bytes between rows and
    /// between copies keep the belt chunk's old contents, which no copy reads. A lost device
    /// declines the staging, and then nothing is copied.
    ///
    /// Not `queue.write_texture`: queue writes run before every command buffer in the submit,
    /// under a copy this encoder recorded first, and wgpu allocates a staging buffer per call.
    pub(crate) fn copy_rows<'r>(&mut self, copies: impl Iterator<Item = RowCopy<'r>> + Clone) {
        let pitch = self.gpu.copy_pitch();
        let mut bytes = 0_usize;
        let mut alignment = 1_usize;
        for copy in copies.clone() {
            let texel = copy.texel_bytes();
            alignment = alignment.max(texel);
            bytes = bytes.next_multiple_of(texel) + copy.stride(pitch) * copy.size.y as usize;
        }
        let Some(Staged {
            mut view,
            buffer,
            offset,
            encoder,
        }) = self.stage(
            (bytes as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            alignment as u64,
        )
        else {
            return;
        };
        let mut at = 0_usize;
        for copy in copies {
            let (row_bytes, stride) = (copy.row_bytes(), copy.stride(pitch));
            at = at.next_multiple_of(copy.texel_bytes());
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: offset + at as u64,
                        bytes_per_row: Some(stride as u32),
                        rows_per_image: Some(copy.size.y),
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    texture: copy.texture,
                    mip_level: 0,
                    origin: texel::origin(copy.origin),
                    aspect: wgpu::TextureAspect::All,
                },
                texel::extent(copy.size),
            );
            if row_bytes == stride {
                view.slice(at..at + copy.rows.len())
                    .copy_from_slice(copy.rows);
                at += copy.rows.len();
            } else {
                for row in copy.rows.chunks_exact(row_bytes) {
                    view.slice(at..at + row_bytes).copy_from_slice(row);
                    at += stride;
                }
            }
        }
    }

    /// [`Self::write`] without the source slice: the mapped staging bytes, for a caller composing in place (one memcpy, not two). Unwritten bytes keep the belt chunk's old contents and must never be read. `None` as [`Self::stage`] gives it.
    ///
    /// Not `StagingBelt::write_buffer`, which panics where an allocation does not map.
    pub(crate) fn write_view(
        &mut self,
        dst: &wgpu::Buffer,
        offset: u64,
        bytes: u64,
    ) -> Option<wgpu::BufferViewMut> {
        debug_assert!(
            offset.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            "a buffer copy starts on a multiple of `COPY_BUFFER_ALIGNMENT`"
        );
        debug_assert!(
            bytes.is_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
            "a buffer copy is a multiple of `COPY_BUFFER_ALIGNMENT` long"
        );
        let Staged {
            view,
            buffer,
            offset: from,
            encoder,
        } = self.stage(bytes, wgpu::COPY_BUFFER_ALIGNMENT)?;
        encoder.copy_buffer_to_buffer(buffer, from, dst, offset, bytes);
        Some(view)
    }
}

/// One rectangle of a texture that [`GpuCtx::copy_rows`] fills: `rows` holds its `size.y` rows
/// packed with no slack between them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowCopy<'a> {
    pub(crate) texture: &'a wgpu::Texture,
    pub(crate) origin: UVec2,
    pub(crate) size: UVec2,
    pub(crate) rows: &'a [u8],
}

impl RowCopy<'_> {
    /// Bytes of one packed row.
    fn row_bytes(self) -> usize {
        debug_assert!(self.size.y > 0, "a copy covers a row");
        debug_assert!(
            self.rows.len().is_multiple_of(self.size.y as usize),
            "a copy's bytes are whole rows"
        );
        self.rows.len() / self.size.y as usize
    }

    /// The bytes of one texel of the texture's format, which a copy's buffer offset is a multiple
    /// of.
    fn texel_bytes(self) -> usize {
        let format = self.texture.format();
        debug_assert_eq!(
            format.block_dimensions(),
            (1, 1),
            "rows of a {format:?} texture"
        );
        let texel = format
            .block_copy_size(None)
            .expect("a copied format has one aspect");
        debug_assert!(texel.is_power_of_two(), "a texel is a power of two bytes");
        texel as usize
    }

    /// The stride a copy at `pitch` lays the rows at in staging.
    fn stride(self, pitch: CopyPitch) -> usize {
        let row = u32::try_from(self.row_bytes()).expect("a texture row's bytes fit a `u32`");
        pitch.stride(row) as usize
    }
}

/// Belt staging [`GpuCtx::stage`] handed out: the mapped bytes, where they sit, and the encoder
/// the copies out of them record on, submitted with the belt's own.
#[derive(Debug)]
pub(crate) struct Staged<'a> {
    pub(crate) view: wgpu::BufferViewMut,
    pub(crate) buffer: &'a wgpu::Buffer,
    pub(crate) offset: u64,
    pub(crate) encoder: &'a mut wgpu::CommandEncoder,
}

#[cfg(test)]
mod tests {
    use crate::gpu::resource::gpu_ctx::RowCopy;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::gpu::texel::TargetSpec;
    use glam::UVec2;

    /// Three copies, under the aligned pitch and under the device's own, packed where it has the
    /// feature. Into a 4 × 3 `R8Unorm` texture, 3 × 2 at the origin, rows of 3 bytes, then 2 × 1
    /// at (1, 2); and between them 1 × 2 into a 2 × 2 `Rgba8Unorm` texture at (1, 0), which a
    /// packed staging starts at byte 8, the first multiple of its 4-byte texel past the R8 copy's
    /// 6 bytes. Each texel lands as packed, and a texel no copy covers keeps the zero the texture
    /// starts at.
    #[test]
    fn copied_rows_land_at_their_rect_at_either_pitch() {
        let device = headless_test_gpu();
        let spec = |label, format| TargetSpec {
            label,
            size: UVec2::new(4, 3),
            format,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        };
        for gpu in device.at_each_copy_pitch() {
            let pitch = gpu.copy_pitch();
            let mask = spec("copy_rows.r8", wgpu::TextureFormat::R8Unorm).texture(&gpu);
            let color = TargetSpec {
                size: UVec2::new(2, 2),
                ..spec("copy_rows.rgba8", wgpu::TextureFormat::Rgba8Unorm)
            }
            .texture(&gpu);
            gpu.frame(|ctx| {
                ctx.copy_rows(
                    [
                        RowCopy {
                            texture: &mask,
                            origin: UVec2::ZERO,
                            size: UVec2::new(3, 2),
                            rows: &[1, 2, 3, 4, 5, 6],
                        },
                        RowCopy {
                            texture: &color,
                            origin: UVec2::new(1, 0),
                            size: UVec2::new(1, 2),
                            rows: &[11, 12, 13, 14, 15, 16, 17, 18],
                        },
                        RowCopy {
                            texture: &mask,
                            origin: UVec2::new(1, 2),
                            size: UVec2::new(2, 1),
                            rows: &[7, 8],
                        },
                    ]
                    .into_iter(),
                );
            });
            assert_eq!(
                gpu.read_texture(&mask),
                [1, 2, 3, 0, 4, 5, 6, 0, 0, 7, 8, 0],
                "{pitch:?}"
            );
            assert_eq!(
                gpu.read_texture(&color),
                [0, 0, 0, 0, 11, 12, 13, 14, 0, 0, 0, 0, 15, 16, 17, 18],
                "{pitch:?}"
            );
        }
    }
}
