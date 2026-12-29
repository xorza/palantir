# A background worker

One shader for every set of atlas pages, and one thread that does ahead of time what would
otherwise stall a frame: pipeline builds, an app's custom effects and the font scan. The decisions,
then the work in steps. Facts: `docs/research/2026-12-29-pipeline-builds.md`. The plan changes no
public name.

## Today

| work | where it runs | who waits |
| --- | --- | --- |
| the 20 or 22 pipelines most apps draw | a thread a core, at a format's start | the first window |
| pipelines over a new set of atlas pages | a thread a core, in the frame | that frame |
| the rarer ones: gradient triangles, images in a shape, turned text | the same | the first frame that draws one |
| an effect's shader module and pipelines, `prebuild` too | the same, the module on the frame's thread | the next frame |
| the backdrop blur's five | the same | the frame after a load or a theme wants a backdrop |
| the system's fonts | a thread of its own | the first window |
| an image's upload | the frame, 8 MiB at most, where the app streams it | nobody |
| a PNG's decode | the caller | the caller |
| an SVG's parse and raster | the caller; the frame that first draws a size | the same |

- **The stall is far worse than the 23 to 52 ms logged for a second page.** That frame draws no
  shadow. With no driver cache, a frame that opens a page with a shadow in view builds it again for
  the new set: 0.1 s on a laptop, 3 to 9 s on a single-board computer.
- **With no driver cache, the first window waits for all of the common pipelines**: 0.6 s on a
  laptop, about 14 on the board.
- **Building for more pages costs about the same**, and drawing through a shader for all four costs
  about 1 % at most on the laptop and about 3 on the board.

## Decisions

### Which work moves

