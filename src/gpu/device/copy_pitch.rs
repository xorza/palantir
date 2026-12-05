//! How far apart a copy between a buffer and a texture lays rows in the buffer.

/// The stride of the rows a copy between a buffer and a texture reads or writes in the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyPitch {
    /// Each row padded to `COPY_BYTES_PER_ROW_ALIGNMENT`, 256 bytes, as WebGPU asks of every
    /// device.
    Aligned,
    /// Rows packed, as a device with `Features::UNRESTRICTED_BYTES_PER_ROW` copies them.
    Packed,
}

impl CopyPitch {
    /// The pitch a device granted `features` copies at.
    pub(crate) const fn of(features: wgpu::Features) -> Self {
        if features.contains(wgpu::Features::UNRESTRICTED_BYTES_PER_ROW) {
            Self::Packed
        } else {
            Self::Aligned
        }
    }

    /// The stride of rows `row_bytes` long, whole texels of the copied format, as `bytes_per_row`
    /// takes it.
    pub(crate) const fn stride(self, row_bytes: u32) -> u32 {
        match self {
            Self::Aligned => row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT),
            Self::Packed => row_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::device::copy_pitch::CopyPitch;

    /// A device with the feature packs; one without, or with only other features, aligns.
    #[test]
    fn the_feature_decides_the_pitch() {
        let unrestricted = wgpu::Features::UNRESTRICTED_BYTES_PER_ROW;
        assert_eq!(CopyPitch::of(unrestricted), CopyPitch::Packed);
        assert_eq!(
            CopyPitch::of(unrestricted | wgpu::Features::TIMESTAMP_QUERY),
            CopyPitch::Packed
        );
        assert_eq!(CopyPitch::of(wgpu::Features::empty()), CopyPitch::Aligned);
        assert_eq!(
            CopyPitch::of(wgpu::Features::TIMESTAMP_QUERY),
            CopyPitch::Aligned
        );
    }

    /// An aligned row rounds up to the next 256 bytes and keeps a multiple of 256; a packed row
    /// keeps its length: a 20-texel R8 row is 20 bytes against 256, a 64-texel `Rgba8` row 256
    /// either way, and 65 texels, 260 bytes, 512 against 260.
    #[test]
    fn an_aligned_row_rounds_to_256_and_a_packed_row_stays() {
        for (row, aligned) in [(1, 256), (20, 256), (256, 256), (260, 512), (512, 512)] {
            assert_eq!(CopyPitch::Aligned.stride(row), aligned, "row {row}");
            assert_eq!(CopyPitch::Packed.stride(row), row, "row {row}");
        }
    }
}
