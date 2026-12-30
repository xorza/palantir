# Upload staging after a burst (2026-12-24, measured 2026-12-28)

What `UploadStaging` cost while it wrapped `wgpu::util::StagingBelt`, and what the pool that
replaced it does ("After"). The decisions are in `crates/palantir-render/src/gpu/AGENTS.md`, "GPU memory".

- **The belt keeps every 1 MiB chunk** it ever made, for as long as the backend lives. A system
  memory warning does not free them either: `WgpuBackend::purge_atlases` leaves the belt alone.
- **`StagingBelt::discard_free_chunks` does not shrink it.** In wgpu 31.0.1 it frees only where the
  belt grew since the last call: of 32 chunks a burst made it freed none over five calls, each after
  120 frames of one chunk. The belt tells no count of its chunks and drops none on request
  ([#1441](https://github.com/gfx-rs/wgpu/issues/1441), open).

## What fills it

Both showcases' 61 pages, each alone at 3840 × 2160 and scale 2 with one scroll, on an Apple laptop,
Metal, offscreen.

- **A frame stages far less than a chunk.** After the first frame, 357 frames staged 4.8 KiB at the
  median, 50 KiB at the 95th percentile and 309 KiB at most. A first frame staged up to 182 KiB, but
  for the icon pages: 490 KiB and 1047 KiB, the one frame that took two chunks. None staged an
  upload past a chunk.
- **Frames in flight make the chunks, one each**, as a chunk is unmapped at its submit and comes
  back once the GPU is done with it. An offscreen host submits with no limit: 184 frames of an
  animated page left 104 chunks held, and 129 to 153 with four such processes at once.
- **A window is held back by its swapchain**, at a frame latency of 1, so it should need two or
  three. Read from the code, not measured in a window. Several windows share one backend and one
  belt.

## What a chunk costs

1 MiB, `MAP_WRITE | COPY_SRC`, mapped at creation; release build, the same laptop, 256 chunks.

| step | median | p95 | max |
| --- | --- | --- | --- |
| create | 70 µs | 109 µs | 143 µs |
| free one | 10 µs | 33 µs | 71 µs |
| free 32 at once (20 runs) | 338 µs | 402 µs | 402 µs |

## What a free gives back

Read from wgpu-hal 31.0.1 and gpu-allocator.

- **Metal**: the buffer's own memory.
- **Vulkan**: a place in a host block of 64 to 128 MiB under `MemoryHints::Performance`. The block
  goes back to the system once it is empty and not the last of its memory type, so below 64 MiB of
  chunks a free only makes room for other buffers.
- **GL**: the driver's buffer, or a `Vec` where the backend emulates maps.

## How others trim

| who | unit | trims | keeps |
| --- | --- | --- | --- |
| [Impeller `HostBuffer`](https://github.com/flutter/flutter/blob/master/engine/src/flutter/impeller/core/host_buffer.cc) | 1 MB blocks, a set per frame in flight; a larger one its own buffer | each frame | what that frame used |
| [Dawn `DynamicUploader`](https://github.com/google/dawn/blob/main/src/dawn/native/DynamicUploader.cpp) | 4 MiB rings; a larger one its own buffer | as each empties | the last ring |
| [Godot `_staging_buffer_allocate`](https://github.com/godotengine/godot/blob/master/servers/rendering/rendering_device.cpp) | blocks | never; stalls at a maximum | all |
| [ANGLE `DynamicBuffer`](https://github.com/google/angle/blob/main/src/libANGLE/renderer/vulkan/vk_helpers.cpp) | equal buffers on a free list | those of an old size | all of the size |
| [iced](https://github.com/iced-rs/iced/blob/master/wgpu/src/lib.rs) | `StagingBelt` | never, a `TODO` | all |

- **Trimming each frame was refused for `StagingBelt`**: it allocates again wherever use differs
  from frame to frame ([#10383](https://github.com/gfx-rs/wgpu/pull/10383)).

## After

The pool of `UploadStaging` and a limit of three submits in flight on a headless host, against the
belt; release build, the same laptop.

- **Peak memory** of 3 s of the animated page, offscreen at 3840 × 2160: 313 MB, from 993.
- **A frame's time does not move.** The host's call for a frame, the GPU waited for between two, in
  µs over 600 to 1500 frames, the spread over the runs:

  | page | | median | p99 | max |
  | --- | --- | --- | --- | --- |
  | 10 rects, 10 runs each | belt | 24 to 31 | 34 to 36 | 42 to 72 |
  | | pool | 31 | 34 to 39 | 43 to 65 |
  | after 8 frames of 30,000 rects, while their chunks go | belt | 24 to 26 | 34 to 37 | 50 to 58 |
  | | pool | 24 to 25 | 32 to 36 | 47 to 55 |

- **The limit costs a run only where the page is almost empty.** 1500 frames of 10 rects with no
  wait between them take 156 ms, from 133, 16 µs more a frame; 800 of 1000 rects take the same
  193 ms.
- **How the limit waits matters.** Polling by empty submits took 220 ms for the 1500 with a sleep of
  100 µs or 20 µs between two, and 47 s with none, as each submit queues on the GPU it waits for.
  wgpu's wait for one submission wakes on its fence.
- **An upload past a chunk** cost a buffer each frame: 3 MiB took 277 µs at the median, 498 at the
  99th percentile, and 44 and 47 in three kept chunks.
