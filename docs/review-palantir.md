# Review: palantir

The whole crate, its derive crate and its showcase were reviewed at `146e1eabd`. Every item of the plan has
landed, none was declined, and what the crate does now is in its code and documents. This file keeps the
decisions behind the items, where an item differs from its target, and what no test could check. A name such as
`UI-1` is an item of the plan. Paths are under `src/`.

## Left to check by hand

- The image band bench on a desktop GPU (`GPU-1`).
- The glass goldens with the pixel dropped, on adapters other than the ones they were drawn on (`ATL-5`).
- A close of a covered Wayland window and of a minimized Windows one.
- Composing in one field, then clicking another, on macOS, Windows and Linux.
- A touch the system takes back, on a touchscreen.

When the editor app takes this version, the doc of its `drag_handles` changes, as it says that the latch
ignores the sense; a test of its theme names the two looks of a checkbox, now under `toggle`.

## Changed

- **DOC-1**: the one formula is `ScrollBounds::farthest`, and `ScrollBounds` moved from the scroll widget to
  `scene/scrollbars_def.rs`, as `TextEdit` clamps by it too and has no `ScrollbarsDef`.
- **UI-1**, **OVL-6**: the count of carried frames starts again where something else brings the frame, in
  `carry_hover` and in `carry_relayout`, as a scroll of more than 8 frames under a still pointer is no loop.
- **OVL-6**: an anchor is held only where the rect is the trigger's own, as no layout makes an app's copy true.
- **LAY-1**: the class is a type of its own, `OfferClass`, kept beside `CascadeInputHash` in the cascade and
  on `NodeSnapshot` (40 to 48 bytes). Folded into the input, as planned, it repainted every box around a
  label whose text changed, as a Hug box's class moves with its content.
- **LAY-3**: a Fill row holds its min-content as a Fill column does, as arrange shares both alike.
- **REN-2**: a segment's lanes hold the directions of the segments it joins, and the bisector test adds the two
  dots its faces take, in place of a dot with the rounded sum of the directions, so the three regions of a joint
  tile the plane in f32 too. The cap bits tell a joint from an end, in place of a zero normal.
- **ATL-1**, **ATL-3**: a butt end's bounds take in the corner its antialiasing reaches, and the clip and the
  shadow's source take the same two-edge coverage as a box, as both had the defect.
- **MOD-1**: a gated inline module is skipped wherever it stands, and all else is held to the order, so code
  below a gated tail is checked rather than refused.
- **API-2**: the walk runs a frame through `Oracle::step`, which takes the label its panic names, as a frame
  outside the oracle's sight leaves changes the next one's damage does not hold. It found one inert event that
  was not: a press under `PreserveOnMiss` hid the focus ring and asked for no frame.
- **ATL-4**: `ArcExtent` sits beside `CircularArc`, as `primitives` may not import `shape`.
- **OVL-10**: `tab_domain` takes the blocking overlay's root alone, as the root names its plane.

## Decisions

### Taken

- **The hash keeps FxHasher and folds each word first.** On one laptop processor the fold costs up to
  0.2 ns a word on short runs and nothing on long ones. Refused: another hasher, which the module's doc
  measured against; folding in `Vec2` alone, as `Rect`, `SizeSpec` and `F16x4` pack words the same way;
  a fold by 32, which lays `x` on `y`, so a shape turned half round hashes as before.
- **Whether a press may drag is a state of its latch, not a flag beside it.** Refused: a second enum on
  `Press`, which can hold "keeps its click" beside a started drag.
- **An end waits for the travel it ends.** Refused: a delta on `Drag::Stopped`, which changes the public
  type and makes every reader handle it twice.
- **A full queue still applies at once.** 1024 held events are a stalled window, and a release and a
  new press of one button may then share a frame. It is stated once, on `InputQueue`.
