# Packed row copies (2026-12-05)

Measurements behind `src/gpu/AGENTS.md`'s *A copy between a buffer and a texture packs its rows*:
wgpu 31's `Features::UNRESTRICTED_BYTES_PER_ROW` against the 256-byte `bytes_per_row` WebGPU sets.
Base is palantir at the wgpu 31 upgrade, candidate the same with `CopyPitch`; ABBA per the bench
rules, wall time.

## Support

- **wgpu-hal 31 reports the feature on Vulkan, Metal and GL always, and on DX12 with
  `UnrestrictedBufferTextureCopyPitchSupported`.** wgpu-core then checks `bytes_per_row` and the
  buffer offset against the texel's block copy size alone (`validate_texture_buffer_copy`). The
  three hosts below report it.

## `atomic/row_upload` (candidate only, one build)

64 rasters through `GpuCtx::copy_rows` into a 2048² page, submitted and waited for.

| case | Apple laptop, Metal | Intel laptop, Vulkan (anv) |
| --- | --- | --- |
| r8, 24² | 290 µs aligned, 305 packed | 1.23 ms, 1.28 |
| r8, 128² | 491 µs, 297 | 1.63 ms, 1.56 |
| rgba8, 24² | 294 µs, 294 | 1.28 ms, 1.23 |
| rgba8, 128² | 704 µs, 709 | 1.98 ms, 1.96 |

- 64 masks of 128² stage 64 · 128 · 256 = 2 MiB at the aligned pitch, past the belt's 1 MiB
  chunk, so each frame makes a buffer of its own; packed, 1 MiB fits a chunk. The other cases
  differ within the wait for the device that each iteration ends on.
- The Windows AMD iGPU (Vulkan) read ±50 % confidence intervals in every case, over SSH and
  outside it, so no number from it is kept.

## `atomic/text_atlas/gpu/*/frame` (ABBA, base against candidate)

- **Apple laptop:** `cache_churn` −2.3 % (B against A) and +5.9 % (A against B), `mixed_stable_churn`
  −2.2 % and +3.9 %, `zoom_smooth` no change either way.
- **Intel laptop:** no change detected in any of the three; `cache_churn` and `mixed_stable_churn`
  read ±8 % intervals.
