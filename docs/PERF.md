# Perf journal

What the optimization runs learned: how to measure on the hosts, where the time goes, what was
refused and why, and what is open or waits for a measurement. A kept change's full numbers are in
its commit. The frame fixture changed on 2026-11-11 and again on 2026-12-31, when the showcase was
drawn anew, and the frame cases ran another page from 2026-12-25 to 2026-12-28. So a frame number from
before 2026-12-31 reads as a share, not a time.

## Measuring

- **Every A/B is a per-case ABBA**: `--exact <case> --measurement-time 3 --warm-up-time 1`, legs
  A, B, B, A, medians compared, the binary pinned with `taskset -c N setarch -R`. A sequential
  A/A moved the local CPU cases by up to 7 % and the GPU cases by up to 31 %.
- **Hosts.**
  - local: a high-end laptop, its NVIDIA GPU alone, Vulkan; one pinned core. A bench build peaks
    at 4.7 GB cold, 3 GB after.
  - fanless: a fanless Apple laptop with little RAM, Metal, no pinning; 2.2 to 2.8 GB a build, so
    one at a time.
  - handheld: a handheld AMD APU, RADV; one pinned core, governor `powersave` without `sudo`; 3.0
    to 4.2 GB a build, 6.0 GB since the atlas pool (2026-11-12). It kills a user's processes when
    the SSH session that started them ends, so a run holds its session.
  - windows: a mobile AMD iGPU, Windows, Vulkan; pinned through `ProcessorAffinity` in a PowerShell
    ABBA runner; 4.2 to 4.7 GB a build. The rustup `cargo.exe` and `rustc.exe` are symlink proxies
    that fail over SSH (os error 448), and `sccache` does not start there: a build runs the
    toolchain's binaries by full path with `rustc-wrapper = ""`. A push to its bare repo needs
    `--receive-pack="powershell git receive-pack"`; criterion writes CRLF, and cargo prints
    `benches\palantir.rs` with a backslash.
  - intel: a laptop's Intel integrated GPU, Vulkan through Mesa's anv; one pinned performance core,
    governor `performance`. A bench build takes 6.0 GiB of system memory cold and 5.8 GiB after,
    read off `MemAvailable`, as `rustc` runs under the `sccache` daemon outside cargo's process
    tree.
  - board: a VideoCore single-board computer; core 3, governor `performance` from the kernel
    command line (`cpufreq.default_governor`). It builds nothing, as an LTO link there takes
    too long: its binaries are cross-built on a Mac with `zig cc -target aarch64-linux-gnu.2.41`
    behind a wrapper that drops `--fix-cortex-a53-843419`, `-Wl,-O1` and cc-rs's
    `--target=<triple>`, 4 minutes and 4.5 GB a build; `cargo zigbuild --profile bench
    --target aarch64-unknown-linux-gnu.2.41` builds it with no wrapper, 5 to 7 minutes. Cargo
    keeps a workspace's build directory under its cache, keyed by the workspace's path, whatever
    `CARGO_TARGET_DIR` says, so a native and a cross build of one worktree take turns. A bench
    binary reads no file at run time, so it runs from any path; only tests read
    `CARGO_MANIFEST_DIR`.
  - apple: a recent Apple laptop, Metal, unpinned; a bench build peaks at 3.9 GB in one process
    and takes 2 minutes warm. Its Xcode runs `xctrace` (Metal System Trace, Time Profiler); a
    board cross-build here and a local build together peak at 8.9 GiB of the process trees,
    `sccache` and `zig` included.
  - mac: a larger Apple laptop, the damage sweep's. A macOS Local Network permission belongs to
    the app that started the `tmux` server: a server started before it gets `No route to host` to
    every LAN address until it restarts.
- **The slowest frame is `cargo frame-times`'s**, frame by frame over the frame cases: a criterion
  case divides a batch by its count and hides a stall.
- **Noise floors** (ABBA A/A):

  | host | CPU cases | GPU cases |
  | --- | --- | --- |
  | local | under 1 %, at most 2 % | up to 8.4 % (`frosted/scrolling`), 7.4 % (`blur/scrolling`), 6.3 % (`pair_near/scrolling`) |
  | fanless | under 0.6 % | under 0.9 % |
  | handheld | under 0.7 %; `frame/cpu/alternating` and `backdrop_frame/cpu/blur/cached` bimodal, 12 to 15 % | median 0.7 %, up to 11 % on `*/cached` |
  | windows | under 0.7 % | median 1 %, up to 8 %, 23 % on `pair_near/scrolling` |
  | board | under 0.3 % | under 0.3 %, `glass/hover` 0.7 %, `record_pass` 5 % |
  | intel | under 1 %, `frame/cpu/partial` 1.9 %, `typing` 1.7 % | under 1.5 %, `frame/gpu/alternating` 6.3 %, `frame/gpu/partial` 17 %, `backdrop_frame/gpu/blur/moving` 15 % |
  | apple | under 1.2 % | `frame/gpu` under 2.9 %, `main_pass/gpu/partial` 48 % |

- **CPU A/B across binaries moves by code placement.** A change a case never runs moved it 4 %
  (`backdrop_frame/cpu/*/cached`), a commit that only added a GPU bench moved `layout/cached`
  +5 %, and a tight loop doubles when its branch crosses a 64-byte line
  (`half_simd/from_f32x4/runtime_simd`, 60 ↔ 114 ns). Judge a small CPU change inside one
  binary, switched at run time, or read the moved case's code before believing it.
- **The fanless has no fan and drifts**: one ABBA read a base binary 16 % slow on both A legs. Confirm
  a surprising fanless result with interleaved short runs. It writes no timestamps between passes, so
  `backdrop_blur`, `backdrop_capture` and `backdrop_composite` read wall clock there.
- **Apple GPUs compile with fast math**: shader variants equal in IEEE arithmetic differ by up to
  one f16 step at 1 (2⁻¹¹). A bit-exact check of a shader change compares frames on each host's
  own device (`f16diff`).
