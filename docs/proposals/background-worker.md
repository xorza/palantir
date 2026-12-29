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
| an effect's pipelines, `prebuild` too | the same | the next frame |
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
  for it, as *Nothing shows a frame late* asks. Refused: Bevy's and Unreal's answer, to skip the
  draw until its pipeline is ready
  ([PSO precaching](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine)),
  which shows a window with no text.
- **One pipeline for a draw that reads pages, whichever are open (D1).** It picks among all four
  slots, and a closed page binds a stand-in, so no page that opens or closes builds anything, on
  OpenGL too and with no worker. The 15 slot sets of a shadow and the 225 of a raster become one.
  Cost: about 3 % of a whole repaint on the board, about 1 % at most on the laptop, for apps with
  one page open too. Refused: a second pipeline for one open page, which saves those 3 % and needs
  the other built ahead; one a set, with the general one drawn until it is built, as Godot
  ([docs](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html))
  and Dolphin's hybrid mode
  ([post](https://dolphin-emu.org/blog/2017/07/30/ubershaders/)) do, for up to 15 sets of builds;
  aging idle items sooner so a list stays on one page, as an app that fills the page still stalls.
- **The first window waits for the pipelines its first frame draws, and the worker builds the rest
  of the common set (D2).** With no driver cache a frame with no shadow skips at least two thirds of
  the build time on the board. Cost: a menu opened in the first moments may stall, where the launch
  took that time before. With a warm cache neither shows. Refused: the whole common set first, as
  today.
- **The worker also builds what no frame has asked for yet**: the rarer pipelines, and effects
  marked `prebuild` or named by a theme. It is a closed list, and what an app never draws costs one
  build each, once for a driver's cache.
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

- **One thread, `palantir-worker`, for the life of a host.** Nobody waits for its work, so a second
  thread would only finish it sooner. iced has one as well
  ([`cache.rs`](https://github.com/iced-rs/iced/blob/master/wgpu/src/image/cache.rs)); Bevy gives
  such work a quarter of the cores, four at most. Frames stay fast beside it: the slowest took 3 ms
  on the laptop, and 5.6 ms typing on the board.
- **Work a frame waits for is still split over all cores**, by `thread::map_each`. The two make
  different promises, as Bevy's pool for work "that may span across multiple frames"
  ([`AsyncComputeTaskPool`](https://docs.rs/bevy/latest/bevy/tasks/struct.AsyncComputeTaskPool.html))
  and its pool for work due in this frame.
- **A job is a closure, and its owner holds a `Task<T>` where the value will go.**

  ```rust
  // palantir-core, common::worker, under `parts`
  impl Worker {
      /// `None` when the queue is full or the host has no worker: the owner builds the value when a
      /// frame needs it.
      fn start<T: Send + 'static>(&mut self, job: impl FnOnce() -> T + Send + 'static)
          -> Option<Task<T>>;
  }
  impl<T> Task<T> {
      fn take(&mut self) -> Option<T>;        // the value, once it is there
      fn withdraw(self) -> Option<Task<T>>;   // off the queue; itself again if it has begun
      fn wait(self) -> T;                     // blocks
  }
  ```

  A pipeline's place in its table is then empty, started or built. A job that ends asks for no
  frame, as the pixels stay the same; a decoded image would (D3). Refused: an enum of all jobs, as
  iced has, since core would have to name render's types; `Task` as a `Future`, which needs an
  executor to poll it.
- **A frame that needs a job not begun withdraws it** and builds it with whatever else it lacks,
  side by side, as today. For one that has begun it waits. So it never waits behind another job.
- **A dropped `Task` cancels**: a job not begun never runs, and the result of one that has is
  dropped, as GPUI's
  ([`executor.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/executor.rs)). A lost device needs
  nothing more: its tables drop, and their tasks with them.
- **The queue holds 64 jobs, first in, first out.** A job past that is not started, and its value
  is built when a frame needs it. Refused: priorities, as a frame that needs a job takes it out of
  the queue.
- **A job's panic goes on in whoever takes its value**, as `map_each`'s does.
- **The host owns the worker and lends it to a frame**, as it lends the device. Its drop empties the
  queue and joins the thread, so a quit waits for the job that runs: normally under 0.1 s, on the
  board's first launch up to 10. Refused: a detached thread, which can still be inside the driver
  as the process unloads it.
- **A headless host has no worker**: `start` gives `None`, as on a full queue, and each owner builds
  when a frame needs it, as today. So a test, a shot and an offscreen image see the same frames on
  every run, and start no thread. Refused: each job run at once on the caller's thread, which has
  every GPU test build pipelines it never draws.
- **OpenGL builds in the frame**, as `PipelineBuilds::InTurn` does now, with the whole common set up
  front: a build holds the one context a frame needs.
- **An app gets no access to the worker.** A long job of the app would hold up palantir's, and
  `Window::waker` serves an app's own thread already. The text editor's parses
  (`rich-text-editor.md`, step 7) are palantir's own jobs and run here.

- **No PNG is decoded on the worker yet (D3).** A 4096² one takes 77 ms, and Qt
  ([`asynchronous`](https://doc.qt.io/qt-6/qml-qtquick-image.html)) and iced both offer it off the
  main thread. But the showcases decode PNGs only to compare shots, and Darkroom converts its
  images on a thread of its own, so nothing here would call it. It comes with its first caller,
  likely the Markdown viewer in `TODO.md`: `load_png(bytes) -> Result<ImageHandle, _>` reads the
  size from the header, so layout is right from the first frame; the decode runs on the worker, one
  at a time, and wakes the windows; then `stream_image` takes over. The image paints nothing until
  its last band, as one that streams does now, and the handle says when a decode failed.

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

1. `PageSlots` and `AtlasSlots` go, with the two overrides and `palantir_reads_slot`: the shader
   picks a page by its index. A pipeline's variant is then its clipping alone, and the tables of 15
   and 225 become one entry.
2. Test: with any set of pages open, an item on each page reads its own texels; a frame that opens
   a page builds nothing, by a count of builds.
3. Measure whole repaints on the board and the handheld, before and after.

### 2. The worker

1. `common::worker`: `Worker` and `Task`.
2. Tests: a value and a panic each arrive once; a job withdrawn or dropped before it begins never
   runs; the 65th job is refused; a drop joins.
3. The font scan moves in, and `FontScan`'s thread goes.

### 3. Pipelines

1. The pipeline families hand a job their shader and layout, which are cloned wgpu handles.
2. A format's first frame builds what it draws; then the worker builds the rest of the common set,
   the general shadow last, and after it the rarer ones.
3. Test: a frame that needs a pipeline still queued, and one that needs a pipeline being built, draw
   the same pixels as with all of them built.

### 4. Effects and the backdrop

1. The effect store starts what a load or a theme wants on the worker. A frame that draws one not
   yet built waits for it.
2. The backdrop blur's five go to the worker at that same moment.

### Done when

- `cargo frame-times`, with no driver cache, shows no build in any frame of `gpu/theming` on the
  laptop, the handheld and the board. An arm with a shadow in view joins it first.
- The first window's time with no driver cache is measured before and after step 3, on the same
  three.
- An idle or a scrolling frame allocates nothing, as now.

Then the decisions above move to `AGENTS.md` (threads) and `gpu/AGENTS.md` (Atlases, whose entry on
`PageSlots` D1 turns round). The docs of `FormatPipelines` and `WgpuEffectStore` change with them,
as both refuse a worker today: the first because a frame that needs a pipeline waits all the same,
the second because an effect would show late. Here a frame waits only for what it draws, and no
effect shows late. This file goes.