- **Work moves where a frame can go on without it**: something else gives the same pixels, or
  nothing needs the result yet. A frame that needs a result now, with nothing equal to draw, waits
  for it, as *Nothing shows a frame late* asks. Refused: to skip the draw until its pipeline is
  ready, as Bevy does
  ([`get_render_pipeline`](https://docs.rs/bevy/latest/bevy/render/render_resource/struct.PipelineCache.html))
  and Unreal by default
  ([PSO precaching](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine)),
  which shows a window with no text.
- **One pipeline for a draw that reads pages, whichever are open (D1).** It picks among all four
  slots by a chain of branches on the page, the shader measured as *any*, and a closed page binds a
  stand-in, so no page that opens or closes builds anything, on OpenGL too and with no worker. The
  15 slot sets of a shadow and the 225 of a raster become one. Cost: about 3 % of a whole repaint
  on the board, about 1 % at most on the laptop, for apps with one page open too. Refused: a
  second pipeline for one open page, which saves those 3 % and needs the other built ahead; one a
  set, with the general one drawn until it is built, as Godot
  ([docs](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html))
  and Dolphin's hybrid mode
  ([pull request](https://github.com/dolphin-emu/dolphin/pull/5702)) do, for up to 15 sets of
  builds; a `switch`, which `gpu/AGENTS.md` refuses already; aging idle items sooner so a list
  stays on one page, as an app that fills the page still stalls.
- **The first window waits for the pipelines its first frame draws, and the worker builds the rest
  of the common set (D2).** With no driver cache a frame with no shadow skips at least two thirds of
  the build time on the board. Cost: until the worker is done, a frame that draws something new
  waits for its pipelines, where the launch took that time before. On a first launch that lasts
  about a second on the laptop and half a minute or more on the board, where a menu's shadow then
  takes 3 to 10 s. With a warm cache neither shows. Refused: the whole common set first, as today.
- **The worker also builds what no frame has asked for yet**: the rarer pipelines, and effects
  marked `prebuild` or named by a theme, each with its shader module, whose compile takes about as
  long as a pipeline's. It is a closed list, and what an app never draws costs one build each, once
  for a driver's cache.
- **SVG icons stay in the frame.** At the sizes icons have, a raster takes 0.01 to 0.4 ms, its
  device size is known only there, and late it would leave a hole. iced has an image worker and
  rasterizes SVGs in the frame too
  ([`vector.rs`](https://github.com/iced-rs/iced/blob/master/wgpu/src/image/vector.rs)). Cost: one
  drawn at 1024 px takes 3 to 4 ms of its first frame on a laptop.
- **Glyphs stay in the frame** for the same reasons. WebRender rasterizes them on a pool, and its
  frame waits for them
  ([`rasterizer.rs`](https://github.com/servo/webrender/blob/main/wr_glyph_rasterizer/src/rasterizer.rs)):
  that is work split over cores, not moved out of the frame.
- **`Assets::load_font` stays as it is.** Registering a font takes 13 µs. What costs is shaping the
  text on screen again, which reads the shaper that one thread owns.
- **The font scan becomes the worker's first job**, and the first window waits for it as now. The
  thread of its own goes. Refused: a window in the bundled font until the scan ends, whose text
  moves when it does.
- **Image uploads stay in the frame, in bands**: a write from another thread is still copied by
  the next submit (`crates/palantir-render/src/gpu/AGENTS.md`).

### The worker

- **One thread, `palantir-worker`, for the life of a winit host.** A frame that needs a value does
  not wait for the queue, so a second thread would only shorten the first launch, and take a core
  more from its frames. iced has one as well
  ([`cache.rs`](https://github.com/iced-rs/iced/blob/master/wgpu/src/image/cache.rs)); Bevy gives
  such work a quarter of the cores, four at most. Frames stay fast beside it: the slowest took 3 ms
  on the laptop, and 5.6 ms typing on the board.
- **Work a frame waits for is still split over all cores**, by `thread::map_each`. The two make
  different promises, as Bevy's pool for work "that may span across multiple frames"
  ([`AsyncComputeTaskPool`](https://docs.rs/bevy/latest/bevy/tasks/struct.AsyncComputeTaskPool.html))
  and its pool for work due in this frame.
- **The worker runs jobs and knows nothing of their results.**

  ```rust
  // palantir-core, common/worker.rs, under `parts`
  pub struct Worker {
      jobs: Option<SyncSender<Job>>,   // `None` only while it drops
      stop: Arc<AtomicBool>,           // the thread begins no job once it is set
      thread: Option<JoinHandle<()>>,
  }
  type Job = Box<dyn FnOnce() + Send>;

  impl Worker {
      pub fn new(name: &'static str) -> Self;
      /// Run `job` after those before it. A full queue drops it unrun.
      pub fn start(&self, job: impl FnOnce() + Send + 'static);
  }
  ```

  Refused: an enum of all jobs, as iced has, since core would have to name render's types; a
  `Future`, which needs an executor to poll it.
- **A pipeline's place is a cell that a frame or the worker fills, whichever comes first.**

  ```rust
  // palantir-render, gpu/pipeline/build_cell.rs
  pub(crate) struct BuildCell<T>(Arc<OnceLock<T>>);   // not `Clone`: a copy would be the same cell

  impl<T: Send + Sync + 'static> BuildCell<T> {
      fn get(&self) -> Option<&T>;
      fn get_or_build(&self, build: impl FnOnce() -> T) -> &T;
      fn build_ahead(&self, worker: &Worker, build: impl FnOnce() -> T + Send + 'static);
  }
  ```

  std's [`OnceLock`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html) already runs one
  build of several and has the others wait for it, so nothing here holds a state of its own. A
  frame collects the empty cells it needs and fills them side by side, as today: one the worker has
  not begun is built there, one it has begun is waited for. So a frame never waits behind another
  job. `ClipVariant` holds two cells in place of its two `Option`s. Its `NONE` and its `Clone` go,
  as a table filled by cloning would share one cell.
  Refused: a `Task<T>` to take, withdraw or wait for, a lock, a condition variable and four states
  written by hand; `LazyLock`, which holds a boxed build in every cell, also where no worker runs,
  and which a panic poisons.
- **The table owns its cells; a queued job holds a `Weak`.** Two threads can each fill a cell, so
  the job needs a handle, and one that does not keep the cell alive cancels by itself: once a
  reloaded effect or a lost device drops its cells, their jobs find none and build nothing.
- **The queue is std's `sync_channel` of 64, first in, first out.** A format has 30 jobs at most,
  the stock effects 8 and the blur 5. Past 64 a job is dropped, and a frame that needs the value
  builds it. A job whose cell a frame filled keeps its place until the worker passes it. Refused:
  priorities, as a frame does not wait for the queue.
- **A job that panics ends the thread, and is not swallowed**: a `start` that finds the thread gone
  panics, and the drop goes on with the job's panic unless one is under way. The cell stays
  empty, so a frame that needs it builds it and meets the same panic.
- **The winit runtime owns the worker and lends it once a frame**: `WinitRuntime::draw` calls
  `WgpuBackend::build_ahead(&mut self, worker: &Worker)` after the window's frame. The call queues
  what a new format, a load or a theme left to build, and returns at once on every other frame. So
  no signature between the runtime and the backend carries the worker, and the first window's own
  builds do not share the cores with it. Its drop sets `stop` and joins, so a quit waits for the
  job that runs: normally under 0.1 s, on the board's first launch up to 10. Refused: the worker
  passed down through the frame, by four callers that never use it; one the backend owns, which a
  lost device would end; a detached thread, which can still be inside the driver as the process
  unloads it.
- **A host with no worker builds the common set up front, as today**: every headless host, and any
  on OpenGL, where a build holds the one context a frame needs. `HostCore::new` takes an
  `AheadBuilds::{UpFront, OnWorker}`, kept in `BackendSpec` for a new device; the backend reads
  `OnWorker` as `UpFront` where `PipelineBuilds` is `InTurn`. So a test, a shot and
  `cargo frame-times` run as they do now and start no thread. Refused: a headless host that builds
  only what it draws, which moves builds into the frames a bench times.
- **Work a person waits to see does not queue here.** On the board's first launch it would wait half
  a minute behind the pipelines. The text editor's parses and searches (`rich-text-editor.md`,
  step 7) and a PNG's decode (D3) take a `Worker` of their own, under another name.
- **An app gets no access to the worker.** A long job of the app would hold up palantir's, and
  `Window::waker` serves an app's own thread already.
- **No PNG is decoded on a worker yet (D3).** A 4096² one takes 77 ms, and Qt
  ([`asynchronous`](https://doc.qt.io/qt-6/qml-qtquick-image.html)) and iced both offer it off the
  main thread. But the showcases decode PNGs only to compare shots, and Darkroom converts its
  images on a thread of its own, so nothing here would call it. It comes with its first caller,
  likely the Markdown viewer in `TODO.md`: `load_png(bytes) -> Result<ImageHandle, _>` reads the
  size from the header, so layout is right from the first frame; the decode runs on a worker, one
  at a time, and wakes the windows; then `stream_image` takes over. The image paints nothing until
  its last band, as one that streams does now, and the handle says when a decode failed.

### The font scan

- **`FontScan` stays, over the worker**: `FontScan::start(worker: &Worker, scope: FontScope)`
  queues the scan and holds the `Receiver` of a channel of one, and `join` receives the
  `FontSystem`, which has to move out. A scan that panicked drops its sender, so `join` panics
  rather than falls back to the bundled font. Refused: a `BuildCell`, which lends its value and
  does not give it away.

### Effects and the backdrop

- **A frame builds what its draws lack, wanted before or not.** Today a drawn effect that some use
  already wanted is taken as built, which a queued one is not. So `WgpuEffectStore::prepare` checks
  the cell of each drawn key, for the frame's format and clipping. What else is wanted stays in
  `pending`, which `build_ahead` queues, or `prepare` builds where there is no worker.
- **An effect's shader module is a cell too**, filled by whichever of its builds comes first. A job
  holds a copy of the effect's text.
- **The blur's five pipelines are five cells, and its shader module a sixth.** Its layouts and
  buffers are still made in the frame that first wants a backdrop. A frame that draws one fills all
  five. Refused: one cell for the whole blur, for which a frame and a quit would wait whole.

## Decided (2026-12-29)

| | question | decided |
| --- | --- | --- |
| D1 | which page pipelines there are | one, for any pages |
| D2 | what the first window waits for | what its first frame draws |
| D3 | a PNG decoded by the worker | not yet, with its first caller |

## Plan

Each step lands alone, with its tests, and passes the gate.

### 1. One page pipeline

It ends the stall of a page that opens or closes by itself.

1. `PageSlots`, `AtlasSlots`, `PageList::slots`, the two overrides and `palantir_reads_slot` go. The
   shader's chain tests the page alone. `FrameVariant` goes too, as only its `Clipping` is left, and
   `VariantTarget` holds a format and a `Clipping`. The tables of 15 and 225 become one entry.
2. Tests: over each of the 15 sets of open pages, an item on every page reads its own texels, for a
   shadow and a raster. The page list's tests ask which pages are open in place of `slots`.
3. `gpu/theming` gets an arm with a shadow in view.
4. Measure whole repaints on the board and the handheld, before and after.

### 2. The worker

1. `common::worker`, and the font scan on it. `WinitRuntime` makes the worker before the scan.
2. Tests: jobs run in order; the 65th waiting job never runs; a drop runs no waiting job and joins;
   after a job's panic, a `start` that finds the thread gone panics, and so does the drop.

### 3. Cells

No change in behavior.

1. `BuildCell`, and `ClipVariant`, the effects' modules and the blur over it.
2. Tests: a cell filled from two threads at once builds once; a job whose cell is gone builds
   nothing.

### 4. Pipelines ahead

1. `AheadBuilds` and `build_ahead`. A job holds clones of the shader and the layout, which are wgpu
   handles.
2. A format's first frame builds what it draws; then the worker builds the rest of the common set,
   the general shadow last, and after it the rarer ones.
3. Tests, with the worker held by a job that waits: a frame that needs a queued pipeline, and one
   that needs a pipeline being built, draw the same pixels as with all of them built; a new device
   queues its set again; a host with no worker has the common set before its first frame.

### 5. Effects and the backdrop ahead

1. The effect store's `pending` and the blur's cells go to `build_ahead`.
2. Tests: a frame that draws an effect still queued shows it; a reload while its old build is
   queued draws the new text.

### Done when

- `cargo frame-times`, with no driver cache, shows no build in the frame that opens a page, in both
  arms of `gpu/theming`, on the laptop, the handheld and the board.
- The showcase's first window, with no driver cache, is timed before and after step 4 on the same
  three, and so are the slowest frames while the worker builds a shadow, which no run has measured.
- An idle or a scrolling frame allocates nothing, as now.

Then the decisions above move to `AGENTS.md` (threads) and `gpu/AGENTS.md` (Atlases, whose entry on
`PageSlots` D1 turns round). The docs of `FormatPipelines` and `WgpuEffectStore` change with them,
as both refuse a worker today: the first because a frame that needs a pipeline waits all the same,
the second because an effect would show late. Here a frame waits only for what it draws, and no
effect shows late. This file goes.