- **An APU's GPU frames are not its CPU's**: on the AMD iGPU under RADV an empty submit and wait took
  250 µs (19 µs on the fanless), and with the iGPU busy the core ran at 2.0 GHz with an IPC of 1.8,
  so `frame/gpu/partial` spent 1.1 ms in record against 0.18 ms in the CPU harness. Read CPU
  work off the CPU arms.
- **Tools.**
  - CPU: DWARF call graphs do not unwind in the bench binaries; `perf record --call-graph lbr`
    gives callers on Intel, and `perf annotate -l` ranks source lines. A diagnostic build that
    stubs one call out (no probe, no check) gives its ceiling in one ABBA.
  - GPU: `atomic/main_pass_batch` times each pipeline from in-pass timestamps (not on Apple
    GPUs); `RADV_DEBUG=shaderstats` prints registers and occupancy; a shader that returns at
    once, or blending off, splits raster from ALU. V3D: `V3D_DEBUG=shaderdb` with
    `MESA_SHADER_CACHE_DISABLE=true` prints instructions, threads and spills, `nir` names each
    entry point.
  - intel: `perf_event_paranoid` is 2, so a call graph needs `--user-callchains`, or perf
    refuses every event. `INTEL_DEBUG=wm` with `MESA_SHADER_CACHE_DISABLE=true` prints each fragment shader's
    SIMD widths, instructions and spills; `/sys/class/drm/card*/gt_act_freq_mhz` reads the GPU's
    clock during a run. `perf report --children` over an LBR capture does not finish; a script that
    sums `perf script`'s call chains does. A frame case runs 1 s of warm-up and 3 s of samples
    whatever `--measurement-time` says, as its `Scale` sets both, so a capture of its frames alone
    starts after the setup and ends before the analysis (`perf record -D`).
  - apple: `xctrace record --template 'Metal System Trace'` over one case, then
    `xctrace export --xpath '…/table[@schema="metal-gpu-intervals"]'` gives each command
    buffer's vertex, fragment and blit intervals and its CPU-to-GPU latency; the Time Profiler's
    `time-profile` table holds a `tagged-backtrace` a sample. The export writes each value once
    with an `id` and every repeat as a `ref` to it, so a reader resolves refs before it groups
    rows: by `channel-name`, `event-label` and `cmdbuffer-id`, summing `duration` and reading
    `start-latency`.
  - board: `perf stat` takes the A76's `l1d_cache_refill`, `l2d_cache_refill`,
    `l1i_cache_refill`, `stall_backend` and `stall_frontend` in user mode (`perf_event_paranoid`
    is −1); `perf record -e <event>:u -c 2003` samples where each lands. `V3D_DEBUG=vs,shaderdb`
    prints a vertex shader's QPU code beside its counts.
  - Missing: no Xcode on the fanless, so no Metal trace there; RGP opens captures only in its GUI;
    the distribution's RenderDoc ships no Python module.

## Where the time is

- **Fewer draws buy no frame time on any host** (2026-11-14, ABBA, 240 → 141 draws): GPU frames move
  inside each host's floor, and CPU frames take up to 5 % longer, as the composer's groups span
  every clip. No host spends enough a draw for 99 fewer to show on these scenes.
- **The composer's groups span every clip**, which costs `atomic/composer/cpu/*` 6 to 43 % at 4096
  draws (apple): the paint-order grids' union no longer rejects, so each draw walks a tile.
- **The CPU frame** (local, `frame/cpu/hovering`, LBR call stacks): record is nearly all of it.
  `open_node` 21.6 %, `Ui::response_for` 10.1 %, `post_record` 9.7 %, `Text::show` 5.4 %,
  `Button::show` 4.9 %, the text shape's push 4.7 %, `widget_id` 3.8 %, and the chrome check, before
  it was made one test, 4.4 %. Flat at an IPC above 4: only fewer instructions move it.
- **The scrolling frame**: `CascadeEngine::refresh` 13 %, `compute_paint_rect` 9.3 % and
  `DamageEngine::compute` 3.7 % of `frame/cpu/scrolling` (local), as a scroll moves every paint rect
  under the viewport and the refresh computes each again.
- **The frame follows the node count**: 72 to 73 ns a node of `atomic/record/cpu/frame` (apple). The
  pill of a segmented group is five nodes, and a segment one, or three with a glyph and a label. A
  label moved from a node of its own to a shape on its segment's saves about 45 ns of those 72, as
  its text stays: 0.7 of 21.9 µs to record the Sizing page with 15 of them, 0.25 of 17.2 the Strokes
  page with 6 (2027-01-01, apple). The Controls page, which the frame cases run, has none.
- **An action frame records twice** (`typing`: two passes, and a full cascade rebuild as `""`
  and `"x"` differ by one shape).
- **The theming frame is a resize frame**: layout 40 % and record 35 % of `cpu/theming` on the
  fanless.
- **The main pass on the AMD iGPU** (old fixture, `main_pass_batch`): the quads are
  raster-bound, as a shader that returns its fill at once times the same, and blending off saves
  27 % of them; the shadows are two thirds raster, a third coverage math. Every fragment shader
  sits at 24 to 48 VGPRs and 20 to 32 waves a SIMD, with no spills.
- **Backdrop passes** (`docs/research/2026-10-28-backdrops.md`): a blur pass costs the Apple laptop
  about 48 µs whatever it draws and the AMD iGPU about 6 µs; on the AMD iGPU a frame's backdrop work
  is the composite, then the blurs, then the captures. Of the composite, the B-spline read, the
  grain and the luminance ceiling cost about alike.
- **On the board the GPU is the frame**: `frame/gpu/scrolling` spends 0.55 ms on its CPU half. In
  `backdrop_frame/gpu/blur/scrolling` most of the time is the pass breaks, each a load and a store
  of the whole target.

- **A GPU frame waits for its device in the bench**, so the CPU and the GPU never overlap. On the
  APUs the CPU half is most of it. A partial frame's passes are small; the copy of the whole
  backbuffer onto the target is not: without it `hovering` and `partial` run 16 to 33 % faster on
  every host.

