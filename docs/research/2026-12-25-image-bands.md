# Image bands (2026-12-25)

What the first band of a streamed image costs, behind `crates/palantir-render/src/gpu/AGENTS.md`'s *A large image uploads
over several frames where the app asks* and `BAND_USAGE` in `crates/palantir-render/src/gpu/resource/wgpu_image_store.rs`.

- **wgpu clears a texture whole before its first partial write**: through a render pass where it
  has `RENDER_ATTACHMENT`, else through copies of zeros out of a buffer
  ([`clear.rs`](https://docs.rs/crate/wgpu-core/31.0.1/source/src/command/clear.rs), read at
  31.0.1).

## `atomic/image_band`, two runs on one laptop's integrated GPU, Metal

One band of 8 MiB, written, submitted and waited for, into a texture that is only sampled and into
one that is a render target too; wall time.

| case | sampled | target |
| --- | --- | --- |
| first, 2048² | 1.55, 1.59 ms | 1.59, 1.64 |
| first, 5120² | 6.28, 5.82 ms | 4.39, 4.46 |
| later, 2048² | 1.18, 1.09 ms | 1.18, 1.14 |
| later, 5120² | 1.18, 1.31 ms | 1.45, 1.41 |

- The worst frame of a 5120² image falls by about 1.6 ms; a later band of it reads 0.1 to 0.3 ms
  more.

## The same bench on AMD integrated GPUs, Vulkan (2026-12-26)

One run each, on a handheld's APU under Linux and on a laptop's under Windows.

| case | handheld, sampled | target | laptop, sampled | target |
| --- | --- | --- | --- | --- |
| first, 2048² | 1.81 ms | 1.32 | 2.43 ms | 1.81 |
| first, 5120² | 4.97 ms | 1.37 | 7.53 ms | 1.78 |
| later, 2048² | 1.37 ms | 1.30 | 1.95 ms | 1.80 |
| later, 5120² | 1.42 ms | 1.32 | 3.43 ms | 1.79 |

- The worst frame of a 5120² image falls by 3.6 and 5.7 ms, and no later band is slower.
- No desktop GPU was measured. Where a target gains nothing there, `USAGE` serves both.
