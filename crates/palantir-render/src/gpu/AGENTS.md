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
  shades ([WWDC20 10632](https://developer.apple.com/videos/play/wwdc2020/10632/)). Only from 65536
  px², as each costs two pipeline switches. A device that shades what is hidden draws the fill
  whole, as the added draws cost an AMD iGPU 2 to 3 % of a whole repaint; the pixels are the same,
  and the fact is one condition of the one path. Refused: the split on every device, for that cost;
  a run's cores grouped into one draw, which gains Apple's GPU no more and costs AMD's the same;
  Skia Graphite's depth-ordered opaque pass, whose depth attachment, depth state in every pipeline
  and depth value an instance are left little to win (`docs/PERF.md`, Rejected).
- **Antialiasing is an interpolated distance**, or one `length` in a corner's ring. Refused:
  coverage as a vertex attribute, exact on straight edges only; MSAA.
- **Shared WGSL has one copy, under the `palantir_` prefix** the effect contract reserves.
  Refused: `naga_oil` and WESL, a dependency each for an include order a list of files states.
- **A draw call joins what it can**: a text run an edge cuts clips its glyphs on the CPU, so it
  batches with any other, and one the composer saw whole skips that pass; a closing group's quads
  join one run per form, looking back past quads they do not overlap, as WebRender's
  `batch_lookback_count`. Refused: sorting by pipeline with a depth buffer, as Graphite does, a
  depth attachment in every pipeline for a small ceiling; one pipeline for text and quads over a
  white texel, as egui and Dear ImGui draw, whose fragment would read the template's varyings and
  a page, which an Apple GPU pays for a varying and V3D compiles from 196 to 943 instructions, to
  save one draw a group; solid boxes as raster quads, as only a sharp, solid, pixel-aligned box
  fits one; a draw's layer, one raster stream for glyphs and icons, one ordered lane for every
  family and clip distances, which cut draws alone, as fewer draws buy no frame time on any host
  measured (`docs/PERF.md`, Rejected, "Changes that only cut draws").
- **The composer hands the backend its draws in the order they paint**: a list of runs, each a
  span of one lane's rows under one scissor, which a group appends as it closes, its quads, the
  text batches that end in it and its tiers in turn, and a text batch that outlives its last group
  as it closes; the backend replays the list, cutting each scissor by the damage, and a backdrop's
  barrier is a run's index. As Zed's `Scene::batches` and WebRender's batch lists hand their
  renderers batches in order. Refused: groups, text batches and tier batches in three tables
  anchored by group index, which the schedule merged back into one order by a cursor each, an
  order the composer had already decided.
- **The main pass's families share one pipeline layout and one index buffer**: fills, shadows,
  rasters, meshes and curves build over the frame group and the atlas group, and a family that
  reads no page binds the atlas group all the same, which the recorder elides while it is bound;
  the quads, the images and the effects draw through one template index buffer. wgpu-core tells
  layouts apart by identity and clears the immediates at a change (`change_pipeline_layout`), so
  each switch among five layouts pushed the viewport again, and the recorder rebound the index
  buffer at each switch among three of the same bytes. Refused: a layout a shape, two in all, as
  a fill and a text run, the commonest switch, would still change layout. Cost: a fill after an
  image or an effect, whose group takes the slot, binds the atlas group again.
- **A run carries the scissor its draws need, and a clip closes no group**: a draw takes its
  clip's scissor only where the clip cuts it, as Skia's Ganesh sets one only for a draw its clip
  does not hold (`GrClip::IsInsideClip`). A quad joins a run of its form under its clip, or, where
  its clip cuts no quad of the group, any run whose scissor holds what it shades, so a field's
  quads join the runs around it and a scroll's stay together under its edge; a tier draw joins its
  open run while that run's scissor cuts it as its own clip does; a text batch keeps its bounds as
  its scissor, as a turned run clips to them; an occluder covers what its clip shows. Each run
  holds the bounds of what it paints, so a damage walk skips a run it misses and keeps a scissor
  that holds the run. Refused: a scissor a group, narrowed as its draws need, as one cut draw
  still closes every lane; a rect clip in each instance's chain (Rounded clip); cut boxes clipped
  on the CPU, as a glyph is, exact for a sharp, solid, unturned box alone; a text batch with no
  scissor, which a partial frame drew at every damage rect. Kept though the draws it saves buy no
  frame time on any host measured, and the composer pays 1 to 5 % of a CPU frame, as its groups
  span every clip (`docs/PERF.md`, "Fewer draws buy no frame time on any host"): a run's own
  scissor and bounds are what a partial frame's damage walk skips by, and only a group a clip
  would take the composer's cost back.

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
  the worker takes what a new format left: what most apps draw, the general shadow, the slowest by
  far, last of it, then the rare ones. The effects and the blur's passes still build in the frame
  that first wants them. Refused: all of the common set before the first window, whose first frame
  then took 21 s in place of 2.3 on a single-board computer with no driver cache
  (`docs/research/2026-12-29-pipeline-builds.md`); each at the first frame that draws it, with
  nothing built ahead, so the first menu always waits; a pipeline that draws alike until the exact
  one is built, as Godot's ubershaders, where every pipeline is already the only one of its draw.
  Cost: until the worker is through, once a driver's cache, a frame that draws something new waits
  for it; what an app never draws is built for nothing.
- **A pipeline's place is a cell a frame or the worker fills, whichever comes first** (`BuildCell`),
  std's [`OnceLock`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html), which runs one build
  and has the others wait for it. A queued job holds its cell weakly, so a lost device cancels what
  it drops.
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
- **A list a texel format, shared by every tenant of it**: R8 holds glyph and icon masks and the
  shadow cutout tables, RGBA8 color glyphs and icons, RGBA16F small backdrop results, as
  WebRender's `SharedTextures` and Zed's atlas keep a list a format. Glyphs and icons share their
  lists, as Zed keeps glyphs and SVG icons in one `Monochrome` list, and the rasters and the
  shadows read the mask and color pages through one bind group at one slot, so a switch between
  a text run and a shadow binds nothing; nothing a
  frame drew this frame or the last is evicted while a list can grow, so they compete for idle
  items alone. Refused: a budget a tenant, which kept a color-icon-heavy frame from evicting
  glyphs at the cost of each tenant's own headroom.
- **An allocation is a handle; a move rewrites its placement and nothing else.** Every tenant
  reads its placement at the lookup that draws it, so a drain needs no tenant's help; only an
  eviction moves a handle's generation. Every tenant drops what the pool evicted at the end of the
  submit and after a purge, as a window decides what its backdrops hold before its next submit.
  An item carries a tag its tenant allocates it under, the slot of the tenant's entry for it, and
  an eviction hands the tag back, as WebRender's `CacheEntry::user_data`, so no tenant keeps a map
  from handle to entry; the tenant drops the entry where its slot still holds the evicted handle.
- **A list binds up to four pages together, the page in the instance**, as Skia's
  `kMaxMultitexturePages`, so a draw never splits by page; a closed page binds a 1 × 1 stand-in.
  The first page doubles from its first edge to the page edge; past it the list adds pages.
  Refused: a texture array, which gains no layer without copying every layer; binding arrays,
  native only; fixed pages from the start, which charge a light app a whole page.
- **One pipeline reads any of a list's pages, whichever are open**: the shader picks among the four
  by a chain of branches on the page the instance names, so a page that opens or closes builds
  nothing. With no driver cache, a shadow built again for a new set of pages held one frame for up
  to 9 s on a single-board computer (`docs/research/2026-12-29-pipeline-builds.md`).
  Refused: a pipeline for each set of open pages, which loads one open page with no branch, as Skia
  keys its text program on the atlas's active pages (`GrBitmapTextGeoProc`'s `numTextureSamplers`),
  and builds at the frame that opens a page; that beside this one, drawn until it is built, as
  [Godot](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)
  and Dolphin's [hybrid mode](https://github.com/dolphin-emu/dolphin/pull/5702) do, for up to 15
  sets of builds; one more for a single open page; a `switch` over the four; a draw a page, which
  splits a run of glyphs on two pages into a draw at each change. Cost: V3D compiles the four arms
  in full, the raster fragment 196 → 943 instructions at half the threads, so the board's whole
  repaints take 1.1 to 1.3 % longer with one page open too, and a laptop's about 1 % at most.
- **Color pages store `Rgba8Unorm` and the raster shader decodes sRGB**, so a move copies their
  bytes exactly on every backend, as WebRender keeps color as plain RGBA. Refused: sRGB pages,
  which GL and WebGL give no linear view of. Cost: a color pixel may move by one step.
- **Shadow cutout tables are R8 in the mask pages**, as Skia keeps its blur profiles `kAlpha_8`: a
  quarter of `R32Float`'s memory, and a format every backend renders, so no device falls back to
  shading. Cost: a table texel errs half an 8-bit step more, which the bake's test bounds.
- **An item past half a page takes a scratch texture of its own, on Skia's `GetApproxSize` ladder,
  reused within twice its area as Chromium's `ResourcePool`, expired after an expiry window, and so
  does a backdrop result that full pages refuse.** Only per-draw tenants take one. Its bound is the
  large items a window draws, past the list's soft budget, as each texture backs one drawn item and
  an idle one goes; the app's frame sets how many. Refused: exact sizes, which make a texture each
  frame of a growing animation; a hard cap that refuses an item, which would leave a backdrop the
  frame draws blank.
- **A glyph larger than a page draws nothing**, 2048 px an edge for a mask and 1024 for a color
  glyph, and it is refused before its pixels are filled: a mask of 8192² takes 320 MiB of scratch
  that would then be dropped. Refused: a scratch texture, as only a tenant that draws an item on
  its own takes one, and a run of glyphs is one draw; a smaller raster magnified, as an icon past
  512 px, which makes the clip of a quad inexact, for a size no app was found to reach.
- **A backdrop's composite binds the one texture its result lies in**, a page or a scratch
  texture, so a draw splits where that texture changes, as WebRender binds each batch's
  textures: the composite reads one texture, as before the pool. Refused: the pages and a scratch
  texture in one group and a choice among five in the shader, the B-spline five times, which V3D
  compiled in full (619 → 1340 instructions, the board's `modal/scrolling` +6.9 %).
- **Gradient rows are a row table, not atlas items**, per-paint data every color pipeline reads
  branch-free through the frame group, as WebRender keeps gradient stops in its GPU cache. The
  pool owns the table, made and lost with it; a build registers on the display frame its submit
  belongs to, and the rows age as the lists' items do, with the clock and the one-frame grace:
  under the soft rows the table doubles, over them a ramp takes the row of one no frame drew in
  the grace, and with none it doubles to its ceiling, past which a ramp takes the magenta row 0.
  The table starts at 16 rows. A row keeps its id while it lives; above the soft rows the decay,
  once a display frame with the lists', takes rows idle past an expiry window, the last row moving
  into each place and baked again there, at most 32 moves a frame as the lists' age-out, and with
  a quarter or less held drops the capacity to the smallest rung that holds twice the rows, which
  keep their ids, so the texture copies them. A host with no device counts a display frame a
  compose. Refused: an epoch a flush ends, which two windows end twice a round, so each evicted
  the rows the other draws, and which a host that never flushes never ends; a halving that
  renumbered every live row and baked them all in one frame; 256 first rows, 512 KiB for an app
  with one gradient; a CPU mirror of the texture, 2 KiB a row, kept only to fill a run's gaps,
  which a bake from the ramp fills with the same bytes, and a staging copy of each flush, which a
  bake into the belt row by row spares.
- **Eviction is a clock with a one-frame grace and pins.** Nothing drawn this display frame or the
  last goes, which keeps a working set a little past budget from evicting what the next frame
  draws again, WebRender's least age at full pressure; a pin, a cutout table a plan holds, keeps
  an item from every eviction. Under the soft budget a list grows; over it, it evicts; with nothing
  evictable it grows to four pages. At four full pages the grace ends: an item this frame did not
  draw goes, as the other choice is a hole in it, as Skia at its last page evicts the plot drawn
  longest ago whose draws are flushed
  ([`GrDrawOpAtlas`](https://github.com/google/skia/blob/main/src/gpu/ganesh/GrDrawOpAtlas.cpp)).
  So a refusal means this frame draws more than four pages hold. An item whose height no shelf
  serves takes the adjacent shelves that keep nothing and cost the fewest items, whose rows the
  packer joins, so idle rows between drawn ones are room: in a model of the packer under a zoom the
  peak fell from 12 and 16 MiB to 8, with no page opened past the budget. Refused: compaction for
  it, which moves live items in one frame. Refused: a repaint after a
  refusal, which shows a frame with holes first and never ends on a set that does not fit.
- **Decay is WebRender's: age out, then drain, then free, once a display frame** at the end of its
  first submit, the GPU's moves first in the next commit, ahead of every upload, bake and draw. The
  age shortens with the list's pressure as WebRender's `should_continue_evicting` table, at most 32
  evictions a frame below four times the budget; the pressure is the bytes the items fill, as
  WebRender's `bytes_allocated`, and nothing ages under the budget on one page, grown or not, as
  WebRender ages under its threshold only across several textures (refused: a grown page aged under
  the budget, which evicted every glyph of a 512-scale zoom just before its scale came back,
  `cache_churn` +40 to +83 %); of several pages, the emptiest whose items fit half the others' free
  texels drains into them (a page whose drain found no room is passed until an insert or a free
  changes the contents; refused: until the free texels it counted change, which another drain's
  moves do, so two pages traded an item for ever), until a frame has moved 512² texels as
  WebRender's compaction, whose last move may pass them, so an item of more still moves; the frame's
  budget goes to the lists round robin, a list later each frame, as WebRender's compaction takes one
  list a call. One page a smaller one holds twice over for an expiry window, an eighth full at most,
  drains into the smallest page that holds twice its items' texels and packs them, landing at half
  or under as a `Vec` halves; one that holds nothing closes, so a list once drawn holds no page for
  good (refused: a first page kept, 512 KiB of half-float an app that once showed a glass holds for
  its life). One page drains at a time, a source or a destination in one frame and never both, and
  no drain starts while moves wait for the commit, so no page closes under a move; the commit lands
  the moves in the order they were made, as a purge may land one where an item it evicted had just
  moved. Refused: Skia's compaction by eviction, which rasterizes a page's visible items again in
  one frame; a repack in one frame, which moves the whole live set at once.
- **Moves go by one instanced draw a destination page, or by copy commands where a pass moves its
  whole target** (`MoveBudget::of` and the GPU half's mover, from `PassTraffic`), WebRender's two
  routes. Where a pass moves only what it draws, a draw wins at every count measured: 16 glyphs
  107 µs against 222 on the handheld, 64 glyphs 0.89 ms against 1.34 on Windows' AMD iGPU, and
  ties at 16 and wins past 64 on the Apple laptop. Where
  it moves the whole target, a draw loads and stores the whole destination page, 2.2 to 5.1 ms on
  V3D at 2048², so copies win below about 64 there, and a frame takes 16 copies, about 0.7 ms at
  V3D's 43 µs a copy, where 64 took 2.4 ms. Both stop at 512² texels a frame.
- **A tenant's draw into a page goes through a staging target where a pass moves its whole
  target**: a cutout table's bake and a backdrop result's last pass draw into a small render
  target of their own, cleared, and a copy takes each rectangle onto its page (`StagingTarget`),
  the moves' split for the tenants' writes; elsewhere they draw onto the page. Refused: a render
  area limited to the written texels, as Vulkan's `renderArea` and Dawn's experimental
  `render-pass-render-area`, which wgpu does not expose; the cutout tables baked on the CPU, as
  Skia builds its blur profiles, which keeps a second form of `corner_cutout` beside the shader's
  and leaves the backdrop results; a compute pass storing the texels, storage on every page and a
  second form of each pass. Mali skips the tiles a pass draws nothing in, so the cost is V3D's
  and its like's. A result past half a page takes a scratch texture, never staged, so one write
  stages at most a quarter of a page. Cost: a round whose writes fill most of a page moves about
  what the page's pass would.
- **The system's memory warnings purge the pool on every platform**, between frames: everything no
  one pins and the last frame did not draw goes, scratch held or idle that frame did not draw
  goes, as one full-window glass holds tens of MiB, the blur's own textures and each staging target
  go, up to about 80 MB for a glass over 3840 × 2160, every gradient row that frame did not draw
  goes and the table compacts and shrinks, each upload chunk no submit holds goes, each window's
  canvases and a backbuffer a direct frame left stale go, a target's bytes each, and the pages
  drain and shrink with no budget, committed at once, round after round as each drain's moves land
  before the next is planned, after a commit of what waits, as a build whose submit was dropped may
  have opened a page with no texture yet, so the memory returns with no frame to wait for; a stutter
  traded for the process not being killed, as Chromium's memory-pressure listeners and GLib's
  `GMemoryMonitor` advice to free caches. A watch a platform, no crate past the platform's: macOS's
  libdispatch memory-pressure source, Linux's portal `MemoryMonitor`, Windows's
  `CreateMemoryResourceNotification`.
- **Reclaim otherwise runs on painted frames only**, as WebRender and Flutter's raster cache
  reclaim; an idle app never wakes for housekeeping. Refused: a maintenance wake, a new wake kind
  in every host. Cost: an app idle after a glass closes keeps its pages until its next frame.

## GPU memory

- **Scratch decays.** Per-frame GPU scratch grows to a frame's need and steps down to the peak of
  a window of frames; a cache shrinks to its budget once its live set fits. Refused: a high-water
  mark for the window's life, which one 4K glass material holds for good; an image streamed in
  bands through one buffer, a GPU wait per band to bound a peak that lasts one submit.
- **Upload staging is a pool of our own that decays as scratch does** (`UploadStaging`): it grows at
  once, and steps down to the most chunks a window of frames had out together, one chunk a submit
  and never one in use, so no frame waits or frees a burst whole. Three chunks stay, one a frame
  fills, one the GPU reads and one whose map has yet to land: 3 MiB for the backend's life, which
  spares an app that types a letter and then scrolls from making any. Facts and what others do:
  `docs/research/2026-12-24-upload-staging.md`. Refused: `wgpu::util::StagingBelt`, which keeps
  every chunk, and whose `discard_free_chunks` frees nothing here; a trim added to the wgpu fork,
  as a published crate builds on upstream; a new belt after a burst, which throws away the chunks
  every frame uses; Impeller's trim to each frame's use, which makes a chunk again wherever two
  frames differ; smaller chunks, which leave more uploads to a buffer of their own.
- **A buffer write past a chunk goes chunk by chunk** (`GpuCtx::write`), so an instance stream over
  1 MiB takes the kept chunks each frame. A buffer of its own is left to rows a texture copy reads
  whole. Refused: that buffer for every upload past a chunk, made again each frame: 3 MiB took
  277 µs against 44 (an Apple laptop, Metal).
- **What was written to an image is submitted by the next display frame**, ahead of the bands that
  frame writes, which go with its own submit: wgpu holds a write's staging until the queue's next
  submit ([`write_buffer`](https://docs.rs/wgpu/latest/wgpu/struct.Queue.html#method.write_buffer)),
  and a frame that changes nothing on screen has none, so a video updated out of sight would keep
  every frame of it. Refused: a submit inside each write.
- **A large image uploads over several frames where the app asks**, `Assets::stream_image` beside
  `Assets::load_image`: at most 8 MiB a display frame over every window and every image that
  streams, so no frame copies a photograph's 100 MiB, and nothing drawn from it until the last
  band. An image's first band costs more, as wgpu clears a texture whole before its first partial
  write, by a pass where it is a render target and by copies of zeros where it is not
  ([`clear.rs`](https://docs.rs/crate/wgpu-core/31.0.1/source/src/command/clear.rs)), so the
  texture of an image that streams is a render target too
  (`docs/research/2026-12-25-image-bands.md`). As Unity's async upload
  pipeline bounds what a frame uploads
  ([settings](https://docs.unity3d.com/ScriptReference/QualitySettings-asyncUploadTimeSlice.html)).
  Refused: every image streamed, as a small one would flash in a frame late; a buffer of the whole
  image copied at its end, which moves the cost to the last frame; a part of an image
  painted as it lands; a thread that writes the queue, whose copies the next submit waits for.
- **A read-back is one buffer, and the device takes the adapter's largest buffer size**, as the
  baseline's 256 MiB end at 64 Mpx of 4-byte texels. One past the limit panics with its size, as
  the caller chose it. Refused: bands across several buffers, a map state each on every capture
  for a target only a device the caller made at low limits, or a 16384² half-float one, needs; a
  `ScreenshotError` for it, a public case for a sizing mistake.
- **A copy between a buffer and a texture packs its rows where the device takes
  `UNRESTRICTED_BYTES_PER_ROW`** (`CopyPitch`), which wgpu reports on Vulkan, Metal and GL: a
  24-texel mask row stages 24 bytes, not 256, and 64 masks of 128² fit the belt's 1 MiB chunk
  where the 256-byte pitch took 2 MiB and a buffer of their own each frame, 491 µs against 297 on
  the Apple laptop; `cache_churn` −2 to −6 % there
  (`docs/research/2026-12-05-packed-row-copies.md`). A device without it copies at WebGPU's
  256-byte pitch. Refused: that pitch on every device, one route whose padding every glyph upload
  pays.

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
- **A present names the pixels its frame changed** (`PresentDamage`): a partial frame its repaint
  scissors, any other frame, or one whose debug overlay reaches past them, the whole target, as
  GTK hands Vulkan and EGL the region it painted; Mesa passes it on as a Wayland buffer damage or an
  X11 Present update area, and Metal ignores it. A line of text changing every frame kept
  an Intel laptop's GPU busy 55 % of the time under KWin, against 71 % with no hint
  (`docs/research/2026-12-05-present-damage.md`). Cost: wgpu copies the rects into a `Vec` each
  partial present. Refused: no hint, which makes a compositor take every pixel of every frame.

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
- **The app uploads an image again** when `ImageHandle::is_resident()` is false, one check for
  every window. Refused: a CPU copy of every image, which doubles the RAM of large images; a
  per-window signal, answered twice for one image.
- **An image streamed in keeps its texels until its last band lands** (`Assets::stream_image`), and
  starts again on the next device: they are its upload, not a copy kept beside it.
- **`GpuPaint::init` runs again.** Refused: a `device_lost` hook, as Rust drops the old handles.
- **`Gpu` owns the device's health.** Refused: callbacks set in each host; polling on the frame
  path. Cost: a loss in a blocking wait ends the process, as in Zed.
- **The texture limit is shared state**, as a new adapter's can be smaller. A window's surface
  keeps the size the host wants beside the size the device backs, so a larger adapter gives the
  window its size back.
- **Tests lose a real device** through `Gpu::lose`, as wgpu's tests do, and agents through
  `AgentWindow::lose_device`. By hand, `cat /sys/kernel/debug/dri/0/amdgpu_gpu_recover` as root
  resets the GPU for every app.
- **A harness's owner replaces its device**, as it handed the harness the first.