- **Where the CPU frame's cycles are not** (intel): the frame fits in the L2, so data layout and
  cache locality move nothing, and fewer instructions are the only lever. Store-forward blocks run
  at 8 to 12 per 1k instructions, from a large value written field by field and read back whole;
  removing three of those sources moved the frames under 1.5 % (Rejected).
- **The board's main pass, taken apart** (run 12, `main_pass/gpu/scrolling`, 4.13 ms): 1.84 ms with
  no draw at all, the clear, the tile stores and the submit; the boxes' interiors 1.40, which is
  fill; the vertices about a fifth, now indexed. Its partial frames do not draw: their 2.4 to 2.7 ms
  are the canvas and the copy of the backbuffer to the target.
- **The apple's GPU frames read the latency more than the work** (run 12, Metal System Trace): each
  command buffer waits 117 to 190 µs from its commit to its start, where a whole repaint's main pass
  takes about 90 and a partial frame's 4, with 65 for the copy-out.
- **The apple's small repaint is mostly the bench's round trip**: a 16 × 16 clear alone, submitted
  and waited for, takes 221 of the 277 µs of `frame/gpu/partial`, 7 of them work. A window waits for
  no frame's completion, so its cost there is 64 µs of CPU and 80 of GPU, and the copy-out is the
  one large part.
- **The board's CPU frame** (run 12): IPC 2.0 to 2.2, backend stalls 15 to 24 % of cycles. The L2
  refills land where the L1I refills do, so the L2 serves code as much as data, and cutting the data
  a frame compares moved no frame (Rejected).
- **Current numbers** (run 12, `perf-frame` at `eebd66bfd`, ABBA medians, µs):

- **The showcase's glass page against its flat one** (2026-12-31, apple, medians of 2 and 3 runs, µs):
  a whole repaint costs five times the GPU time, and each CPU frame less. Of `gpu/alternating`, 1.72 ms, the three window-size gradients take 0.57, the bar's blur
  0.17, and 0.96 stays with neither.

  | arm | `frame/cpu`, flat | glass | `frame/gpu`, flat | glass |
  | --- | --- | --- | --- | --- |
  | `cached` | 22.2 | 19.2 | 22.3 | 19.3 |
  | `hovering` | 24.9 | 22.5 | 269 | 278 |
  | `partial` | 31.7 | 28.2 | 277 | 278 |
  | `alternating` | 36.0 | 29.7 | 323 | 1,657 |
  | `scrolling` | 39.8 | 30.6 | 285 | 1,588 |
  | `resizing` | 73.5 | 43.5 | 322 | 1,766 |
  | `typing` | 40.4 | 35.3 | 286 | 281 |
  | `theming` | 86.0 | 66.7 | 374 | 1,888 |

- **The GPU frames on the intel are pixels** (run 11): the GPU runs at 300 of its 1400 MHz, as the
  kernel's frequency control picks for a device busy part of each frame, and a pass writes about 8
  pixels a clock. The copy of the backbuffer onto the target is 75 % of `frame/gpu/partial`, and
  takes twice as long under a sleeping wait as under a spinning one. The CPU half is 210 to 380 µs,
  most of it wgpu-core and anv recording and submitting.
- **Current numbers** (run 11, ABBA medians at `880111750`, the intel):

  | arm | `frame/cpu` | `frame/gpu` |
  | --- | --- | --- |
  | `cached` | 31.3 µs | 32.1 µs |
  | `hovering` | 38.4 µs | 1,572 µs |
  | `partial` | 49.2 µs | 1,653 µs |
  | `alternating` | 57.6 µs | 2,272 µs |
  | `scrolling` | 60.4 µs | 1,845 µs |
  | `resizing` | 76.3 µs | 1,989 µs |
  | `typing` | 91.3 µs | 1,681 µs |
  | `theming` | 148.0 µs | 2,216 µs |

## Rejected

- **A layout that arranges each child as it puts it** (2026-12-30, apple): no row and no list of
  rects, by a call into the pass. Slower on every panel, as each level of nesting holds the layout
  on the stack: `canvas_forced_miss` 80 µs against 71, `wrap_forced_miss` 62.5 against 55,
  `broad/resizing` 97 against 91, `deep/resizing` 24.5 against 21.4.
- **The child list generic over the pass**, in place of a trait object (2026-12-30, apple):
  `deep/forced_miss` 42.6 to 38.3 µs and every other case the same or slower, for a type parameter
  on each app's layout.
- **A node's intrinsic slots looked up together** (2026-12-23, apple): one probe of the snapshot map
  for a node's four slots, in place of one a slot. Within the floor.
- **An index of a shaped buffer's rows for the text probe** (2026-12-29, board, ABBA): each row's
  line, first byte, rect and baseline, kept with the buffer. A row selected whole takes its extent
  from its two end glyphs instead (`text_row::extent`), with nothing kept, and a query takes the
  buffer `layout` found without comparing the text again. By case, with neither the index nor these,
  with these, and with the index, which another run measured:

  | `text_shape/cpu/probe/` | neither | these | index |
  | --- | --- | --- | --- |
  | `long_field`, 2,000 lines | 1,946 µs | 255 µs | 37 µs |
  | `last_line` | 262 µs | 209 µs | 28 µs |
  | `last_hit` | 192 µs | 168 µs | 28 µs |
  | `soft_wrap` | 516 µs | 292 µs | 507 µs |
  | `edit` | 708 µs | 708 µs | 718 µs |

  The index costs every edit of a multiline field, and a second path through each query for a text
  of one line, which has none. Reopen with an app that edits texts of thousands of lines.
- **Inlining forced on the color constructors and `Paint::is_valid`** (2026-12-28, three hosts):
  −9 to +3 % on operations of 3 to 65 ns, one of them slower on two hosts, no frame case moved.
- **An early exit from the pointer's hit test** (2026-12-28, three hosts): a move that stays on its
  target −44 to −56 %, a miss over 8,192 targets up to 88 % slower on the handheld.
- **Changes that only cut draws** (2026-11-14, by "Fewer draws buy no frame time on any host"): a
  draw's layer, the lowest it fits; one raster stream for glyphs and icons; one ordered lane of runs
  for every family, as WebRender's batch list; clip distances for cut draws
  (`Features::CLIP_DISTANCES`); an image or a mesh a draw joined across neighbors; a curve ordered
  by its sub-instances' bounds. Each spends composer or backend work for draws no host shows. Reopen
  with a scene whose frame a host spends in its draw calls.
