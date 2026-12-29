# Pipeline builds and asset loads (2026-12-29)

What a build or a load costs, and what frames cost while another thread builds, behind the worker
(`AGENTS.md`) and `crates/palantir-render/src/gpu/AGENTS.md`, Pipelines. Hosts: a recent Apple
laptop, Metal; the board, a single-board computer with a V3D GPU, Vulkan (`v3dv`). wgpu 31.0.1. One
run a figure unless it says otherwise.

## One pipeline, with nothing in the driver's cache

Built one after another; on the laptop from slot sets it had never compiled, on the board with
Mesa's shader cache off. *One page* reads slot 0 of each atlas list alone, *two* also slot 1 of the
masks, *any* all four slots of both. Unclipped half; the clipped half is within 25 %, but for the
board's raster (31, 34 and 55 ms).

| pipeline | board, one page | two | any | laptop, sets of 1 to 3 pages |
| --- | --- | --- | --- | --- |
| shadow, general | 9.26 s | 9.41 | 9.75 | 104 to 149 ms |
| shadow, tables | 2.84 s | 2.85 | 2.87 | 77 to 81 ms |
| shadow, wide tables | 2.83 s | 2.85 | 2.86 | 79 to 101 ms |
| raster (text and icons) | 20 ms | 22 | 37 | 97 to 102 ms |
| box, one color | 2.24 s | | | |
| box, gradient | 2.40 s | | | |
| image in a rect | 0.81 s | | | |
| all 20 a format starts with | 41.8 s | 42.2 | 42.9 | |

- **The count of pages hardly moves a build's time**: 5 % on the slowest one.
- **The 20 took 13.9 s side by side on the board's four cores**, once, for the *any* set, and 18 ms
  from the driver's cache. The laptop's 22 took 0.8 to 0.9 s in turn.
- **The frame that opens a second page builds what it draws over the new set.** In
  `frame-times`' `gpu/theming`, whose frame draws no shadow then, that is one raster pipeline.

## A frame through the *any* pipelines

`own` builds for the open slots, `any` for all, over one page, ABBA on the laptop:

| case | own | any |
| --- | --- | --- |
| `integration/frame/gpu/scrolling` | 289.6, 289.5 µs | 291.2, 289.8 |
| `integration/frame/gpu/typing` | 295.3, 292.6 µs | 294.7, 287.6 |
| `atomic/main_pass/gpu/scrolling` | 81.06, 81.03 µs | 81.67, 82.23 |

On the board `gpu/theming`'s median read 6.8 ms against 6.9. Its whole repaints, the commit before
the one shader against that commit, ABBA:

| case on the board | before | after | |
| --- | --- | --- | --- |
| `integration/frame/gpu/scrolling` | 6.005, 6.030 ms | 6.081, 6.091 | +1.1 % |
| `integration/frame/gpu/resizing` | 5.985, 5.992 ms | 6.048, 6.076 | +1.2 % |
| `atomic/main_pass/gpu/scrolling` | 5.553, 5.554 ms | 5.625, 5.623 | +1.3 % |

An earlier measurement gave +2.7 to +3.1 %; what moved between the two is not known.

## Frames while another thread builds

2,000 frames a case, a second thread building raster pipelines no cache holds, without a pause;
ABBA, both runs of each.

| host, case | quiet: median, slowest | building: median, slowest |
| --- | --- | --- |
| laptop, scrolling | 0.28 ms, 1.0 | 0.63 ms, 2.7 |
| laptop, typing | 0.29 ms, 1.0 | 0.62 ms, 2.8 to 3.0 |
| board, scrolling | 5.5 to 5.6 ms, 10.4 to 11.9 | 5.7 ms, 10.4 to 10.8 |
| board, typing | 2.6 ms, 3.2 | 2.9 ms, 5.2 to 5.6 |

- Each build took 89 ms on the laptop and 58 on the board, so no frame waited for one.
- wgpu-core's `create_render_pipeline` takes no lock around the driver's call; on OpenGL the
  backend holds its one context for the whole build, and another thread's wait for it panics after
  1 s on Windows and 6 s on EGL (`wgpu-hal`, `gles/wgl.rs`, `gles/egl.rs`).
- Not measured: a desktop GPU, Windows.

## The first window, before and after the worker

The showcase in a window, the commit before the work against the last of it, a frame asked for at
each refresh. *Cold* is nothing in the driver's cache: on the laptop a changed shader text, four
runs each; on the board Mesa's cache off, two runs each. Times are of the frame's work on the CPU,
its waits for builds among it, not the GPU's.

| host | first frame, before | after | worker through, from the start |
| --- | --- | --- | --- |
| laptop, cold | 607 to 622 ms | 173 to 177 ms | 2.9 s |
| laptop, warm | 13 to 15 ms | 7 to 9 ms | 0.08 to 0.09 s |
| board, cold | 21.0 s | 2.3 s | 57 s |
| board, warm | 77 to 99 ms | 52 to 63 ms | 0.25 to 0.28 s |

- **No frame after the first waited for the worker.** The slowest while it built, the general shadow
  among it, took 0.5 to 0.6 ms on the laptop and 0.7 and 1.5 ms on the board, whose median is 0.3.
- One cold run on the board before the work showed its first frame 69 s after the start, 48 of them
  ahead of the frame; the next took 21.1 s in all. The cause is not known.

## A page that opens, before and after the one shader

`cargo frame-times`' `gpu/theming`, 2,000 frames, nothing in the driver's cache; the slowest frame.

| host | before | after |
| --- | --- | --- |
| laptop, three runs each | 97 to 99 ms, frame 1677, which opens a page | 1.9 to 2.0 ms |
| board, two runs each | 51 and 53 ms, frame 1677 | 26.5 and 26.7 ms, frame 1410 |

Frame 1410 builds nothing: it takes 26 ms with the driver's cache on too, before and after.

## Loads, on the laptop

| load | time |
| --- | --- |
| PNG decode, 512², 2048², 4096² (synthetic, noisy) | 1.1, 16.8, 77 ms |
| SVG parse, logos of 2 to 10 KiB | 9 to 39 µs |
| SVG raster at 16, 64, 256, 1024 px, the slowest logo at each | 0.09, 0.44, 1.0, 3.8 ms |
| register a font of 854 KiB (`fontdb`) | 13 µs |
| scan the system's fonts, warm | 11 ms |
