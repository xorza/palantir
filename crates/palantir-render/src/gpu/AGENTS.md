# Rendering

How palantir draws, from the renderer's instance streams through wgpu: the decisions any change to
`renderer`, `gpu` or the shared WGSL in `effect::wgsl` keeps. Measurements behind them are in
`docs/PERF.md` and `docs/research/`.

## Module order

- **`gpu`'s submodules import only those to their left**, as the crate's top-level modules do
  (`internals::module_order` holds both):

  ```text
  {debug_marker, render_owner_id, atlas_memory} → texel → resource → atlas → pipeline
    → {raster, backdrop} → frame → surface → wgpu_backend
  ```

  A type two layers share sits in the lower: `GpuCtx` and the pipeline recipe in `resource`, a
  target's `TargetSpec` and `TargetFormat` in `texel`, what a backdrop's composite binds in
  `pipeline`, and a layer hands a lower one what it reads, a view and a size, not its own type.
  Refused: one cycle through the submodules, which no part of `gpu` could be read or tested
  apart from.

## Shapes

- **A closed shape draws as a template the vertex stage builds**: a fill, a shaped image, a
  material, an app effect and a shadow alike. Per corner a ring, per edge a band and an interior,
  each with a closed form of the shape's distance, between two rounded outlines; a halo and a
  shadow draw the rim alone, so no fragment runs in the hole. As Skia's `FillRRectOp` and
  Graphite's `AnalyticRRectRenderStep`, whose stroke leaves the center collapsed
  ([source](https://skia.googlesource.com/skia/+/main/src/gpu/graphite/render/AnalyticRRectRenderStep.cpp)).
  The one-quad form stays as the reference the visual suite compares with. Refused: a grid of
  cells around a hole, which shades its corners' squares; arcs cut into chords, as Impeller cuts
  circles, which err by a tolerance that grows with the radius; MSAA, which changes every
  pipeline's antialiasing; mesh shaders, experimental in wgpu and on no GL device.
- **Every closed shape is one kind on the GPU**: a sharp convex polygon and a radius at each
  corner, worked out on the CPU, so the vertex stage takes one path. Refused: a kind tag the vertex
  stage branches on.
- **Write for both GPU families**: an Apple GPU charges a fragment for each varying it reads, so a
  fragment reads only its form's; a tiler such as V3D runs the vertex stage in binning and again
  per tile, so the template draws indexed and takes no trigonometry.
- **Coverage is geometry, paint a function the fragment calls.** A pipeline is one geometry and
  one paint, pinned per form, as Skia Graphite pairs a RenderStep with a paint key and WebRender a
  quad with a pattern. Refused: every paint behind one dynamic branch, whose registers VideoCore
  cannot afford; a pipeline per shape kind.
- **A large opaque fill draws its core with no blend, its rim after it** (`QuadDraw::Core`), in
  paint order, where the device drops hidden fragments (`HiddenFragments`): on Apple's GPUs alpha
  blending makes a fragment non-opaque, and what lies under an opaque one is rejected before it
  shades ([WWDC20 10632](https://developer.apple.com/videos/play/wwdc2020/10632/)). Only a large
  fill repays its two pipeline switches. A device that shades what is hidden draws the fill whole;
  the pixels are the same. Refused: the split on every device, which costs the others time; Skia
  Graphite's depth-ordered opaque pass, whose depth attachment, state and value an instance are left
  little to win (`docs/PERF.md`, Rejected).
- **Antialiasing is an interpolated distance**, or one `length` in a corner's ring. Refused:
  coverage as a vertex attribute, exact on straight edges only; MSAA.
- **Shared WGSL has one copy, under the `palantir_` prefix** the effect contract reserves.
  Refused: `naga_oil` and WESL, a dependency each for an include order a list of files states.
- **A draw call joins what it can**: a text run an edge cuts clips its glyphs on the CPU, so it
  batches with any other; a closing group's quads join one run per form, looking back past quads
  they do not overlap, as WebRender's `batch_lookback_count`. Fewer draws buy no frame time on any
  host measured (`docs/PERF.md`, Rejected, "Changes that only cut draws"), so nothing is added to
  cut them alone. Refused: sorting by pipeline with a depth buffer, as Graphite does; one pipeline
  for text and quads over a white texel, as egui and Dear ImGui draw, whose fragment would read the
  template's varyings and a page.
- **The composer hands the backend its draws in the order they paint**: a list of runs, each a span
  of one lane's rows under one scissor. The backend replays the list, cutting each scissor by the
  damage, and a backdrop's barrier is a run's index. As Zed's `Scene::batches` and WebRender's batch
  lists. Refused: a table for each lane anchored by group index, which the backend merged back into
  an order the composer had already decided.
- **The main pass's families share one pipeline layout and one index buffer**; a family that reads
  no page binds the atlas group all the same. wgpu-core tells layouts apart by identity and clears
  the immediates at a change (`change_pipeline_layout`), so each switch would push the viewport
  again. Refused: a layout a shape, as a fill and a text run, the commonest switch, would still
  change layout. Cost: a fill after an image or an effect, whose group takes the slot, binds the
  atlas group again.
- **A run carries the scissor its draws need, and a clip closes no group**: a draw takes its clip's
  scissor only where the clip cuts it, as Skia's Ganesh (`GrClip::IsInsideClip`). Each run holds the
  bounds of what it paints, so a damage walk skips a run it misses. That walk is why it stays, as
  the draws it saves buy no frame time (`docs/PERF.md`, "Fewer draws buy no frame time on any
  host"). Refused: a scissor a group, as one cut draw still closes every lane; a rect clip in each
  instance's chain (Rounded clip); a text batch with no scissor, which a partial frame drew at every
  damage rect.

## Rounded clip

- **A rounded clip is a coverage term each draw multiplies in**, the rounded rect's edge
  coverage, so a child that fills its clip draws its parent's edge antialiased; the scissor keeps
  the rect part. As Chromium's fast rounded corners
  ([`effect_node.h`](https://chromium.googlesource.com/chromium/src/+/HEAD/cc/trees/effect_node.h))
  and Skia's analytic clip
  ([Graphite `ClipStack.h`](https://skia.googlesource.com/skia/+/main/src/gpu/graphite/ClipStack.h)).
  Refused: geometry cut to the clip, which cannot cut an arc antialiased; a mask texture or an offscreen
  layer, a pass and a texture a clip. Cost: where two draws cross one edge pixel, the lower shows
  through by `c(1 − c)`, as in Skia and Chromium.
- **An instance names its chain of clips**, and nested clips multiply. Refused: the clip inline
  in each instance, as GPUI's `content_mask`; a chain per draw call, a batch per clip; a rect clip
  in the chain, whose code costs every frame more than the draws it saves.
- **A clip that cannot cut a draw leaves its chain**, tested on the CPU, as Skia's `ClipStack`
  drops an element another contains; an occluder covers only where its clip covers whole.
- **Damage compares the clip that cuts**: the whole mask, past the clips around it, and the inner
  corners, both from the one place the encoder takes them. Refused: the mask cut by its ancestors,
  which hides an arc that moves inside them; the corners alone, as a padding moves the mask at equal
  radii; the node's own hash, which repaints a subtree for a change that cuts nothing.
- **A frame with no rounded clip binds pipelines with the clip compiled out**, as its code costs
  a frame even unrun. Refused: one pipeline that branches on the chain.
- **The frame group is bind group 0**, the one that changes least, bound once a pass, as wgpu
  rebinds from the first slot whose layout differs. Refused: a fifth bind group, past
  `downlevel_defaults`'s four.
- **An effect takes the clip outside the app's code.**

## Pipelines

- **A frame builds the pipelines it draws, and the host's worker the rest** (`AheadBuilds`): the
  first window waits for what its first frame draws alone, and no frame shows late. After a frame
  the worker takes what a new format, a load or a theme left, the commonest first. Refused: all of
  the common set before the first window, ten times the wait on a single-board computer with no
  driver cache (`docs/research/2026-12-29-pipeline-builds.md`); nothing built ahead, so the first
  menu always waits; a pipeline that draws alike until the exact one is built, as Godot's
  ubershaders, where every pipeline is already the only one of its draw. Cost: until the worker is
  through, a frame that draws something new waits for it.
- **A pipeline's place is a cell a frame or the worker fills, whichever comes first** (`BuildCell`),
  std's [`OnceLock`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html), which runs one build
  and has the others wait for it. A queued job holds its cell weakly, so a reload or a lost device
  cancels what it drops.
- **A host with no worker builds the common set up front**: every headless one, so a test, a shot or
  a bench meets no build in the frames it reads, and any on OpenGL, whose one context a build holds
  from the frame.

## Atlases

Facts and sources: `docs/research/2026-11-12-atlas-pools.md` and
`docs/research/2026-11-12-atlas-pool-measurements.md`.

- **One pool a device owns every atlas byte, through three allocators by item shape** (`gpu::atlas`):
  packed pages for small 2D items, scratch textures for large ones, a row table for gradient rows;
  one budget a format, one decay, one commit, as WebRender's `ResourceCache` owns its texture
  cache, GPU cache and render-target pool. Refused: one allocator for every shape, which packs
  window-sized results into pages or splits gradient reads across them; an allocator a tenant,
  which doubled the headroom and the code.
- **A list a texel format, shared by every tenant of it**, as WebRender's `SharedTextures` and Zed's
  atlas keep a list a format. The rasters and the shadows read the mask and color pages through one
  bind group, so a switch between a text run and a shadow binds nothing. Tenants compete for idle
  items alone, as nothing a frame just drew is evicted while a list can grow. Refused: a budget a
  tenant, which costs each tenant its own headroom.
- **An allocation is a handle; a move rewrites its placement and nothing else.** Every tenant reads
  its placement at the lookup that draws it, so a drain needs no tenant's help; only an eviction
  moves a handle's generation. An eviction hands back the tag the tenant allocated the item under,
  as WebRender's `CacheEntry::user_data`, so no tenant keeps a map from handle to entry.
- **A list binds up to four pages together, the page in the instance**, as Skia's
  `kMaxMultitexturePages`, so a draw never splits by page; a closed page binds a 1 × 1 stand-in.
  The first page doubles from its first edge to the page edge; past it the list adds pages.
  Refused: a texture array, which gains no layer without copying every layer; binding arrays,
  native only; fixed pages from the start, which charge a light app a whole page.
- **One pipeline reads any of a list's pages, whichever are open**: the shader picks among the four
  by a chain of branches on the page the instance names, so a page that opens or closes builds
  nothing. With no driver cache such a build held one frame for seconds on a single-board computer
  (`docs/research/2026-12-29-pipeline-builds.md`). Refused: a pipeline for each set of open pages,
  as Skia keys its text program (`GrBitmapTextGeoProc`), which builds at the frame that opens a
  page; that beside this one, drawn until it is built, as
  [Godot](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)
  and Dolphin's [hybrid mode](https://github.com/dolphin-emu/dolphin/pull/5702) do, for up to 15
  sets of builds; a draw a page, which splits a run of glyphs on two pages at each change. Cost:
  about 1 % of a whole repaint, as V3D compiles the four arms in full.
- **Color pages store `Rgba8Unorm` and the raster shader decodes sRGB**, so a move copies their
  bytes exactly on every backend, as WebRender keeps color as plain RGBA. Refused: sRGB pages,
  which GL and WebGL give no linear view of. Cost: a color pixel may move by one step.
- **Shadow cutout tables are R8 in the mask pages**, as Skia keeps its blur profiles `kAlpha_8`: a
  quarter of `R32Float`'s memory, and a format every backend renders, so no device falls back to
  shading. Cost: a table texel errs half an 8-bit step more, which the bake's test bounds.
- **An item past half a page takes a scratch texture of its own**, on Skia's `GetApproxSize` ladder,
  reused within twice its area as Chromium's `ResourcePool` and expired once idle; so does a
  backdrop result that full pages refuse. Only per-draw tenants take one. Refused: exact sizes,
  which make a texture each frame of a growing animation; a hard cap that refuses an item, which
  would leave a backdrop the frame draws blank.
- **A glyph larger than a page draws nothing**, and it is refused before its pixels are filled.
  Refused: a scratch texture, as only a tenant that draws an item on its own takes one, and a run of
  glyphs is one draw; a smaller raster magnified, as an icon's, for a size no app was found to
  reach.
- **A backdrop's composite binds the one texture its result lies in**, a page or a scratch texture,
  so a draw splits where that texture changes, as WebRender binds each batch's textures. Refused:
  the pages and a scratch texture in one group and a choice in the shader, which V3D compiled in
  full.
- **Gradient rows are a row table, not atlas items**, per-paint data every color pipeline reads
  branch-free through the frame group, as WebRender keeps gradient stops in its GPU cache. The pool
  owns the table, and its rows age with the lists' items, by the same clock and grace; a row keeps
  its id while it lives. Refused: an epoch a flush ends, which two windows end twice a round, so
  each evicted the rows the other draws; a halving that renumbers every live row and bakes them all
  in one frame; a CPU mirror of the texture.
- **Eviction is a clock with a one-frame grace and pins.** Nothing drawn this display frame or the
  last goes, WebRender's least age at full pressure, and a pin keeps an item from every eviction.
  Under the soft budget a list grows; over it, it evicts; with nothing evictable it grows to four
  pages.
  - At four full pages the grace ends: an item this frame did not draw goes, as the other choice is
    a hole in it, as Skia at its last page
    ([`GrDrawOpAtlas`](https://github.com/google/skia/blob/main/src/gpu/ganesh/GrDrawOpAtlas.cpp)).
    So a refusal means this frame draws more than four pages hold.
  - An item whose height no shelf serves takes adjacent idle shelves, so idle rows between drawn
    ones are room. Refused: compaction for it, which moves live items in one frame; a repaint after
    a refusal, which shows a frame with holes first and never ends on a set that does not fit.
- **Decay is WebRender's: age out, then drain, then free, once a display frame**, the GPU's moves
  first in the next commit. The age shortens with the list's pressure (`should_continue_evicting`),
  and evictions and moved texels are bounded a frame, shared by the lists round robin.
  - Nothing ages under the budget on one page. Refused: a grown page aged under the budget, which
    evicts every glyph of a zoom just before its scale comes back.
  - Of several pages, the emptiest drains into the others. One page a far smaller one would hold
    drains into that one, and one that holds nothing closes, so a list keeps no page for good.
  - One page drains at a time, and none starts while moves wait for the commit, so no page closes
    under a move. A page whose drain found no room is passed until its contents change. Refused:
    until the free texels it counted change, by which two pages trade an item for ever.
  - Refused: Skia's compaction by eviction, which rasterizes a page's visible items again in one
    frame; a repack in one frame, which moves the whole live set at once.
- **Moves go by one instanced draw a destination page, or by copy commands where a pass moves its
  whole target** (`MoveBudget::of`, from `PassTraffic`), WebRender's two routes. Where a pass moves
  only what it draws, a draw wins or ties at every count measured. Where it moves the whole target,
  a draw loads and stores the whole page, so copies win for the few moves a frame takes
  (`docs/research/2026-11-12-atlas-pool-measurements.md`).
- **A tenant's draw into a page goes through a staging target where a pass moves its whole target**
  (`StagingTarget`), the moves' split for the tenants' writes; elsewhere it draws onto the page.
  Refused: a render area limited to the written texels, which wgpu does not expose; the cutout
  tables baked on the CPU, as Skia builds its blur profiles, which keeps a second form of
  `corner_cutout` and leaves the backdrop results; a compute pass storing the texels, storage on
  every page and a second form of each pass.
- **The system's memory warnings purge the pool on every platform**, between frames: everything goes
  that no one pins and the last frame did not draw, idle staging and stale backbuffers too, and the
  pages drain and shrink with no budget, committed at once, so the memory returns with no frame to
  wait for. A stutter is traded for the process not being killed, as Chromium's memory-pressure
  listeners and GLib's `GMemoryMonitor` advise. A watch a platform, no crate past the platform's.
- **Reclaim otherwise runs on painted frames only**, as WebRender and Flutter's raster cache
  reclaim; an idle app never wakes for housekeeping. Refused: a maintenance wake, a new wake kind
  in every host. Cost: an app idle after a glass closes keeps its pages until its next frame.

## GPU memory

- **Scratch decays.** Per-frame GPU scratch grows to a frame's need and steps down to the peak of
  a window of frames; a cache shrinks to its budget once its live set fits. Refused: a high-water
  mark for the window's life, which one 4K glass material holds for good; an image streamed in
  bands through one buffer, a GPU wait per band to bound a peak that lasts one submit.
- **Upload staging is a pool of our own that decays as scratch does** (`UploadStaging`): it grows at
  once, and steps down one chunk a submit, never one in use, so no frame waits or frees a burst
  whole. Three chunks stay: one a frame fills, one the GPU reads and one whose map has yet to land.
  Facts and what others do: `docs/research/2026-12-24-upload-staging.md`. Refused:
  `wgpu::util::StagingBelt`, which keeps every chunk; a trim added to the wgpu fork, as a published
  crate builds on upstream; Impeller's trim to each frame's use, which makes a chunk again wherever
  two frames differ.
- **A buffer write past a chunk goes chunk by chunk** (`GpuCtx::write`), so a large instance stream
  takes the kept chunks each frame. A buffer of its own, made again each frame, is left to rows a
  texture copy reads whole.
- **What was written to an image is submitted by the next display frame**, ahead of the bands that
  frame writes, which go with its own submit: wgpu holds a write's staging until the queue's next
  submit ([`write_buffer`](https://docs.rs/wgpu/latest/wgpu/struct.Queue.html#method.write_buffer)),
  and a frame that changes nothing on screen has none, so a video updated out of sight would keep
  every frame of it. Refused: a submit inside each write.
- **A large image uploads over several frames where the app asks**, `Assets::stream_image` beside
  `Assets::load_image`: a bounded number of bytes a display frame over every window and image, and
  nothing drawn from it until the last band, as Unity's async upload pipeline bounds a frame's
  uploads
  ([settings](https://docs.unity3d.com/ScriptReference/QualitySettings-asyncUploadTimeSlice.html)).
  Its texture is a render target too, as wgpu then clears it faster before the first partial write
  (`docs/research/2026-12-25-image-bands.md`). Refused: every image streamed, as a small one would
  flash in a frame late; a buffer of the whole image copied at its end, which moves the cost to the
  last frame; a part of an image painted as it lands; a thread that writes the queue, whose copies
  the next submit waits for.
- **A streamed image's pixels are freed on the frame its stream ends**, which can be one late frame
  for a large image, once, as it appears (`docs/research/2027-01-02-image-free.md`). Refused: the
  host's worker frees them, which takes a handle to it in the image store and the host's constructor,
  as an app drops images between frames too: more wiring than one late frame is worth.
- **A read-back is one buffer, and the device takes the adapter's largest buffer size.** One past
  the limit panics with its size, as the caller chose it. Refused: bands across several buffers, a
  map state each on every capture for a rare target; a `ScreenshotError` for it, a public case for a
  sizing mistake.
- **A copy between a buffer and a texture packs its rows where the device takes
  `UNRESTRICTED_BYTES_PER_ROW`** (`CopyPitch`): a 24-texel mask row stages 24 bytes, not 256
  (`docs/research/2026-12-05-packed-row-copies.md`). A device without it copies at WebGPU's 256-byte
  pitch. Refused: that pitch on every device, one route whose padding every glyph upload pays.

## Swapchain

Facts and sources: `docs/research/2026-10-29-swapchain.md`.

- **No frame reads the last frame from the swapchain**, as wgpu hands each image out
  uninitialized: a frame that keeps pixels paints through the backbuffer.
- **Never sample a swapchain image**, as Metal and GL offer no `TEXTURE_BINDING`.
- **Ask only for usages the surface offers**; a path that needs an optional one checks it.
- **Nothing is keyed by an acquired image**, as wgpu does not stop a stale view after a
  reconfigure.
- **`configure` runs only on a change**, as it waits for the device to idle.
- **A configure the platform refuses loses the surface, not the app.** It answers through an error
  scope alone ([`push_error_scope`](https://docs.rs/wgpu/latest/wgpu/struct.Device.html#method.push_error_scope)),
  as `configure` has no result of its own (`Gpu::refusal_of`). Refused: an uncaptured-error handler
  that lets validation errors pass, which hides a caller's bug.
- **A present names the pixels its frame changed** (`PresentDamage`), as GTK hands Vulkan and EGL
  the region it painted; Mesa passes it on to the compositor, and Metal ignores it. It spares a
  compositor much of its GPU time under a small change
  (`docs/research/2026-12-05-present-damage.md`). Cost: wgpu copies the rects into a `Vec` each
  partial present.

## Device loss

Facts and sources: `docs/research/2026-10-30-device-loss.md`.

- **Recover, do not panic**: a loss opens a new device and rebuilds every GPU object; the UI state
  stays. Refused: a panic, which a TDR turns into a crash (MDN `GPUDevice.lost`, Zed PR #50898).
- **A recovery runs the first attach again** through the calls startup makes, and device-bound
  state is made again by its constructors. Refused: a recovery path of its own, or a `reset` on
  each type, which drift (Zed PR #54349).
- **A minute takes at most three new devices** (`RecoveryBackoff`), each counted as it is attached:
  a frame that hangs the GPU is painted again on each, and Windows crashes the computer past 5 resets
  in 60 s
  ([TDR registry keys](https://learn.microsoft.com/windows-hardware/drivers/display/tdr-registry-keys)).
  Refused: a device counted as held after some frames, as the frame that hangs may be any.
- **A recovery takes a CPU device only on the attempt that ends its 5 s wait** (`DeviceFloor`), as
  Chromium leaves the GPU only after repeated crashes, "usually 3 crashes in a short timeframe"
  ([GPU process fallback](https://chromium.googlesource.com/chromium/src/+/main/content/browser/gpu/fallback.md)).
  Cost: a machine whose GPU is gone shows still windows that long. Refused: the first device found,
  which can leave the session on the CPU after one search while the driver resets.
- **The host draws the frame that recovers**, with no wait for winit's redraw, which on Wayland
  comes only after a commit that a lost device never makes. Refused: `request_redraw` alone, with
  which the window stays still for good.
- **An app on AMD's OpenGL driver for Windows ends with an error after a GPU reset**, once its 5 s
  wait is over: the driver gives the process no working context again, and a new process gets one.
  Refused: a restart of the app by the host, which loses its state unasked.
- **The app uploads an image again** when `ImageHandle::state()` is `Lost`, one check for every
  window. The state tells that one from an image still streaming and from one the new device is too
  small for, which no upload brings back. Refused: a CPU copy of every image, which doubles the RAM
  of large images; a per-window signal, answered twice for one image.
- **An image streamed in keeps its texels until its last band lands** (`Assets::stream_image`), and
  starts again on the next device: they are its upload, not a copy kept beside it.
- **`GpuPaint::init` runs again**, and each view starts anew. Refused: a `device_lost` hook, as Rust
  drops the old handles.
- **`Gpu` owns the device's health.** Refused: callbacks set in each host; polling on the frame
  path. Cost: a loss in a blocking wait ends the process, as in Zed.
- **The texture limit is shared state**, as a new adapter's can be smaller. A window's surface
  keeps the size the host wants beside the size the device backs, so a larger adapter gives the
  window its size back.
- **Tests lose a real device** through `Gpu::lose`, as wgpu's tests do, and agents through
  `AgentWindow::lose_device`. By hand, `cat /sys/kernel/debug/dri/0/amdgpu_gpu_recover` as root
  resets the GPU for every app.
- **A harness's owner replaces its device**, as it handed the harness the first.