- **One set of characters ends a line**: the mandatory breaks of
  [UAX #14](https://www.unicode.org/reports/tr14/) and the paragraph separators of
  [UAX #9](https://www.unicode.org/reports/tr9/), which cosmic asserts it never sees inside a line.
  Refused: keeping the separator in the line, where it draws a box and End lands after it; replacing it,
  which breaks the byte map.
- **A quit from the system is a close request to each window**, as GLFW answers
  `applicationShouldTerminate`
  ([`cocoa_init.m`](https://github.com/glfw/glfw/blob/master/src/cocoa_init.m)). Refused: another
  delegate, as winit panics on one; a method added to winit's class, which breaks when winit adds it.
- **A close runs its frame where it arrives and presents nothing.** eframe paints a hidden or minimized
  window directly for the same reason
  ([`run.rs`](https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs)). Refused: a
  timer that runs the frame when the redraw is late.
- **A new field restarts the input method.** Wayland asks for it: `enable` "must be issued every time
  the focused text input changes to a new one, including within the current surface"
  ([text-input-unstable-v3](https://wayland.app/protocols/text-input-unstable-v3)).
- **A scroll key belongs to the innermost scroll that can move on its axis**, the rule the wheel follows
  here. Refused: the innermost scroll whatever its axes, where the key dies.

### Looked at and refused

- **Lending the shared resources for a pass** in place of `Rc<SharedResources>`, or moving them in and
  out. The table of shared cases gives the reasons. egui holds everything behind one shared pointer
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)); Masonry lends
  its state to [contexts](https://github.com/linebender/xilem/blob/main/masonry_core/src/core/contexts.rs)
  born with a lifetime, which fits where state is one a root.
- **Splitting `Ui`, `WgpuBackend` or `Window` further.** Each part has one life and one writer.
- **Lending text, images and icons to the backend as effects are.** It drops two counts and widens
  `Submission`.
- **`Bootstrap::create_app` as an `Option`** has the smell of the event loop's, but taking it by value
  needs a placeholder phase.
- **A bar on idle time for a stale backbuffer.** It goes on the memory warning alone; expiring it makes
  33 MiB again in a window that mixes whole and partial frames.
- **Autoscroll while a selection drag rests past a field's edge.** The new text view of
  `docs/proposals/rich-text-editor.md` plans it, and `TextEdit` moves onto that core.
- **Publishing focus moves by key**, as the last review refused widget hooks. `Ui::set_focus`'s
  doc says that the ring keeps its state.
- **Folding case past ASCII in a chord.** The type documents ASCII, and `É` for `é` holds only
  on some layouts.
- **Merging the small copies in WGSL**: the full-screen triangle, the luma weights in a stock effect,
  `RasterTenant`. Each costs a shared include for a few lines.
- **A second reach check after a hover settles**, a shared settings builder for the headless hosts, a
  boxed dock tree, and a cull a polyline segment: no wrong result and no workload shows a need.

## Every shared case in shipped code

Searched by text for `Rc`, `Arc`, `Weak`, `RefCell`, `Cell`, `OnceCell`, `Mutex`, `RwLock`, `Condvar`,
`OnceLock`, `LazyLock`, atomics, `static`, `Retained` and channels, tests and benches left out. There
is no `Weak`, no `RwLock` and no cycle. Every case stays.

### One thread

| Case | Holders | Why no single owner can exist |
|---|---|---|
| `Rc<SharedResources>`, `ui/resources/mod.rs:31` | `HostCpu`, each window's `Ui` | `ui()` is public between frames and reads it. Lending it for a pass puts a lifetime on every signature that takes a `Ui`, about 200 here and every widget an app writes; moving it in and out leaves an `Option` that panics on a public path. The handles below need their own `Rc` either way |
| 8 `Cell`s, `ui/resources/app_settings.rs:21-37` | inside the above | N windows write one setting; `Copy` values, so no borrow can panic |
| 2 `Cell`s, `ui/resources/shared_device.rs:10` | same | an attach alone writes them |
| `RefCell<Vec<WindowToken>>`, `window/window_directory/mod.rs:14` | same | each window adds and removes itself; a borrow lasts one call |
| `RefCell<Effects>`, `Cell` epoch, `effect/effect_registry.rs:34,37` | same | has no `Rc` of its own and is lent to the backend: the model for the others |
| `Rc<dyn ImageStore>`, `Rc<WgpuImageStore>`, `image_registry/mod.rs:31`, `host/host_device.rs:38`, `gpu/wgpu_backend/mod.rs:156` | registry, backend, its spec | a handle's drop frees its texture from app code, and an upload runs at once. The spec's share outlives a lost device |
| `RefCell<Option<AttachedStore>>`, `gpu/resource/wgpu_image_store.rs:33` | the store | never held while app code runs |
| `Rc<RegistryInner>`, `image_registry/mod.rs` **(new)** | registry and its clone in each token | the epoch is written by `ImageHandle::update` and by a token's drop, and read by each window. It replaces a cloned `Option<Rc<..>>`, so no pointer is added |
| `Rc<ImageToken>`, `image_registry/image_handle.rs:18` | the app's clones | the last drop frees the texture |
| `Rc<Cell<u32>>` generation, `image_handle.rs:27`, `wgpu_image_store.rs:61` | token, its running stream | both count it, on different events |
| `Rc<IconSetToken>`, `Rc<IconTable>`, `Rc<RefCell<Inner>>`, `icons/icon_set.rs:21`, `icons/icon_registry/mod.rs:16-73` | the app's clones, the registry, the icon backend | the last drop queues the slot; the table is read with no registry borrow held. `Inner` gains `epoch` |
| `Rc<Shared>`, `text/shaper.rs:27` | resources, layout, text backend, the app, a second host | public, and two hosts may share one font database |
| `Rc<RefCell<Table>>`, `text/family_keys.rs:31` | the shaper, each record store | one intern table with N writers; through the shaper, each run would take its `RefCell` |
| `Rc<Theme>`, `ui/theme_pair.rs:11`, `ui/theme_transition.rs:19-30`, one `Rc::clone(ui.theme())` in each themed `show` | the window's pair, a transition, the app, a widget for one `show` | about 28 KiB, read while `&mut Ui` records; written through `make_mut` alone |
| `Rc<RefCell<dyn GpuPaint>>`, `gpu/gpu_paint/gpu_paint_ref.rs:11` | the app, the view's row | the app owns the painter, the host calls it after `record` returned. Its row now leaves with the view (`UI-2`) |
| `Rc<RefCell<ClipboardState>>`, `clipboard/mod.rs:20` | resources, the app's handles | a borrow lasts one call |
| `TestOnly<Cell<u32>>`, two in the composer | counters | zero-sized outside tests |

### Across threads

| Case | Holders | Verdict |
|---|---|---|
| `Arc<dyn Fn>`, `window/waker.rs:14` | `Ui`, app workers | keep: outlives a window on any thread |
| `Arc<AtomicBool>`, `host/winit/wake_latch.rs:11` | waker, the event in flight | keep: lowered before the frame it wakes, so no ask is lost |
| `Arc<WakeSignal { Mutex, Condvar }>`, `host/headless_window.rs:39` | headless window, its wakers | keep: a predicate loop under one lock |
| `Arc<FrameLog { Mutex, Condvar }>`, `host/winit/handle.rs:23` | handles, remotes | keep: cleared as `run` ends, so no waiter hangs |
| `sync_channel(1)` with `Arc<AtomicBool>` given up, `host/winit/user_event.rs:96`, `remote/` | one ask | keep: one answer, never blocks the main thread |
| `sync_channel(1)`, `host/winit/system_follow.rs` | the first report | keep: waits 100 ms at most |
| `Mutex<DesktopSettings>`, `desktop_watch.rs:105`; `Mutex<()>`, `macos.rs:166` | an observer and its caller | keep: held through a report on purpose, for its order |
| `Arc<Stop>`, `linux.rs:94`; `Arc<Handoff<u32>>`, `windows.rs:172` | a watch and its thread | keep: one lock each, the wake happens outside it |
| `Retained<PowerSaverObserver>`, `macos.rs` | watch, the notification center's thread | keep: joined in drop |
| `Retained<QuitObserver>` | `QuitRequests`; the event manager holds it unretained | an Objective-C object is reference counted, and one owner holds the only share. It runs on the main thread |
| `Arc<AtomicBool>`, `gpu/device/device_health.rs:11` | each `Gpu`, wgpu's callbacks | keep: wgpu wants `'static + Send` |
| `Arc<AtomicU32>`, `gpu/resource/map_state.rs:23` | a buffer, its map callback | keep, same reason; a generation stops a stale callback |
| `Arc<AtomicBool>`, `gpu/frame/gpu_timings/query_tracer/mod.rs:94` | a slot, its callback | keep, same reason |
| `Arc<AtomicU64>`, `wall_clock_tracer.rs:21` | same | leaves the shipped build (`GPU-2`) |
| `Arc<dyn InstanceDisplay>`, `gpu/surface/surface_manager/mod.rs:46` | the manager, each wgpu instance | keep: recovery opens a new instance on it |
| `Arc<WinitWindow>`, `host/winit/window/mod.rs:78`, `native.rs:52` | `Window`, its wgpu surface | keep: the safe `Surface<'static>` needs it, and `retire` asserts the last share |
| `Arc<[u8]>` font bytes, `text/font_scope.rs` | fontdb | keep: the shape `fontdb::Source` takes. `TXT-4` adds one mapped file a font file |
| `Arc<ThreadWaker>`, `common/executor.rs:14` | `block_on`, wgpu's futures | keep: `std::task::Wake`'s shape |

### Statics

`IdCounter` for texture ids and text epochs, as a handle carried to another host must not collide; the
checked stock effects in a `LazyLock`; Tracy's frame names under its feature; one `extern` of
libdispatch. All stay.

## Call graph

`[f]` runs each frame, `[p]` each painted frame, `[c]` is cold. `(new)` marks a changed step. After
warmup no step allocates; `LayoutReads` and `offer_class` keep their capacity.

```text
WinitHost::run(self) -> Result<(), WinitHostError>                                host/winit
└─ EventLoop::run_app(&mut HostDriver)

window_event(WindowId, WindowEvent)                                               an event
├─ Window::on_window_event(..) -> bool ─ Translator::translate ─ WindowFrames::on_input
│  └─ Input::on_input(InputEvent) -> InputDelta                                   input
│     ├─ InputQueue::admits(&InputEvent) -> bool      a release, a cancel and a lost focus wait for
│     │                                               `traveled` too
│     └─ apply
│        ├─ on_pointer_pressed ─ Cascade::hit_test_press(Vec2) -> PressTargets { click: PressTarget }
│        │  └─ Capture::begin_press(PressTarget, ..)
│        ├─ on_pointer_moved ─ Pointer::move_to(Vec2) -> [PressMotion; N]
│        │  └─ InputQueue::note_capture | note_travel(PointerButton)
│        ├─ on_pointer_released ─ Capture::release_on(..) -> Option<ReleaseKind>
│        └─ on_pointer_canceled ─ cut_gesture
├─ CloseRequested   ─ WinitRuntime::draw(slot, FrameTurn::Close)        ─┐
└─ RedrawRequested  ─ WinitRuntime::draw(slot, FrameTurn::Redraw)        ─┤       [f]
   WinitRuntime::draw(..) -> Result<(), WinitHostError> <─────────────────┘
   ├─ recover(..) -> Result<(), WinitHostError>                                   [c] [I/O: GPU]
   └─ WindowSet::run(slot, frame)
      ├─ Window::frame(FrameTurn, &mut HostCore, &mut T, &mut WindowCommands) -> Option<RanFrame>
      │  ├─ FrameTurn::runs(hidden, held) -> bool
      │  ├─ SystemFacts::read(..) -> FrameFacts                                   [I/O: window system, when stale]
      │  ├─ WindowFrames::set_window_facts(WindowEdges, WindowPlace) (new)
      │  ├─ WindowSurface::prepare(&Gpu) -> Prepared                              [I/O: GPU, on a change]
      │  ├─ HostDevice::frame(cpu, frames, FrameSpec, app) -> CpuFrame            one path for every host
      │  │  ├─ WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame           see below
      │  │  └─ WindowFrames::build_paint(..) -> Option<BuiltFrame> (new)
      │  │     ├─ PresentFacts::path(..) -> PaintPath
      │  │     ├─ ScreenshotLane::capture_all(display)      resolves each region here (new)
      │  │     └─ Frontend::build ─ Encoder ─ ComposeSession                      [p]
      │  │        └─ TransformStack::physical_rect            lands at the painted scale (new)
      │  ├─ Window::present(..) -> FramePresent                                   Close: Withheld
      │  │  ├─ HostDevice::to_submit(Option<BuiltFrame>) -> Option<BuiltFrame> (new)
      │  │  ├─ WindowSurface::acquire -> Acquired                                 [p] [I/O: may block on vsync]
      │  │  ├─ HostDevice::submit(..) -> PresentDamage (new)                      [p] [I/O: GPU]
      │  │  │  └─ WgpuBackend::submit ─ uploads ─ Atlases::commit (new) ─ FramePainter::record (new)
      │  │  └─ PresentSchedule::after(..) -> PresentDecision { rebuild, wake, retry_after }
      │  │     └─ earliest_redraw_at = the later of the reduced slot and retry_after
      │  └─ finish ─ drain_window_output ─ AppliedLevels ─ ImeChange ─ platform::discard_composition
      └─ if it leads: Window::follow on every other window

WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame                          ui/window_frames
├─ open_frame(FrameStamp) -> FramePlan
│  ├─ tick_text_clock ─ ImageRegistry::advance_streams(frame) (new order and argument) [I/O: GPU, at most 8 MiB
│  │                                                                               a display frame]
│  └─ FrameRuntime::take_frame_plan(FrameClassifyInput) -> FramePlan
│     ├─ RecordBaseline { .., icon_epoch, image_epoch } (new)
│     └─ Wakes::take(now) -> FiredWakes; FullRecord: Wakes::clear, PaintOnly: `record` stays (new)
├─ record_frame                                                                   unless PaintOnly
│  ├─ warmup                                                                      [c]
│  ├─ record_pass(app, First), and Second on an action, a relayout or an overlay
│  │  ├─ LayoutReads::clear (new)
│  │  ├─ App::record(WindowToken, &mut Ui)
│  │  ├─ Forest::post_record ─ LayoutEngine::run ─ CascadeEngine::run(.., offer_class (new))
│  │  ├─ LayoutReads::is_stale(&Arranged) -> bool ─ request_relayout (new)
│  │  └─ before Second: Input::clear_edges, refresh_pointer_targets (new)
│  ├─ FrameRuntime::carry_relayout -> bool
│  └─ finalize_frame ─ Input::settle -> bool (new) ─ FrameRuntime::carry_hover(bool) -> bool (new)
└─ close_frame(FramePlan, ..) -> RecordedFrame
   ├─ DamageEngine::compute(..) | compute_paint_only(..) -> Option<Damage>
   ├─ Cascade::min_paint_animation_wake ─ Wakes::set_step(Option<Duration>) (new)
   ├─ Input::admit_held(Duration) -> bool            asks only at the policy's threshold
   └─ leads: the plan leads, or ImageRegistry::epoch moved in the record (new)

LayoutEngine::run, one node                                                       layout
├─ MeasureCache lookup ─ hit: restore_after_cache_hit, `available` and `stable_from` on each (new)
└─ LayoutPass::measure(NodeId, Size) -> Measured ─ a driver ─ children
   ├─ wrap stack: measure(child, inner_avail) (new); Hug grid: commit_fill under a finite offer (new)
   ├─ shape_text_runs ─ TextSystem::measure(..) -> RunMeasure ─ TextWrap::commit (new)
   └─ intrinsics ─ TextSystem::natural(..) -> TextRoot (new)
LayoutEngine::run, once a plane's rects are final ─ PlaneLayout::finish(&MeasureCols) (new)

user_event(UserEvent<T>)                                                          from any thread
├─ Repaint, Input, Query, Read, Shot, RunOnMain, System   as now
└─ CloseRequested ─ WinitRuntime::request_close_all -> Result<(), WinitHostError>
   └─ draw(slot, FrameTurn::Close) for each window
   from: QuitObserver (macOS) ─ EventLoopProxy                                    platform/quit_requests.rs

about_to_wait
├─ open and close windows                                                         [I/O: window system]
├─ WinitRuntime::repaint_on_shared_change ─ LoadEpochs, settings ─ WindowSet::follow_all
└─ WindowSet::wake(Instant) -> Option<Instant>        honors earliest_redraw_at alone

low memory ─ WinitRuntime::purge ─ WgpuBackend::purge_atlases, RenderStream::purge for each window (new) [c]

in one record, a widget at a time
├─ Scroll::show ─ Viewports note (per pass, new) ─ key_owner(axis) (new) ─ LayoutReads::hold_scroll (new)
├─ TabStrip::show ─ overflows(&Ui) -> bool, before the band records (new)
├─ PopupTrigger, Menu, ComboBox, Tooltip ─ TriggerFrame::settle ─ LayoutReads::anchor (new)
│  └─ OverlayScope::claim ─ record ─ Ui::shortcut_granted_to(owner, Escape) (new)
├─ TextEdit::show ─ EditSession::roll -> SessionOutcome (new) ─ InputPass::run ─ Editor ─ finish (new)
├─ DragValue::show ─ Scrub::end -> ScrubEnd (new) ─ BoundNum::{parse, arrow_step} (new)
├─ any control ─ Ui::activate_by_key(&mut Response) (new)
└─ Ui::request_repaint_after(Duration) ─ Wakes::ask_record(Duration) (new)

OffscreenHost::frame(RenderTarget, &mut impl App) -> FrameReport
└─ HeadlessWindow::paint_frame ─ HostDevice::{frame, to_submit, submit}           the same path

test seams
├─ Harness::{frame, step, frame_value, capture} ─ WindowLog::begin (new) ─ deliver_held_input ─ run_frame*
├─ HarnessSession::play(&[Action]) -> Result<(), StepError>
│  └─ driver::play over Stage ─ Locate::find_all -> Result<_, LocateMiss>
│     ├─ reached(.., offset) -> Result<Found, LocateError> (new) ─ Cascade::is_covered (new)
│     └─ double click: all four edges, then one settle (new)
└─ Oracle::check_frame(&Harness)      over the scene, the damage tests and each showcase page (new)
```

Edges point from the hosts to the core and never back. The traces that were followed to their end:
two windows with one spinner, a setting written in a record, a device lost in the submit, a resize
between record and acquire, a screenshot asked while minimized, a wake raised during a frame, a
relayout pass with input held. Each settles, apart from the cases the plan lists.

## Module layout

The 25 top-level modules stay, and so does what each holds. A scan of all 130 pairs of modules with
an import between them (3151 references) found none against the order. Three neighbors in it have no
edge between them, so their tiers merge, which only makes the test stricter:

```text
common → primitives → {animation, text, display, window, clipboard, image_registry, diagnostics, effect}
       → {shape, icons} → scene → layout → cascade → {damage, input}
       → renderer → {gpu, theme} → ui → widget_core → {widgets, driver} → host
```

Files that appear, move or go; every other file keeps its place:

```text
new
src/ui/layout_reads.rs                          LayoutReads, ScrollHold, AnchorRead                  batch 5
src/ui/frame_runtime/wakes.rs                   Wakes, FiredWakes                                    batch 13
src/widgets/text_edit/session.rs                EditSession, SessionOutcome                          batch 14
src/gpu/wgpu_backend/frame_painter.rs           FramePainter, Segment, FrameTarget, MainPassRecord   batch 18
src/gpu/wgpu_backend/atlases.rs                 Atlases                                              batch 18
src/gpu/resource/viewed_texture.rs              ViewedTexture                                        batch 18
src/gpu/pipeline/curve_pipeline/tests.rs        stroke coverage                                      batch 9
src/internals/oracle_scene.rs                   the oracle's scene and its knobs                     batch 19
ps/tests/visual/fixtures/page_oracle.rs         the seeded walk over the showcase's pages            batch 19
src/theme/{checkbox,radio,switch}.rs            CheckboxTheme, RadioTheme, SwitchTheme              batch 20
gone
src/ui/frame_runtime/wake.rs
```

`frame_pacing` sits in `display` as three of its functions take `Display::refresh_millihertz`; only
`ui` and `host` use it, and both import `display` already. Cycles exist only inside one concept: the
recursive layout drivers, `shape` through `draw`, `text`'s wrap and root, `widget_core`'s configurator.
None is worth cutting.