- **A fence a clip scope**, so a draw in a clip apart from the rest scans only its own rects
  (2026-11-14, apple): `clips/rect` 8 % slower, as the check walks a tile a clip and the walks it
  saved were as cheap.

- **A smaller `Response`** (2026-11-11, intel): one grown by 64 B moved every CPU frame within ±0.5
  %, so a compaction of its public fields would buy nothing measurable.

- **A name compared and hashed over its own bytes**, not a font family's whole 63 (2026-11-11,
  intel): `animation/cpu/steady` +4.7 %, frames −0.2 to +0.9 %, as the slice adds a length test and
  a variable-length compare.

- **Run 12, the board and the apple, ABBA:**
  - the chrome rows' hashes in a column of their own: every CPU frame within ±1 %;
  - `DamageRegion::add` scanning its rects as branch-free lanes: `region_add` −22 to +26 % by case,
    `frame/cpu/theming` +0.4 %;
  - the backbuffer drawn to the target on V3D (`BackbufferOut::Draw`): partial frames +68 %;
  - a box interior laid out as a cap a corner, a central quad and two side strips: −0.48 % of the
    main pass, and pixels of four goldens moved;
  - no blending for the quads on V3D: −0.3 % of the main pass.

- **Three store-forward sources of the CPU frame** (2026-11-11, apple, intel and board):
  `Shapes::push` and `Tree::push_shape` inlined, frames −1.5 to +1.1 %; the animation tick reading
  its request in place and returning nothing for a resting row, `animation/cpu/steady` −10.7 to +21
  % by host, frames within ±0.5 %; `InlineName` compared and hashed as eight words, frames +1 to
  +2.5 %.
- **One quad per box on the board** (`ShapeCells::OneQuad` for every form, diagnostic): its
  `main_pass/gpu/scrolling` +8.4 %, `frame/gpu/scrolling` +7.4 %; the template's vertices cost
  V3D less than the distance every pixel would measure.

- **Shape templates, the rest of the plan** (fanless): the template in the effect stage, within ±1
  %; one arc segment a corner, −1.2 % for a 41 % overshoot ring on a large circle; the region and
  the ring radius packed into one varying, −0.6 %; an interior zigzag in place of the fan, no
  change.

- **Shadows: the blur's reciprocals per instance**, handed on flat from `vs_shadow`: bit-exact,
  nothing gained (board 17.11 → 17.08 ms, fanless +2.0 %). The SFU does not bound the tabled shadows.
- **Blur: one residual loop for every device**: the mirrored loop takes V3D's σ 4 at 2048² from
  232 to 153 ms and the Apple laptop's from 6.2 to 14.3; the windowed one wins the Apple laptop 20 % and loses V3D
  2 to 3 %. Each device takes its own (Decisions).
- **Blur: `LoadOp::Clear` on the tent and first-axis passes**: +8 to +15 % on the AMD iGPU at 512², as
  a clear writes the whole mip.
- **Blur: the residual as a compute pass over workgroup memory** (FidelityFX Blur): both GPUs
  serve the reads from texture cache as fast; the barrier and fill lose (AMD iGPU +15 %, m-series
  +86 %, and wgpu zero-fills workgroup memory per dispatch on Metal).
- **Blur: halve above σ 2 texels, or cut the residual at 3σ**: the response leaves the Gaussian
  by 3.5 % and 0.83 % of its peak, past the 0.4 % `blur_plan` promises.
- **Blur: an unsigned-compare mirror in the tents' edge fallback**: +3.1 % on `160/2048`; it
  stays in the residual only.
- **Blur: two tents in one pass**: −11 % on `backdrop_blur/jobs/*` on
  the fanless, but 25 fetches a texel from the larger level, `backdrop_blur/48/2048` +145 %.
- **Blur only the texels the composite reads**: board −0.7 to −5 %,
  handheld −0.5 to −4.4 % but +1 % on the blur frames. A held capture serves a backdrop inside the
  snapped region, so the cut needs the footprint snapped everywhere it is read (damage, the
  encoder's filter, the capture), for a few percent.
- **Composite: dither by the sRGB slope**: no change; the composite does not wait on its `pow`s.
- **Composite: a cheaper grain hash**, **a narrower results atlas** (`Rg11b10Ufloat`,
  `Rgb10a2Unorm`): each changes pixels, a rendering change and not an optimization.
- **The spectrum loop's state**, its integrals read again or the lens surface computed once:
  board −2.5 to +3.3 % on the glass composite, its frames −0.4 % at best; handheld +1.2 %.
- **Captures: every capturing frame through the backbuffer**: −6 % on the fanless's `cards_apart`,
  +12 % on the AMD iGPU's `pair_near/scrolling`. Kept only where the captures add up to the surface.
- **Captures: sample the swapchain image**: wgpu 30 offers a sampled surface usage only on
  Vulkan (wgpu-hal 30.0.1 `metal/adapter.rs:474`, `gles/adapter.rs:1379`), and there it costs a
  bind group a frame, as each acquire is a new texture.
- **`LoadOp::DontCare` on the blit**: wgpu-core refuses it under
  `InstanceFlags::STRICT_WEBGPU_COMPLIANCE`, which a device the app opened can carry unseen.
- **A depth-ordered opaque pass** (Skia Graphite's; apple, 2026-12-28): no fill blending at all, its
  ceiling, takes 6.7 % off `frame/gpu/scrolling`, and cores of the large fills alone take 4.3 % with
  no depth attachment, no depth state in every pipeline and no depth value an instance (Decisions,
  "Large opaque fills draw their cores without blending"). What is left for it is 5 to 12 µs a
  frame, before its own cost.
- **No blending for opaque quad interiors** (Skia Graphite's depth-ordered opaque pass, or
  core-and-ring quads): a ceiling of −40 µs of a 436 µs pass on the AMD iGPU under RADV; on Windows'
  AMD iGPU and the handheld turning quad blending off moves no frame (run 10). The fanless
  reads otherwise (Decisions).
- **A join billboard as one quad, not sixteen**: −11.5 % on `curve_pipeline/join`, but the
  joint's clip planes test the interpolated `phys`, so 8 pixels of `polyline_gradient` move by
  up to 235 levels; testing `@builtin(position)` moves seam pixels against the goldens.
- **Mean and peak image taps**: the bench reads a 5120² texture 24 times a frame, the AMD iGPU's
  memory bandwidth; only a mip chain reads less.
- **A hit-test rect column for SIMD**: a miss scans 0.5 ns a row; a few hundred rows cost under
  0.3 µs.
- **A byte compare before `AnimatedLook::eq`**: the look holds padding.
- **`is_finite() && v >= 0.0` in a value kind**: LLVM folds it into a class test x86 lowers to 14
  integer ops; the kinds bound by `f32::MAX`, two compares.
- **cosmic-text's `shape-run-cache`**: −28.7 % on `cpu/theming`, but its key builds a `String`
  and clones the attributes per lookup, and its `trim` walks the map every frame; the shape
  store beats it by 8 %.
- **Shapes from resident buffers alone**: −11 % on the fanless's `cpu/theming`; 62 % of the misses
  found no resident buffer, as runs never rendered expire after probation.
- **Kept shapes on the entries' own expiry wheel**: within the floor, `resize_drag` +2.4 % on the
  fanless.
- **A memo of the theme blend's Oklab conversions**: a ceiling of about 3 % of `cpu/theming`,
  for a second form of the public `Lerp` through every derive.
- **A probe that skips its interaction half** for a widget the pointer does not engage: within
  each host's floor, handheld +1.7 %. A disengaged widget's interaction half is a few compares.
- **A probe by the widget's resolve position**, which skips the `by_id` map for a container
  probed after its children: within ±1 %.

- **The backbuffer drawn out on every device** (run 10): against the copy, Windows' AMD iGPU +8 to
  +10 % on the partial frames, the NVIDIA GPU +4 to +5 %, the handheld within its floor, and in
  run 11 the intel host's iGPU +37 % on the wait of `frame/gpu/partial` (1,366 to 1,865 µs). Kept on Apple
  GPUs alone (Decisions).
- **Opaque fast quads without blending** (run 10): a solid, sharp, pixel-aligned quad of full
  alpha through a pipeline with no blend, the same pixels. Every case within each host's floor:
  such quads are rare, and the blended quads hold the fanless's ceiling (Open).

- **A mask-only text shader** (run 11), the color and resampled paths pruned as `QUAD_FORM` prunes
  the quad's: `main_pass_batch/gpu/text` −3.6 % on the intel, every frame within its floor. Its
  SIMD8 and SIMD16 forms spill nothing, and one texel load serves a mask glyph either way.
- **`#[inline(never)]` on the replay of a cached text run, or on its miss path** (apple,
  2026-12-23). The two sit in one function, so `KeyedSlab` on the miss path costs the replay 2.7 %
  more instructions, counted over a fixed number of frames. Split apart, a steady frame retires 4
  to 6 % fewer than that, but its cycles stay within the 10 % one binary moves between runs.

## Decisions

- **A widget finds its look by type** (2026-12-31, apple): the lookup of a `ThemePart` in each
  themed widget costs an idle frame 0.7 µs, `cached` 21.2 to 21.9 µs. On a frame that repaints it
  does not show. It buys a look of an app's own that blends with the stock one. The path that learns
  a part stays out of line: inlined in each widget it cost 1 % more.
- **Core runs every layout through one indirect call, and frames pay about 1 %** (2026-12-30, apple,
  against `6f07f57d4`, whose core held the stock panels as kinds of its own): `record/cpu/frame`
  +0.4 %, `frame/cpu/cached` +1.6 %, `resizing` −1.2 %. With nothing kept, the layout cases rise 2.5
  to 4.8 %, a grid alone 10 % and a canvas alone 15 %, 1 to 2 ns for each child's data and each
  leaf; 192 nested stacks rise 7.7 %, and 9.6 % with all kept, 4 ns a stack for its store and hash.
  The first form cost a canvas 26 % and the nested stacks 17 %. What won it back:
  - What a panel gives a child is bytes in one buffer, not a value in a store for its type.
  - The size a widget was set to is worked out where a layout asks for it.
  - A run takes its work and what it keeps from the pool as one.
- **The theming case rises 8 % for a gap that is no longer rounded** (2026-12-30, apple). Its theme
  moves over a minute, less than an `f16` step a frame, so a rounded gap held for some ten frames
  and its panels kept their measure. With gaps rounded in the new build the case is level (−0.8 %).
  A theme change takes a fraction of a second, where each frame moves a gap past that step, so the
  gap stays exact. A number of this case from before does not compare.
- **The panels run by a public `Layout` cost what the drivers they replaced did** (2026-12-30, apple
  and intel): `integration/frame/cpu` −2.8 to −0.4 % on the apple, the layout cases −11.6 to +7.9 %.
  The first form, with a row copied for each child, lost up to half on a layout with nothing kept.
  What did it:
  - A child is a node and a mark until a layout asks for more, and its settings stay in the tree.
  - One stack frame a level, not one of each driver: the drivers' measure and arrange, and the
    restore of a kept subtree, are never inlined, and a layout's work is boxed.
  - One walk down the tree finds every content size a query asks for, where one walk an axis did.
- **A leaf pays for no panel** (2026-12-31, apple). With the layer between the passes and a panel
  gone, a call that tells a leaf from a panel ran for each leaf, and cost a grid 6.6 % and a wrap
  panel 4.5 %; inlined, `atomic/layout` is 0.8 to 3.9 % faster than with the layer. The measure of
  a leaf is out of line, as in it a level of nesting held 192 bytes more of the stack.
- **What is written in parts is not read whole right after** (2026-12-30, intel): the load waits
  for the stores to leave the store buffer, `ld_blocks.store_forward`. A node's four content sizes
  returned by value cost `wrap_forced_miss` 11 %, with fewer instructions; lent from the memo row
  they cost nothing. The apple shows the same at 2 %.
- **A literal color is a constant where it is written** (2026-12-29, board): `RgbaF32::srgb`,
  `srgba` and the test a `Paint` is checked by are `#[inline]`, so a color spelled in a record
  closure costs no decode and no check. `integration/damage/cpu/skip` −35 %; the showcase's frames,
  whose colors come from the theme, the same.
- **A tree whose shape held rolls up only what changed** (2026-12-29, board), in one reverse walk
  (`RollupChange`): `atomic/record/cpu/partial` and `scrolling` −6 %.
- **The cascade writes a node's paint rows into the arena itself** (2026-12-29, board), over the old
  ones while their count holds, through an enum of the two ways. The walk over a node's paint and
  its two callers are `inline(always)`, so each way compiles apart: `atomic/cascade/cpu/transform`
  −28 %, `frame/cpu/scrolling` −4.7 %. Refused: a closure for the store, as fast and harder to
  follow; rows appended to the arena's end and copied back, slower than either.
- **A cut label's shape is keyed by what it shows** (`TextCut`), not by the width that came to it,
  so every width that cuts alike is one buffer, one encoded run and no damage: `resize_drag/frame`
  23.0 to 3.8 µs. Refused: a shared pointer to the buffer in an entry for each width, which has no
  owner; the key of the width that cut alike before, which made a key depend on the frames before
  it.
- **The graphemes of a row are an iterator its callers loop over.** Refused: a callback for each
  grapheme, 16 % faster over `probe/single_line`, for code a person follows from top to bottom.
- **Large opaque fills draw their cores without blending** (2026-12-28, apple, one binary, forward
  and back; `QuadDraw::Core`, on the devices that drop hidden fragments, `HiddenFragments`), by the
  least area that splits a fill, on the showcase page:

  | split | cores | `main_pass/gpu/scrolling` | `frame/gpu/scrolling` | `resizing` | `alternating` |
  | --- | --- | --- | --- | --- | --- |
  | none | 0 | 93.3 µs | 302.7 µs | 313.7 µs | 336.1 µs |
  | from 65536 px² | 4 | 80.9 µs | 289.6 µs | 296.8 µs | 325.9 µs |
  | from 4096 px² | 27 | 83.0 µs | 295.9 µs | 313.9 µs | 335.5 µs |
  | every one | 54 | 86.0 µs | 308.8 µs | 334.0 µs | 349.5 µs |
  | no fill blends, edges wrong | | | 282.3 µs | 285.3 µs | 321.3 µs |

  Any bar from 32768 to 262144 px² gives the same. On Windows' AMD iGPU it lost, the main pass +8 %
  and `scrolling` +2.2 %, so no other device splits. Two prototypes, every core of a run in one draw
  ahead of it, blended and not, kept that loss, so the added draws are what it pays for.

- **The hash folds each word and starts from a seed** (2026-12-25, apple): the frames within the
  floor. The shift: 17 million sequences of two or three words, of round, mirrored and turned points
  and of `f16` lanes, all hash apart at each shift from 20 to 31, and 26 is taken. Refused: 32,
  which lays `x` on `y` and lost 38 % of them to a collision; 33 and 36 to 43, which lose some too.

- **A look animates in place** (2026-11-11, intel): the animation tick takes its request by
  reference and writes the value to show into its target, returning whether the row settled. A look
  at rest compares in place and copies nothing, where a by-value target was copied three times, 2.5
  % of a hover frame in `memcpy`. `animation/cpu/steady` −20 %, `instant` −32 %, the frames within
  the floor.

- **A paint carries a short effect name** (2026-11-11): a `Paint` grown by a material's 116 B
  measured record +2.8 to +4.6 %, CPU frames +0.5 to +3.9 %, animation +1 to +26 % (apple and
  intel). An effect name sits in 24 B, a font family's keeps 63: record −1.1 %, frames −0.1 to −0.9
  %. Refused: the material behind an `Arc`, which allocates where an app builds a material in its
  frame; a table of materials a paint names by handle, which takes a theme file's materials out of
  plain data.

- **Normals in the instance, refused** (run 12): each edge's outward normal worked out on the CPU
  and read from 32 B more a quad: −0.46 % of the board's frame, for 31 % more bytes in every
  template instance.

- **Halos and shadows on the template** (2026-11-11, `atomic/effect_pass/gpu/*`): the halo −34 % on
  the apple and −37 % on the board against a glow over its card's rect, shadows −9.9 and −5.0 %
  against the 3 × 3 grid. Refused: the halo as a bit of the instance's flags in one pipeline, a
  varying more read by every fragment, plain glows +4.2 % on the apple.

- **Shape templates indexed** (run 12): the template draws its 64 points a box through an index
  buffer where it drew 138 vertices, and its arc directions are sums of unit vectors. V3D's vertex
  stage for the template is about 500 instructions, run in binning and per tile. Board main pass
  −7.8 %, its whole repaints −5.9 to −7.2 %; apple main pass −3.7 %.

- **palantir's own `#[derive(Soa)]` against the soa-rs fork** (2026-11-22, apple): one row count and
  one capacity over every buffer, kept, frames −1.0 to −1.7 %. Refused: a `Vec` a column, each with
  its own length, same-tier images and `quads/clipped` +2 to +5 %, as every column's slice built
  from the one count is what checks a row's bound once.

- **palantir's own glyph rasterizer over skrifa against swash** (2026-11-22, apple):
  `text_atlas/gpu/cache_churn/prepare`, the case that rasterizes glyphs every frame, −9.7 %, and the
  bench binary 600 KiB smaller. Its masks move text edges by 2.3 of 255 on average where they
  differ.

- **The clip folded away where no draw names one** (2026-11-10, apple): with one pipeline for both,
  the clip's code cost a frame with no rounded clip 16 to 23 % of its main pass, and an early return
  on no chain 7 %, as the clip's registers stayed. Folded away, a page with no rounded clip runs
  within ±0.3 % of a build with no clip at all.

- **Shape templates** (fanless): a box, a circle and a triangle draw as a vertex-stage template, the
  main pass 221 → 146 µs and `frame/gpu/scrolling` 577 → 483. The cost follows the varyings a
  fragment reads: 13 scalars 180 µs, their colors packed as f16 149, three more than the reference's
  315.

- **A chrome is checked in one branch-free test**; the asserts that name the broken rule run only on
  the cold path, so a panic keeps its message and caller. CPU frames −3.2 to +0.4 % over four hosts.
  Refused: dropping the per-frame check for `debug_assert!`, against "a wrong value never draws
  quietly" (`AGENTS.md`, Input validation).
- **A shape outlives its size.** Shaping runs unhinted, so glyphs are in em units: a miss lays out
  the shaped lines of a resident or expired buffer of its `ShapeIdentity` at another size or
  leading, as cosmic-text's `Buffer::set_metrics` does; another width shapes again. `cpu/theming`
  −34 %. Refused: `shape-run-cache` and resident buffers alone (Rejected).
- **A theme transition blends in place** (`Lerp::lerp_into`), where a frame had cloned both 28 KiB
  themes: `cpu/theming` −2.6 % local, −2.0 % fanless.
- **The blur residual's loop follows the device**: `ResidualLoop::One` on Broadcom's VideoCore,
  `Windowed` elsewhere, by an `override` constant, both bit for bit (a test). Refused: one form
  for all (Rejected); a vendor list nobody measured. board σ 4 −34 %, fanless −20 %.
- **The cutout tables keep what they baked**: each table's placement holds the span of it baked in
  earlier frames, so a frame bakes only what it lacks. Refused: a cache per window's plan, which another window's bake would
  void unseen; baking more tables, which changes which shadows read one. Pi frames −13 to −21 %,
  fanless −9 to −12 %.
- **A partial frame paints a damage canvas where a pass moves its whole target**: on Arm,
  Imagination, Qualcomm and Broadcom GPUs (`PassTraffic::WholeTarget`, ANGLE's tile-based list
  less Apple) a partial frame clears a `DamageCanvas` over its scissors' bounds and copies each
  scissor into the backbuffer, every pixel the backbuffer path's (a test). Refused: Vulkan's
  render area, which wgpu does not expose; the canvas on Apple GPUs, where it gains nothing.
  Pi `frame/gpu/partial` 7.37 → 3.73 ms. Sources:
  [Vulkan Guide, tile-based rendering](https://docs.vulkan.org/guide/latest/tile_based_rendering_best_practices.html),
  [Dawn render-pass-render-area](https://dawn.googlesource.com/dawn.git/+/refs/heads/main/docs/dawn/features/render_pass_render_area.md),
  ANGLE `vk_renderer.cpp` (`isTileBasedRenderer`), Mesa V3DV `v3dv_cmd_buffer.c`.
- **A lens's spectrum tables are a buffer**, which the backdrops' group binds. Refused: the tables
  as WGSL constant arrays, which V3D indexes by a select over every entry. Measured together with
  glass's pipelines of its own, since undone (Open, "One glass"): Pi glass frames −26 to −41 %.
- **A glass backdrop's footprint holds what its lens reads, not its reach**: `LensOptics::margin`,
  from the backdrop's narrowest side where the cascade knows it, the box's own, its shadow left
  out. Glass frames −5.6 to −10.6 % on the
  board, handheld and mac; one texel of 54 handheld frames moves by one f16 step at 1.

- **The backbuffer reaches the target by a draw on Apple GPUs** (run 10), a full-screen blit, where
  the copy reads it through another engine; `Copy` elsewhere, as the draw loses on the immediate
  GPUs (Rejected). Fanless: `backdrop_frame/gpu/blur/sliding` −6.2 %, `glass/under` −4.5 %. Refused:
  the draw on the other tilers, which nobody measured.

- **A frame's repaint follows its scene and its rects' waste** (`cargo damage-sweep`, which holds
  the catalog, the grid and how to read it). A pair of rects merges by the pixels its bounds add
  past what the two cover, 5,000 px² at most, overlapping or not. A frame repaints whole past a
  share of `d / (d + 400)`, of the density `d`: the rows that draw on the surface per million
  physical pixels, and 300 for all of the surface under backdrop footprints. Sum of CPU and GPU,
  each scenario's regret past its cheapest decision as a percent of that frame, over six stages of
  content, scale and surface; `scene_glass`, added after, is without and with the backdrop term:

  | host | mean, one share 0.4 and a 20,000 px² budget | mean, now | worst, then | worst, now | `scene_glass`, no backdrop term | with it |
  | --- | --- | --- | --- | --- | --- | --- |
  | mac | 3.6 | 0.7 | 37 | 17 | 10.8 | 0.6 |
  | handheld | 17.8 | 2.2 | 137 | 78 | 15.1 | 1.3 |
  | windows | 3.7 | 0.4 | 105 | 30 | 12.3 | 0.0 |
  | board | 15.8 | 2.8 | 243 | 42 | 14.6 | 0.6 |

  Without the bare `plain` stage, the mean goes from 4.0 to 1.1. The worst left is a caret on a
  screen of two rows, which repaints whole. Rows count as they draw: a child marker draws nothing,
  and a frame culls a row off the surface however it repaints, so a long list or a zoomed-out graph
  is no dense screen. The backdrop term's 200 scored 0.06 better than its 300, and reads a share of
  about 0.26 on the screen where a toolbar's and a sidebar's stale rects cover 24 %, a cliff of 65
  to 104 % a step past it. Refused, each from the best policy of its host group, read before rows
  counted as they draw:
  - always merging overlapping rects: a 4 % crosshair repainted whole, 19 to 105 % past its best
    frame, mean 2.8 against 0.7 on mac, handheld and windows;
  - the bounds as the measure, or whole past half the surface in bounds, as a tiler holds no canvas
    there: 8.7 and 9.1 against 0.7, and on the board too, 4.7 and 4.6 against 1.1, as far small
    rects read as the whole surface;
  - a lower share on a stale backbuffer: at half, the board 2.7 → 1.1, the handheld 1.8 → 5.0;
  - a first whole frame through the backbuffer, a second route and its state: 0.86 → 0.74, the
    board 1.5 → 1.1;
  - a floor under the share: 0.1 read 3.2 against 0.8 on mac, handheld and windows;
  - a rect cap of 4: within 0.1 of 8, whose storage exists.

## Open

- **Stalled reads left in a layout with nothing kept** (2026-12-30, intel): about 4,000 a
  `wrap_forced_miss` of 80 µs, where a rect built from the extents of an axis is read whole. Not
  tried: a rect that keeps to registers across those calls. The record has them too, in
  `Recorder::open_node`, `WidgetId::from_hash` and `Forest::widget_id`.
- **The partial frame's copy-out**: 16 to 33 % of a partial frame on every host, and 75 % on the
  intel, whose GPU writes about 8 pixels a clock at 300 MHz; on the board the whole of it, as its
  partial frames do not draw (run 12). wgpu hands out
  each swapchain image uninitialized, so a partial frame writes all of it; only buffer age, which
  wgpu does not expose, would let it write less; its `present_with_damage` still asks for the whole
  frame.

- **A scroll as a translation**: paint rects kept in the space of the nearest scroll viewport,
  so a scroll changes one offset and not every row under it, as Chromium's property trees hold
  a scroll as one transform node and paint chunks in its local space. Damage diffs screen rects
  row by row and the encoder culls on them, so both would read through the offset. A ceiling of
  about a quarter of `frame/cpu/scrolling`; not spiked. On the intel, `CascadeEngine::refresh` and
  `compute_paint_rect` are 27 % of `frame/cpu/scrolling`, 16 µs, and 0.9 % of `frame/gpu/scrolling`.
- **The response probe**: 5 to 8 % of a CPU frame at 7.5 ns a probe. What is left is the
  geometry half's two table reads and the 152-byte copies.
- **`FamilyKeys::key` and `TextSystem::refresh`** compare a 64-byte family name and each reused
  run's text every frame (`memcmp`, 1.2 % and 1.3 % on the fanless).
- **One glass, its spectrum behind a branch** (`gpu::backdrop`, "One glass"): glass is the stock
  effect `effect/stock/glass.wgsl`, one program with its lens's spectrum behind a branch. That
  undid glass's pipelines of its own, `QuadForm::BackdropLens` and `BackdropSpectrum`, which had
  refused the branch as V3D spilled its registers on every backdrop, and which measured Pi glass
  frames −26 to −41 % together with the spectrum buffer (Decisions). Not measured on V3D since
  ("To measure").
- **The glass pipeline spills on V3D**: 1410 instructions, 32:74 spills:fills, two threads.
- **Glass's σ is the plan's most costly**: σ 4 physical runs the residual at level 0, 25 taps an
  axis; the bilinear pair at the 8 sub-texel bits the board and handheld report moves a pair's weight by
  up to 0.39 % of the peak.
- **Glass chrome keeps the lens's whole reach**: the cascade keeps no chrome lift, so
  `LensOptics::margin` reads no narrowest side for it.
- **A triangle's glass keeps the lens's whole reach**: `LensOptics::margin` bounds a sample by a
  rounded rect's chords, which a triangle's corner breaks. A bound of its own would take the
  capture back to what it reads.
- **A direct frame still copies its captures**: no sampled swapchain on Metal (Rejected).
  Skipping every copy took the fanless 5 to 12 % off the frames that capture.
- **A backdrop's break test reads one bounding box** of what was painted since the break, so an
  L-shaped layout breaks anew though no draw touches the footprint; no bench has one.
- **Shadow coverage per instance**: `filter_cdf_series` takes `1 / σ` and `h²/6` per pixel; the
  coverage math is about 40 µs of the shadows' 115 µs on the AMD iGPU.
- **A shadow corner stream per shadow, not per quad**: in a frame with a shadow every quad
  uploads 16 B of `CornerTables` that only shadow instances read. No bench shows the upload.
- **The rect form for a sharp fill**: a sharp unturned solid box draws the template's 64 points
  where a plain image draws four, as `FillForm` refuses `ShapeForm::Rect`. Gate: the
  main pass on V3D, whose vertex floor is 4.8 ms ("The board's vertex floor"); the vertex stage
  costs nothing measurable on an Apple GPU.
- **A material box's footprint takes in its drop shadow's halo**: a backdrop's rect is its
  shape's paint rect, so its capture and its damage hold the halo the box does not read. A rect of
  the box alone needs each node's shape lift and clip, which the cascade keeps only as a scale
  (`PlaneCascade::shape_scales`).
- **`Ordering::order` inlined into the curve lowering**: x86 needs it inlined (as a call,
  `curves/alone` +20 %), the fanless's `curves/alone` runs 21 % slower so and its `same_tier_mesh`
  23 % faster; no profile says why.
- **The board's tabled shadows** run at 2 threads where V3D runs 4 at 16 registers; a lean entry
  for the straight bands could run on 4, at twice the shadow draws. Ceiling, measured on the
  grid the template replaced: 15.0 against 17.1 ms.
- **The board's pass breaks**: each backdrop capture ends the main pass, 3.8 ms on V3D. Painting
  what lies under the backdrops into capture canvases first trades the breaks for drawing each
  footprint twice.
- **The board's vertex floor**: the main pass with every fragment entry trivial takes 4.8 ms.
- **The cutout bake's cost model** assumes a bake a frame; with held tables more keys would pay,
  but which shadows read a table is a rendering decision.
- **Shader costs with a profiler**: RGP on the AMD iGPU and Xcode's Metal System Trace on the fanless
  would split the main pass and `backdrop_frame/gpu/*/under`, which spends 1.6 ms over `hover`
  on the fanless.

## To measure

- One glass shader with its spectrum branch on V3D (`gpu::backdrop`, "One glass").
- The f32 corner points of a closed shape on V3D (`Quad` 64 → 100 B, step `3c010b1d1`).
- Opaque images occluding the quads under them, the image's opacity learned at upload: a
  full-bleed photo over cards, on the AMD iGPU's main pass. No showcase page has one. A shadow's
  cutout entry splitting a run its key joins, and icons in the raster lane, cut draws alone
  (Rejected, "Changes that only cut draws").
