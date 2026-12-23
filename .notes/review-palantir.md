# Review: palantir

The whole crate, its derive crate and its showcase, at `d378a4b33`. The review was reading and hand
traces, with some float arithmetic replayed in Python. Nothing was built, run or measured. So an
expected value below is derived by hand: a test that disagrees on its first run means the value is
derived again, not pasted.

Paths are relative to `palantir/`; one that starts at a module (`widgets/…`, `gpu/…`) is under
`src/`, and `ps/` is `palantir-showcase/`. Item names such as `GA-1` are the plan's, and each has
one entry there.

- [Part 1: Proposal](#part-1-proposal): the causes, the target, the decisions
- [Part 2: Plan](#part-2-plan): 7 batches, 68 items

# Part 1: Proposal

The crate's shape is right and stays. No import runs against the stated module order, one derived
method alone has no caller that ships (CM-2), ownership is a tree with no cycle, and every shared
handle but two has a reason that holds. The target changes what some values *mean*, and gives a few
rules one owner. It moves no layer.

## Root causes

Ordered by what they cost a person using an app.

1. **Checks that cannot fail.** Tests that compare a value with itself or with a range, and 60 GPU
    tests no gate runs. (SW3, DU5, WR-9, CM-4, CM-6)
2. **One structure is written several times, or one file holds two.** The keyed slab of three pool
    tenants, the color-only pass, and three pairs of modules that import each other.
    (DU2, DU7, SH-4, MG1 to MG3)

An item no cause names is a fault of its own.

## Data structures

Only what the target adds or changes. A type a graph names and this section does not is kept as it
is. Rules, tests and call sites are in the plan item named in brackets.

### GPU memory

`src/common/keyed_slab.rs`, new [DU2]

```rust
pub(crate) struct KeyedSlab<K, V> { slots: FxHashMap<K, SlabKey>, entries: GenSlab<Keyed<K, V>> }
impl<K: Copy + Eq + Hash, V> KeyedSlab<K, V> {
    pub(crate) fn len(&self) -> usize;
    pub(crate) fn contains(&self, key: &K) -> bool;              // #[cfg(test)], its callers are tests
    pub(crate) fn get(&self, key: &K) -> Option<&V>;
    pub(crate) fn get_mut(&mut self, key: &K) -> Option<&mut V>;
    /// Files `value` under `key`, which must be absent.
    pub(crate) fn insert(&mut self, key: K, value: V) -> &mut V;
    /// [`Self::insert`] of the value `make` builds from its slot; nothing is filed where it fails.
    pub(crate) fn try_insert_with<E>(&mut self, key: K, make: impl FnOnce(u32) -> Result<V, E>) -> Result<&mut V, E>;
    pub(crate) fn remove(&mut self, key: &K) -> Option<V>;
    /// Drops the entry in `slot` if `is_gone` still names its value.
    pub(crate) fn remove_slot_if(&mut self, slot: u32, is_gone: impl FnOnce(&V) -> bool) -> Option<(K, V)>;
    pub(crate) fn retain(&mut self, keep: impl FnMut(&K, &mut V) -> bool);
    pub(crate) fn values(&self) -> impl Iterator<Item = &V>;     // #[cfg(test)], its callers are tests
}
```

- The map and the slab agree, held by the type alone. `RasterAtlas`, `CutoutPlacements` and
  `Backdrops` each hold one, and their about ten `expect`s for the pair go.

`src/gpu/resource/color_pass.rs`, new [DU7]

```rust
/// Begin a pass over `view` alone that stores what it draws.
pub(crate) fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'e>;
```

### Shapes

[SH-4]

```rust
// shape/; `CurvePath` goes
pub struct CurveShape { pub(crate) bezier: CubicBezier, pub(crate) placement: PointPlacement }
impl CubicBezier {
    pub(crate) const fn of_line(a: Vec2, b: Vec2) -> Self;
    pub(crate) const fn of_quadratic(q: QuadraticBezier) -> Self;
    pub(crate) const fn is_point(self) -> bool;
}
```

## Ownership graph

One thread owns the whole frame, and no lock is taken in it. Every line is the target; `(new)`
marks what it adds, and what a line does not say is unchanged.

```text
main thread
WinitHost<T>
├─ owns EventLoop, HostPhase<T>  Bootstrap | Failed | Running(Box<WinitRuntime<T>>)
├─ owns HostHandle<T>
│  ├─ channel EventLoopProxy → main thread (winit's queue; Repaint held to one a window by WakeLatch)
│  └─ shared Arc<FrameLog>
└─ WinitRuntime<T>                     drops in this order: app, surfaces, core, windows, handle, system
   ├─ owns app: T
   ├─ owns SurfaceManager
   │  └─ shared Arc<dyn InstanceDisplay>
   ├─ owns HostCore
   │  ├─ owns HostCpu
   │  │  ├─ shared UiResources = Rc<SharedResources>
   │  │  │  └─ owns TextShaper, ImageRegistry, IconRegistry, EffectRegistry, SharedDevice,
   │  │  │          Clipboard { ClipboardState { primary, held: Option<Held> } },
   │  │  │          AppSettings, WindowDirectory
   │  │  ├─ owns Frontend { Encoder, Composer, RenderBuffer }
   │  │  └─ owns RenderOwners
   │  └─ owns HostDevice
   │     ├─ owns BackendSpec ─ shared Rc<WgpuImageStore>
   │     └─ owns WgpuBackend           rebuilt whole after a device loss
   │        ├─ owns Gpu ─ shared DeviceHealth(Arc<AtomicBool>)
   │        ├─ owns AtlasPool { a PageList a format { dry, content (new) }, RowTable, moves }
   │        ├─ owns AtlasTextures, RowTexture, UploadStaging, DisplayFrames, pipelines, WgpuEffectStore
   │        ├─ owns TextBackend, IconBackend ─ RasterAtlas<K> ─ KeyedSlab<K, AtlasSlot> (new)
   │        ├─ owns CutoutPlacements ─ KeyedSlab<CutoutKey, PlacedTable> (new)
   │        ├─ owns Backdrops ─ KeyedSlab<ResultKey, Kept> (new)
   │        │      each value: handle AtlasHandle → AtlasPool, its generation tells a stale one
   │        └─ shared Rc<WgpuImageStore>
   ├─ owns loads: LoadEpochs
   ├─ owns WindowSet(Vec<Window>)
   │  └─ Window
   │     ├─ shared Arc<WinitWindow>, owns WindowSurface
   │     ├─ owns next: FramePresent, PresentSchedule, Visibility, Translator, RealtimeClock, RemoteEnd
   │     ├─ owns facts: SystemFacts
   │     └─ owns WindowFrames
   │        ├─ owns Ui
   │        │  ├─ owns Forest { a Tree a plane, RecordStore, SeenIds, RecordingScratch a plane }
   │        │  ├─ owns Input { Arranged { Layout, Cascade }, Pointer { targets: HitTargets },
   │        │  │              Keyboard, Ime, Focus, Scopes, Watches, InputQueue, Policies }
   │        │  ├─ owns Memory: rows by (WidgetId, type)
   │        │  │      Viewports, LastTooltip (singletons), StripState, DockFocus,
   │        │  │      SplitterState, DragValueState, TextEditState, PickerState, ScrollState, ..
   │        │  ├─ owns WindowTheme ─ shared Rc<Theme>
   │        │  ├─ owns FrameRuntime { wakes, repaint_requested, follow_requested }
   │        │  ├─ owns OverlayStack, HostSeam { Waker }
   │        │  └─ shared UiResources
   │        ├─ owns LayoutEngine { LayoutScratch, TextSystem, MeasureCache }
   │        ├─ owns CascadeEngine, DamageEngine, DamageBase, target_marks: OverlayMarks
   │        ├─ owns BackdropCaptures, ScreenshotLane
   │        └─ owns RenderStream { Backbuffer, [Option<HeldCanvas>; 2], CutoutPlan, GpuTimings }
   └─ owns SystemFollow ─ owns SystemWatch ─ the platform thread below

threads
├─ palantir-fonts    owns FontScan; moves its FontSystem back through join, before the first record
├─ palantir-system   Windows: shared Arc<Handoff<u32>> (new: its thread id), stopped by a thread message,
│                    joined in drop. Linux: shared Arc<Stop>, ends itself after `Stop`
├─ palantir-power    macOS: shared Retained<PowerSaverObserver> { reporting: Mutex<()> }, joined in drop
└─ app threads       hold HostHandle, Waker clones
   every one of them reaches the main thread through EventLoopProxy alone; a first report and a
   remote's answer come back over sync_channel(1), with a time limit

OffscreenHost, Harness                 no surface, no schedule, no visibility
├─ owns HeadlessWindow { HostCpu, WindowFrames, shared Arc<WakeSignal> }
├─ owns HostDevice                     Harness: only at `HarnessDepth::Gpu`
└─ Harness owns [Option<PressOrigin>; N], last_press, time, WindowLog
```

Widgets own their `Widget` by value and borrow theme slots and bound values from the caller for one
`show`. `LayoutPass`, `IntrinsicPass`, `PlaneWalk`, `TreeSink`, `Editor`, `InputPass` and the driver's
`HarnessSession` are borrows for one call and own nothing.

### Every shared case in shipped code

Two change; the rest stay, each because no single owner can exist. Searched by text for `Rc`, `Arc`,
`Weak`, `RefCell`, `Cell`, `Mutex`, `RwLock`, `OnceLock`, `LazyLock`, atomics, `static`,
`thread_local` and channels. There is no `Weak`, no `RwLock` and no `thread_local`.

#### Single-thread sharing

| Site | Holders, life | Mutated by; failure reachable? | Verdict |
|---|---|---|---|
| `ui/resources/mod.rs:31` `Rc<SharedResources>` | HostCpu, each window's Ui; host life | parts through their own cells | keep; settled, reason in its doc |
| `ui/resources/app_settings.rs:21-37` 8 × `Cell` | in SharedResources | any window or the host; Copy values, no borrow to panic | keep: N windows write one setting |
| `ui/resources/shared_device.rs:10-11` 2 × `Cell` | in SharedResources | device attach only | keep |
| `window/window_directory/mod.rs:14` `RefCell<Vec<WindowToken>>` | in SharedResources | WindowFrames new and drop; borrow per call | keep |
| `ui/theme_pair.rs:11-12`, `ui/theme_transition.rs:19,28-30`, `ui/window_theme/mod.rs:50-129`, `ui/mod.rs:198-257` `Rc<Theme>` | window's pair, a transition's ends and spares, the app | `Rc::make_mut`, so no holder sees a write | keep; settled: too costly to copy |
| `Rc::clone(ui.theme())` at 22 sites in 21 widget files (grid, value_area, tabbed_view, tab_strip, editable_label, popup, tooltip, panel, color_picker, color_swatch, color_button, radio_group, segment_option, expander, menu, menu_separator, menu_bar, combo_box, modal, toggle_row, dock_view) | one `show` | immutable | keep: the look is read while `&mut Ui` records; a count, no allocation |
| `widgets/gpu_view/mod.rs:65-66`, `gpu/gpu_paint/gpu_paint_ref.rs:11,14` `Rc<RefCell<dyn GpuPaint>>` | app, and Ui's store until the view leaves | app in record, `paint_gpu_views` in upload, after record returned; panics only if the paint borrows itself, documented | keep: the app owns the state, the host calls it later |
| `host/host_core/mod.rs:31`, `host/host_device.rs:38`, `gpu/wgpu_backend/mod.rs:155`, `backend_resources.rs:15`, `image_registry/mod.rs:29,33` `Rc<WgpuImageStore>` / `Rc<dyn ImageStore>` | backend, its spec, registry, each image token | see next row | keep: a handle's drop frees its texture from app code |
| `gpu/resource/wgpu_image_store.rs:31` `RefCell<Option<AttachedStore>>` | the store | attach, write, free; read refs only inside `render_runs`, where no app code runs; GpuPaint callbacks run before any is taken | keep; no reachable panic |
| `image_registry/image_handle.rs:17,26` `Rc<ImageToken>`, `Cell<u32>` | app's clones | upload bumps the generation; last drop frees | keep: RAII handle |
| `icons/icon_set.rs:21` `Rc<IconSetToken>` | app's clones | last drop queues the slot | keep: RAII handle |
| `icons/icon_registry/mod.rs:16,50` `Rc<IconTable>` | slot, token, a rasterizer's `get` | immutable | keep: read with no registry borrow held |
| `icons/icon_registry/mod.rs:17,73` `Rc<RefCell<Inner>>` | registry, IconBackend, each token | register, token drop, `drain_released`, whose `borrow_mut` spans the backend's `forget_sets` and atlas `forget`; neither drops a token | keep |
| `effect/effect_registry.rs:34,37` `RefCell<Effects>`, `Cell<u32>` | in SharedResources | want and load; `reach` fn pointers run under a shared borrow and capture nothing | keep |
| `text/shaper.rs:27,34,35` `Rc<Shared>{RefCell<ShaperInner>, Cell<u32>}` | SharedResources, layout, text backend, app, a second host | per call; the public `glyphs()` lease documents its panic | keep; settled: two hosts may share a shaper |
| `text/family_keys.rs:31` `Rc<RefCell<Table>>` | measure, each record store | per call | keep: one intern table, many writers |
| `clipboard/mod.rs:21` `Rc<RefCell<ClipboardState>>` | SharedResources, the app's handles | per call, no callback inside | keep |
| `renderer/frontend/composer/occlusion_pruner.rs:39`, `rect_grid/mod.rs:45` `TestOnly<Cell<u32>>` | test counters | zero-sized outside tests | keep |

#### Cross-thread

| Site | Holders, life | Ordering, lost wake, deadlock | Verdict |
|---|---|---|---|
| `window/waker.rs:16` `Arc<dyn Fn + Send + Sync>` | Ui, app workers | calls out, no lock | keep: outlives a window on any thread |
| `host/winit/wake_latch.rs:11` `Arc<AtomicBool>` | waker, in-flight event | AcqRel swap both sides, lowered before the frame; no lost event | keep |
| `host/wake_signal.rs:13-14` `Mutex<bool>` + `Condvar`, `host/headless_window.rs:39` `Arc` | headless window, its wakers | predicate loop, set under the lock; no lost wake | keep |
| `host/winit/handle.rs:23` `Arc<FrameLog>`, `frame_log.rs:16,18` `Mutex<Windows>` + `Condvar` | every handle and remote | predicate loop; cleared when `run` ends, so no waiter hangs; no second lock taken inside | keep |
| `host/winit/handle.rs` `EventLoopProxy` | as above | winit's channel | keep. The mpsc arm at `:31` is test-only |
| `host/winit/user_event.rs:93-96`, `remote/mod.rs:219-220` `sync_channel(1)` + `Arc<AtomicBool>` given up | one ask: remote thread and event | one answer, capacity 1, never blocks; Release and Acquire suffice (Relaxed would do) | keep |
| `host/winit/system_follow.rs:97` `sync_channel(1)` | first report | receiver waits 100 ms at most; sender uses `try_send` | keep |
| `host/winit/platform/handoff.rs:12` `Mutex<State<T>>`, `windows.rs:155` `Arc` | watch, its thread | close before file handled; one lock | keep: it hands over a thread id |
| `host/winit/platform/stop.rs:12` `Mutex<State>`, `linux.rs:81` `Arc<Stop>` | watch, its thread | files the waker before it polls the work, wakes outside the lock; no lost wake | keep |
| `host/winit/platform/desktop_watch.rs:105` `Mutex<DesktopSettings>` | the observer | held through a report on purpose, for order | keep |
| `host/winit/platform/macos.rs` `Retained<PowerSaverObserver>` | watch, joining thread | a `Mutex<()>` over read and send, for order | keep |
| `gpu/device/device_health.rs:11,29` `Arc<AtomicBool>`, `Arc<handler>` | each Gpu clone, wgpu's callbacks | one-way flag that guards no data, Relaxed is right | keep: wgpu wants `'static + Send` |
| `gpu/resource/map_state.rs:23` `Arc<AtomicU32>` | buffer, its map callback | AcqRel CAS on generation and status; a stale callback changes nothing | keep, same reason |
| `gpu/frame/gpu_timings/wall_clock_tracer.rs:21` `Arc<AtomicU64>`, `query_tracer/mod.rs:94` `Arc<AtomicBool>` | slot, its callback | Release and Acquire; a slot is reused only when done | keep, same reason |
| `gpu/surface/surface_manager/mod.rs:46,91` `Arc<dyn InstanceDisplay>` | manager, each wgpu instance | immutable | keep: recovery opens a new instance on it |
| `host/winit/window/mod.rs:96,131`, `native.rs:78` `Arc<WinitWindow>` | Window, its wgpu Surface | `runtime.rs` asserts the count is 1 after the surface drops | keep: wgpu's safe `Surface<'static>` needs it |
| `text/font_scope.rs:42`, `text/cosmic/mod.rs:212` `Arc::new(bytes)` | fontdb | immutable | keep: `fontdb::Source::Binary`'s shape |
| `common/executor.rs:14-27` `Arc<ThreadWaker>` | block_on, wgpu's futures | park loop; an early wake leaves the token | keep; settled over pollster |

#### Statics

| Site | Verdict |
|---|---|
| `primitives/identity/texture_id.rs:23`, `primitives/text/text_epoch.rs:15`, over `common/id_counter.rs:9` `AtomicU64` | keep: a handle carried to another host must not collide; Relaxed `fetch_add` is right for uniqueness |
| `effect/stock/mod.rs:25` `LazyLock<StockEffects>` | keep; settled, immutable |
| `common/tracy.rs:74` `AtomicUsize` | keep: only under the Tracy feature, whose frame names are process-global |
| `platform/macos.rs:206` extern static | keep: libdispatch's own |
| `gpu/test_gpu.rs:43,176,178` `AtomicU64`, `static PROCESS: Mutex`, `atexit` | internals and tests only; keep, its doc gives the reason and what was refused |

`Rc::clone(ui.theme())` also stands in `tests` and the showcase. In the showcase, `Rc<RefCell<Cube>>`
is the shape `GpuView` asks for, and `Arc<AtomicU16>` in `ps/src/job.rs` is one worker's progress:
both stay.

No cycle exists: the stores hold no handle, the icon registry holds tables and no tokens, and a waker
holds the proxy, the log and its latch, none of which holds the waker's owner.

## Call graph

`[f]` runs every frame, `[p]` a painted frame, `[c]` is cold; `(new)` marks a changed step. No step
allocates in a warm frame. Only device, surface and thread calls do I/O.

```text
WinitHost::window_event(..)                                                    host/winit
├─ Window::on_window_event ─ Translator::translate ─ WindowFrames::on_input    an event
│  └─ Input::on_input(InputEvent) -> InputDelta
│     ├─ InputQueue::admits(..) -> bool        waits while an event of this frame reads the old state
│     └─ apply
│        ├─ on_pointer_moved ─ Pointer::move_to(Vec2) -> [bool; N] ─ InputQueue::note_capture
│        └─ on_pointer_pressed ─ Cascade::hit_test_press ─ Focus::press(next, pressed, &Cascade)
├─ Focused(true), CursorEntered, Moved, ScaleFactorChanged ─ SystemFacts::invalidate
└─ RedrawRequested ─ WinitRuntime::draw(WindowSlot) -> Result<(), WinitHostError>    [f]
   ├─ recover(..) -> Result<(), WinitHostError>                                [c] [I/O: GPU]
   └─ WindowSet::run(slot, frame)
      ├─ Window::frame<T: App>(..) -> Option<RanFrame { leads (new), .. }>
      │  ├─ SystemFacts::read(&impl FactsSource, inner, scale, minimized) -> FrameFacts [I/O: window system]
      │  ├─ WindowSurface::prepare(&Gpu) -> Prepared
      │  ├─ HostDevice::frame(..) -> CpuFrame
      │  │  ├─ WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame { leads, .. }
      │  │  │  ├─ open_frame ─ OverlayMarks::outlives ─ FrameRuntime::take_frame_plan -> FramePlan
      │  │  │  ├─ record_frame                                      unless PaintOnly
      │  │  │  │  ├─ warmup                                         [c]
      │  │  │  │  ├─ App::record(WindowToken, &mut Ui)              once, twice on an action or a relayout
      │  │  │  │  ├─ Forest::post_record, LayoutEngine::run, CascadeEngine::run
      │  │  │  │  └─ finalize_frame ─ Input::settle ─ Focus::reconcile
      │  │  │  └─ close_frame ─ DamageEngine::compute | compute_paint_only
      │  │  └─ WindowFrames::build_paint(..) -> CpuFrame
      │  │     ├─ PresentFacts::path(plan, || promote_share(..)) -> PaintPath
      │  │     └─ Frontend::build, RenderStream::plan_cutouts                                 [p]
      │  └─ Window::present(..) -> FramePresent
      │     ├─ WindowSurface::acquire -> Acquired                                             [p] [I/O]
      │     ├─ HostDevice::submit ─ WindowFrames::submit ─ WgpuBackend::submit                [p] [I/O: GPU]
      │     │  ├─ Backdrops::prepare ─ slot_for ─ AtlasPool::allocate -> Result<_, AtlasError>
      │     │  │  └─ Full, Oversized ─ acquire_scratch
      │     │  │     AtlasPool::allocate ─ PageList::evict_for(.., GRACE_FRAMES), grow, evict_for(.., 0)
      │     │  ├─ TextBackend, IconBackend::prepare_batch, AtlasTextures::commit, passes
      │     │  └─ AtlasPool::end_submit, RenderStream::expire_canvases
      │     └─ PresentSchedule::after -> PresentDecision
      └─ if it leads: Window::follow on every other window ─ FrameRuntime::request_follow

about_to_wait                                                                  idle
├─ WinitRuntime::repaint_on_shared_change ─ LoadEpochs, settings ─ WindowSet::follow_all
└─ WindowSet::wake(Instant) -> Option<Instant> ─ request_redraw

any thread: Waker::wake ─ WakeLatch ─ UserEvent::Repaint
└─ main thread: Window::ask_frame ─ FrameRuntime::request_repaint ─ next = Immediate

WinitRuntime purge ─ WgpuBackend::purge_atlases
├─ commit_atlases(RowUpload::Skip)                                             [c] [I/O: GPU]
└─ at most PURGE_ROUNDS_MAX: PageList::purge, commit_atlases(..)

in one record, a widget at a time
├─ Scroll::show ─ Viewports note ─ reveal, inner scrolls first ─ keys where innermost ─ body
├─ TextEdit::show
│  ├─ TextEdit::in_session(&Ui, WidgetId) -> bool
│  ├─ InputPass::run ─ TextProbe::hit(Vec2) -> TextPos, caret(TextPos) -> Caret, row_range
│  ├─ Editor::show_menu ─ ViewState::roll_session
│  └─ TextProbe::selection_rects ─ PaintInput::record
├─ DragValue::show ─ show_editing ─ TextEdit::show, BoundNum::parse_from ─ StoreRule::snapped_whole
├─ ColorPicker::show ─ PickerBody::record ─ apply(&mut PickerState, &mut RgbaF32, Writes) -> PanelEdits
├─ Popup::show ─ OverlayScope::claim, record ─ arrow_entry ─ Ui::enter_focus_by_key
└─ DockView::show ─ scan ─ TabCarry::follow, DockFocus ─ DockState::apply

test seams
├─ Harness::{frame, step} ─ deliver_held_input ─ drive ─ run_frame -> RecordedFrame
├─ Harness::on_input(InputEvent) -> InputDelta                  notes a press, its place and its time
├─ Harness::capture ─ run_frame
├─ HarnessSession::play ─ driver::play ─ Locate::find_all -> Result<(), LocateMiss>
│                                       ─ Type: TYPED_AT_ONCE characters, then settle
├─ HarnessSession::shot ─ deliver_held_input ─ one frame ─ Result<_, PlayError>
└─ Ui::inspect                                                  panics inside a record (new)
```

## Module layout

The stated order of modules holds and does not change; a script over shipped imports found no edge
against it at depth 1, in `primitives` or in `gpu`. Three circles tie modules that are meant to be
read apart, and the moves cut them:

```text
host::winit                 window_set → window → frame_present            (MG1: was window ⇄ window_set)
                            system_follow → platform → system_report       (MG2: was platform ⇄ system_follow)
gpu::pipeline::effect_pipeline   mod → wgpu_effect_store → effect_device   (MG3: was mod ⇄ store)
```

New files, by the batch that makes them:

```text
src/common/keyed_slab.rs                              KeyedSlab                            DU2
src/gpu/resource/color_pass.rs                        begin                                DU7
moves
src/host/winit/frame_present.rs                       FramePresent                         MG1
src/host/winit/system_report.rs                       SystemReport, DesktopSettings        MG2
src/host/winit/winit_host_builder.rs                  WinitHostBuilder                     HW-12
src/host/offscreen/offscreen_host_builder.rs          OffscreenHostBuilder                 NEW-1
src/gpu/pipeline/effect_pipeline/effect_device.rs     EffectDevice, EffectTarget           MG3
src/gpu/backdrop/spectrum_tables/                     SpectrumTables                       MG9
src/theme/theme_walk.rs                               ThemeWalk and its parts              MG6
src/theme/float_material.rs                           FloatMaterial, MaterialRefusal       MG7
src/scene/tree/grid_def/                              GridDef                              MG8
src/scene/id_recipe.rs                                IdRecipe and its parts               SC-8
src/primitives/effect/backdrop_reach.rs               BackdropReach                        PC-12
src/text/{placed_glyph, run_placement, subpixel_origin}.rs                                 MG10
src/widgets/text_edit/edit_action.rs, src/widgets/glyph.rs, src/input/scopes.rs            WT19, NEW-2
gone: src/scene/bar_geometry.rs, src/text/render.rs
```

The other circles each stay inside one concept, as `AGENTS.md` states for `shape`, `layout` and `text`.

## Decisions

Written as design-document entries. Each goes to the `AGENTS.md` of its subsystem when its item lands.

- **A text position holds its side.** Which of its two places a byte at a wrap names is part of the
  position, as Flutter's `TextAffinity`
  ([getWordAtOffset](https://api.flutter.dev/flutter/rendering/RenderEditable/getWordAtOffset.html))
  and Parley's cursor ([source](https://docs.rs/parley/latest/src/parley/editing/cursor.rs.html)).
  Refused: a side beside the byte in the edit state, which a writer can forget; cosmic's `hit` and
  `cursor_position`, which work a glyph at a time and leave out the side.
- **A field's edit menu is part of its session.** As Qt's `QLineEdit`, which does not finish an edit
  when focus goes to its own popup
  ([source](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qlineedit.cpp)).
- **A commit is a value that differs from the one its gesture began at**, for every widget that
  answers `ValueResponse`. `TextEdit` keeps committing each session, changed or not, as a caller may
  act on the confirmation. Refused: a shared commit type, as "differs" is another question in each
  widget; what they share is one test.
- **The visual tests that need no golden join the gate**, if they fit its time; the goldens stay by
  hand. Refused: the whole suite by hand, which leaves the damage oracle unrun.
- **The public names follow the rules `AGENTS.md` states**, and are renamed where they do not, in a
  batch of their own: `desktop_pos`, `ScreenshotError`, `set_time`, `Palette::stock`,
  `scroll_notches`. Refused: a noted exception for each.
- **An error the device, the system or a host adds cases to is `#[non_exhaustive]`**; one that says
  which of palantir's own rules an input breaks is exhaustive, so a caller's match shows a new rule.
  Refused: the mark on none, with which each new device failure breaks every caller's build.
- **A type a root method returns is at the root**, `AnimatedLook` with it. What only a root trait's
  methods name, for those who implement it, stays in `palantir::widget`.
- **The list of allowed abbreviations holds the common words the crate uses**, `len`, `iter` and
  `params` among them; the rare ones are spelled out. Refused: renaming some 4000 sites, std's own
  words among them.

Nothing waits for an answer: the changes to the public API, the looks and the behavior that these
decisions name are approved.

# Part 2: Plan

Batches run in this order, most impactful first, each after what it needs. Each leaves the build and
the tests green, and ends with the gate of `AGENTS.md`; a rendering change also with `cargo visual`,
and a public one with `cargo drive surface`. Whoever addresses an item deletes it. A decision that an
item makes goes to the `AGENTS.md` of its subsystem in the same commit.
A choice an item marks *Decided* is settled.

The `before` baselines a timing item compares with are criterion's, in the target folder of the apple
host, and `tmp/look/before` holds the shots: `sh tmp/look/run.sh after before` makes them again and
compares. Benches run on an idle machine, one at a time, by the rules of `ps/benches/AGENTS.md`.

## Batch 14: one structure once

Files: `src/common/`, `src/gpu/`, `src/shape/`, `src/scene/node/`, `src/widget_core/`, `palantir-derive/`

- [ ] **DU2: The map-plus-slab of a pool tenant is written three times.**
  - **Where and what:** raster_atlas/mod.rs, cutout_placements/mod.rs and backdrops/mod.rs each keep `FxHashMap<K, SlabKey>` beside a `GenSlab` whose entry repeats `K`, with the same eviction drain and about ten `expect`s for one invariant. A lookup stays one hash and one index, so the glyph path does the same work. It is worth it: the invariant gets one owner.
  - **Target:** src/common/keyed_slab.rs:
    (Declared in the proposal.)
    `RasterAtlas<K>` holds `KeyedSlab<K, AtlasSlot>` (its `RasterEntry` and `Slab` go; `retire_unplaced` becomes a free fn over the slab, borrowed apart from the wheel); `CutoutPlacements` holds `KeyedSlab<CutoutKey, PlacedTable>` with `key` gone from the entry; `Backdrops` holds `KeyedSlab<ResultKey, Kept>`, whose `file` is `get_mut` else `insert`, as `RasterAtlas::insert_unplaced` is an `insert`: neither's value names its slot. `retain`'s closure releases the pool's item before it answers false, as today. Trap: `remove_slot_if` must compare the handle, not only the slot, as a slot is reused before the drain.
    - Test once: a value replaced in its slot is left alone by an eviction that names the old one; a removed key's slot is taken by the next insert, and the old key finds nothing. The owners' eviction tests stay; tests that read `cache` use `contains`/`len`.
  - **Then:** `cargo bench-all -- '^atomic/(text_atlas|encoded_cache)/' --baseline before`. Slower past the noise refutes `KeyedSlab` for `RasterAtlas`; the other two owners still take it.

- [ ] **DU7: The color-only pass descriptor is spelled out in six places.**
  - **Where and what:** blit_pipeline/mod.rs:76, staging_target.rs:65, backdrop_blur/mod.rs:1034, cutout_tables/mod.rs:165, move_draw.rs:211 and `begin_load_pass` (wgpu_backend/mod.rs:1329), which sits last in `gpu`'s order. They differ in label, view and load op. The main pass (:974) takes timestamp writes and stays.
  - **Target:** src/gpu/resource/color_pass.rs, before every caller in the order (`texel` is geometry, so not there): `/// Begin a pass over `view` alone that stores what it draws.` `pub(crate) fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, label: &str, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e>`, called `color_pass::begin`. Delete `begin_load_pass`; the test clear in test_gpu.rs:101 and the passes without timestamps in tests take it too. The blit's comment on why it clears stays at its call. No new test.

- [ ] **SH-4: `CurvePath` keeps an authored form only its lowering reads, with a second test for "no length".**
  - **Where and what:** `record_curve` (src/shape/record_store/mod.rs:209) is the one reader, of `bezier()` and `point().is_some()`; `BezierGeometry::place` repeats the four-point test on the mapped points. No test names `CurvePath`. `vec2::approx_eq` is already const.
  - **Target:** `pub struct CurveShape { pub(crate) bezier: CubicBezier, pub(crate) placement: PointPlacement }`; delete `CurvePath`. In src/primitives/geometry/cubic_bezier/mod.rs: `pub(crate) const fn of_line(a: Vec2, b: Vec2) -> Self` (per axis `third = (b - a) / 3.0`, `a + third`, `b - third`), `pub(crate) const fn of_quadratic(q: QuadraticBezier) -> Self` (the `2.0 / 3.0` formula per axis; `From` calls it), `pub(crate) const fn is_point(self) -> bool`. `record_curve` tests `bezier.is_point()`, and `place` tests the mapped cubic by it: two calls stay, as a fit can shrink a curve to a point. The three constructors stay `const fn` and validate the authored points first. Same operations in the same order, so no bit moves; `curves_lower_to_a_cubic_and_its_tight_bbox` holds it. Add to it `is_point`: true for four points within EPS, false with one pull 2·EPS off.

- [ ] **CM-2: The derived `Soa::insert` has no caller that ships, and it is unsafe code.**
  - **Where and what:** read every `.insert(` receiver in shipped code; none is a Soa type (mesh, effect, quad and image draw rows, `NodeRecord`).
  - **Target:** delete `insert` from palantir-derive/src/soa.rs:207-229 and its name in the SAFETY comments. Tests: src/renderer/render_buffer/mesh_draw_row.rs pushes `row(2)` then `row(3)` where it inserted; its growth test does 500 pushes, a clone (500), an extend by rows 2000..2500 (1000), a push on the clone (501), and compares the first 500 of both; `an_insert_past_the_last_row_is_refused` goes. src/gpu/pipeline/quad_pipeline/cutout_plan/tests.rs:350 builds the first shadow's stream, pushes `fill()`, extends with the other two shadows.

- [ ] **SC-5: `default_id` is split over two functions that each test the id.**
  - **Where and what:** src/widget_core/configurator.rs:51,296; `Widget::fill_id` (widget/mod.rs:451) has that one caller. `has_auto_id` is also read at radio_group/mod.rs:397, so it stays.
  - **Target:** delete `fill_id`; `pub const fn default_id(&mut self, id: WidgetId) -> &mut Self { if self.has_auto_id() { self.id(id); } self }`, with the parameter type it has today.
  - **Public API:** none (same signature and behavior)

- [ ] **SC-6: `at_most` repeats `Size::min`.**
  - **Where and what:** src/scene/node/mod.rs:371, one use at :153. The only difference could be a NaN, and `check_min_size` asserts `is_length` first. `Size::min` is `const` (primitives/geometry/size.rs:87).
  - **Target:** `Some(max) => value.min(max)` at :153; delete `at_most`. `themed_bounds_yield_to_authored_ones` (node/tests.rs:212) covers it unchanged.

## Batch 15: tests and lints

Files: `clippy.toml`, `src/golden/`, `src/common/sync.rs`, `src/widgets/tests/`, the test files named, `ps/tests/`

CM-4 asks for one `UPDATE_GOLDEN=1` run after it.

- [ ] **SW3: 60 of the visual suite's 117 tests need no golden, and no gate or CI lane runs them.**
  - **Where and what:** 117 tests: 56 golden fixtures, the golden-name check and 60 others. Neither `gate-test` nor ci.yml names `visual`. AGENTS.md:236 gives the reason, "Goldens are local to an adapter", which does not cover the 60, the damage oracle among them.
  - **Target:** `#[ignore = "its golden is local to an adapter: cargo visual"]` on the 56 golden tests and the golden-name check; `--test visual` in `gate-test`; the `visual` alias ends in `-- --include-ignored`, after which a filter still works. `an_offscreen_frame_records_its_window_commands` reads no pixel and moves to src/host/offscreen/tests/mod.rs. AGENTS.md:236 says which half the gate runs.
  - **Measured on CI (2026-12-23):** all pass on each system, none needs a tolerance. On software adapters they take 6.0 s on Linux and 41 s on Windows, and 6.8 s on macOS, beside a `gate-test` of 31, 111 and 34 s there. On a GPU of a person's machine they take 0.35 to 2.9 s.
  - **Decided:** the gate takes them on every system, as it is one chain and the suite holds the only check that a partial repaint equals a full one, pixel for pixel, at 42 s more of an 8-minute job on the Windows runner, past the 30 s rule there alone. Refused: a Windows lane without them, a second gate to keep.

- [ ] **SW11: the visual suite repeats small helpers.**
  - **Where and what:** the 2 x 2 image stands three times in ps/tests/visual/fixtures/turn.rs; the tolerance block in shadow.rs:498, :901 and in shapes.rs:509-519; `settled_frame(0, ..)` is `frame(..)`; `size(X)` after `new(X)` changes nothing, also at ps/tests/visual/main.rs:64.
  - **Target:** `fn four_colors(h: &VisualRig) -> ImageHandle` in turn.rs. In goldens.rs `#[track_caller] pub(crate) fn assert_within(name: &str, actual: &Image, expected: &Image, levels: u8)`: `assert_same` when the largest channel difference is over `levels`, which always fails then and writes the diff; each of the three sites passes the bound it asserts today, and `channel_deltas` moves to goldens.rs as its private helper. Drop the no-op `size` calls; `frame` for `settled_frame(0, ..)`.

- [ ] **CM-3: The float bans miss glam's `sin`, `cos`, `sin_cos` and `to_scale_angle_translation`, and the lock bans `RwLock::try_*`.**
  - **Where and what:** glam 0.34.3 `f32/vec2.rs:819,826,833` call `math::{cos,sin,sin_cos}`, and `f32/affine2.rs:263` calls `math::atan2`. No caller in `src` today.
  - **Target:** clippy.toml `disallowed-methods` adds `glam::Vec2::sin`, `glam::Vec2::cos`, `glam::Vec2::sin_cos`, `glam::Affine2::to_scale_angle_translation` with the reason text of the entries beside them, and `std::sync::RwLock::try_read`, `std::sync::RwLock::try_write` with that of `RwLock::read`.

- [ ] **CM-4: One adapter record covers a whole golden folder, but an update rewrites it for the goldens it touched alone.**
  - **Where and what:** src/golden/mod.rs:270-303. Users: ps/tests/visual/{goldens.rs:20,golden_name.rs:117} only; the goldens are gitignored.
  - **Target:** a record per golden, `golden/<name>.adapter`, written by a plain `fs::write` beside the image. `fn check_adapter(&self, name: &str, on_mismatch: OnMismatch)`: with an adapter set, a golden that exists with a record that is missing or differs panics under `Fail`, naming the stored adapter or that none is stored, and under `Rewrite` writes the record; a new golden writes both. Delete `ADAPTER_FILE`, the staging in `write_sidecar` and the race half of its test, as one file has one writer. `orphans` also lists an `.adapter` no golden claims. Test `goldens_record_and_hold_their_adapter`: write `a` and `b` on "GPU A"; on "GPU B" rewrite `a` alone; `a` then passes on B, and `b` still panics with `written on adapter "GPU A"`.
  - **Public API:** behavior only: `Goldens::with_adapter` holds each golden to its own adapter (its doc says so)
  - **Needs:** one `UPDATE_GOLDEN=1` run of the visual suite after it lands

- [ ] **CM-6: The poisoned-lock test claims every call and checks one.**
  - **Where and what:** src/common/sync.rs:59-93; `panic_probe::{caught, assert_panics_with}` already do what its `panic_message` does.
  - **Target:** drop `panic_message`. The wait case needs no sleep: the main thread holds the guard; a `common::thread::spawn` thread runs `panic_probe::caught(|| { let _held = lock; wake.notify_all(); panic!() })`, which can take the lock only once the main thread's wait has released it; the main thread asserts `assert_panics_with(POISONED, || drop(wake.wait_timeout_while_unpoisoned(guard, Duration::from_secs(30), |_| true)))`, then that `lock_unpoisoned` panics with `POISONED` too.

- [ ] **CM-7: The `ThemeWalk` derive test leaves out two of its five walks.**
  - **Where and what:** palantir-derive/src/theme_walk.rs:91.
  - **Target:** add `"each_press ("` and `"each_material ("` to its list.

- [ ] **SC-4: The setter tests leave out four settings, and the node bit-packing table three.**
  - **Where and what:** src/widget_core/widget/tests.rs:72,136 never set `tab_stop`, `arrow_focus`, `tab_idx`, `input_scope` (getters widget/mod.rs:574-594, setters configure.rs:294-330). src/scene/node/tests.rs:11 packs flags but not `set_arrow_focus`, `set_key_filter`, `set_blocks_below` (scope bits 10-19, NOT_TAB_STOP 20, arrow 21-22, blocks 23).
  - **Target:** the setter test adds `.tab_stop(false).arrow_focus(Axis::Y).tab_idx(-3).input_scope(KeyFilter::TEXT_FIELD).disabled(true)`, sets the transform by `.transform(transform)`, not by `widget.node.transform =`, and takes `ClipMode::Rect` for the clip, so each differs from its default; it reads each back. The defaults test adds `tab_stop() == true`, `arrow_focus() == None`, `tab_idx() == 0`, `input_scope() == KeyFilter::NONE`. The node table gets three columns, read back by `arrow_focus()`, `key_filter()`, `blocks_below()`; the all-set row uses `Some(Axis::Y)`, `KeyFilter::ALL`, `true`, and every other row their defaults, so a bit that leaks into a neighbor shows.

- [ ] **DU3: Tests copy the sRGB transfer, the seeded generator and seven fixtures.**
  - **Where and what:** the seed changes, replayed: fill_item gives 1135 mixed cases (needs > 200) and no order mismatch in 4000; pruning keeps 73 of 400 (needs < 350).
  - **Target:**
    - `srgb_reference::decode` loses its clamp, and src/primitives/paint/material/tests.rs:472 clamps its argument to 0..=1. src/gpu/backdrop/tests/mod.rs:71-88 uses `srgb_reference`, the x255 and its clamp kept there. srgb_transfer/tests.rs:5 `reference` is `srgb_reference::decode(c) as f32`, and its threshold test uses `srgb_reference::encode(t) * 255.0`.
    - Hand-written generators become `SeededRng`: src/scene/seen_ids/tests/mod.rs:251 (same sequence), src/layout/fill_item/tests.rs:122 (seed 0x5DEE_CE66_D1CE), src/renderer/frontend/composer/tests/pruning.rs:531 (seed 0x2545_f491), and src/primitives/paint/image/tests.rs:326 (`next() as u32` for its bytes).
    - `ctrl_press`, `ctrl_shift_press` (text_edit/tests/mod.rs:105) replace the literals at word_nav.rs:120-128 and apply_key.rs:125.
    - `BackdropKey::fixture(i: u32)` (owner "backdrop", shape `i`) in backdrop_key.rs's test internals serves backdrop_captures/tests.rs:34, backdrops/tests.rs:34 and `BackdropRow::fixture` (backdrop_row.rs:110). damage/tests/backdrops.rs:95 keys by owner and stays.
    - `CutoutPlan::code_at(page, x, y, side)`, `#[cfg(test)]`, in cutout_plan/mod.rs's internals (:682) serves cutout_placements/tests.rs:21 and cutout_plan/tests.rs:66.
    - `pub(super) fn hue_gap` in src/primitives/color/tests.rs replaces okhsv/tests.rs:79 and color_coords/tests.rs:103.

- [ ] **DU4: Tests that repeat another test's case.**
  - **Where and what:** each pair read side by side.
  - **Target:** in src/widgets/scroll/tests/bars delete presence.rs:170 `both_axes_overflow_emits_two_thumbs` and gutter.rs:17 `vertical_overflow_reserves_bar_thickness_on_inner`, whose cases :192 and gutter.rs:100 hold. src/gpu/backdrop/tests/mod.rs:272,323 become one host and one table: `(max 0.1 -> white 0.14998779296875, black 0.1)`, `(min 0.3 -> 0.6, 0.2500244140625)`, `(neither -> 0.6, 0.1)`. src/widgets/text_edit/tests/theme.rs:12,124: one table over text font 22 at 2.0 and a field override of 24 at 3.0, `(22, 44)`, `(22, 44)`, `(24, 72)`. src/scene/tree/tests: delete `child_hash_does_not_affect_parent_hash` from node_hash.rs, and subtree_hash.rs:42 asserts `.node` equal and `.subtree` different.

- [ ] **DU5: Tests that cannot fail, or compare with a range.**
  - **Where and what:** the thumb's offset is rounded to whole pixels, half away from zero (scrollbars_def.rs `thumb`, `.fast_round()`), so they are whole numbers.
  - **Target:** (hand-derived):
    - src/widgets/scroll/tests/bars/geometry.rs:259: the thumbs' y is `[13.0, 25.0, 38.0, 50.0]` at height 50.
    - Delete the test at src/layout/tests/no_overlap.rs:239 with its `chrome_section` and the imports only it uses (`ContentHash`, `RgbaF32`, `Corners`, `Border`, `Chrome`, `Paint`, `Shadow`); its two grids are held to exact values at :68, :120 and :183.
    - Delete the tests mod of src/layout/counters.rs. src/damage/tests/transforms.rs:59: drop the inequality.
    - src/damage/tests/shapes.rs:150: region `== [Rect::new(0.0, 0.0, 50.0, 50.0)]`; :575 `== [snap_rect]`.
    - src/widgets/color_picker/tests.rs:236: `(r, g, b) == (30, 0, 255)`.
  - **Needs:** a value that fails on the first run is derived again, not pasted

- [ ] **DU6: The scroll-bar tests build one scene by hand in each file.**
  - **Where and what:** src/widgets/scroll/tests/bars/*.rs.
  - **Target:** `pub(super) fn boxed(ui: &mut Ui, scroll: Scroll<'_>, content: Size)` in bars/support.rs: a root vstack, `scroll` with id "scroll" at 200 x 200, one leaf of `content`.
  - **Needs:** DU4

- [ ] **WR-8: The theme-file sweep draws no segment, menu bar, translucent picker or disabled swatch.**
  - **Where and what:** theme_file_values.rs's scene; `disabled_veil` is drawn only for a disabled swatch or value area.
  - **Target:** the scene adds a second `RadioGroup` with `.look(RadioLook::Segment(None))`, `MenuBar::new().id_salt(..).show(ui, |bar| { bar.menu("File", |_| {}); })`, a `ColorPicker` with `.alpha(true)` over a color of alpha 0.5, and a `ColorSwatch` with `.disabled(true)`.
  - **Needs:** watch the test's time against the one second a test may take

- [ ] **WR-9: Which constructors take the call site as their id is checked for a few widgets.**
  - **Where and what:** a macro that expands each constructor twice would prove nothing: an expression expanded twice has one `Location`.
  - **Target:** in src/widgets/tests/widget_core.rs, a table of one expression a row: take the recipe, `let IdRecipe::Scoped(ScopedRecipe::Auto(at)) = w.configure().widget.ident.recipe() else { panic!() }`, assert `at.file() == file!()`; without `#[track_caller]` it names the widget's own file. Rows: `Block`, `Button`, `Checkbox`, `ColorButton`, `ColorField`, `ColorPicker`, `ColorStrip::{hue,alpha}`, `ColorSwatch`, `ComboBox::{new,labeled}`, `DragValue`, `EditableLabel`, `Expander`, `GpuView`, `Grid`, `MenuItem`, `MenuSeparator`, `MenuBar`, `Modal`, `Panel::{hstack,vstack,stack,wrap_hstack,wrap_vstack,wrap_stack,zstack,canvas}`, `Popup`, `ProgressBar`, `RadioGroup`, `Scroll::{vertical,horizontal,both}`, `Separator::{horizontal,vertical,along}`, `Slider`, `Spinner`, `Splitter::{row,col,along}`, `Switch`, `TabStrip`, `TabbedView::{new,labeled}`, `Text`, `TextEdit::{new,buffered}`; `Menu::at` too if its recipe is `Auto`. Those that derive their id from an argument stay out: `DockView`, `PopupTrigger::on`, `Tooltip::on`, `Menu::{for_id,context,below}`. Delete color_button/tests.rs:292; `auto_id_redirects_to_call_site` keeps the `auto_id` case alone.

- [ ] **WO8: the tooltip and popup placement tests repeat their fixtures.**
  - **Where and what:** `popup_near_bottom_flips_upward`, `popup_flip_reaches_cascade_not_just_layout` and `popup_placement_is_stable_across_frames` build one scene, 120 × 200 at (20, 280) on 400 × 300. dismissal.rs imports `Layer` at :10 and :127. The hovered `Response` literal is in six places in tooltip/tests.rs, not seven; `record_at_secs` in three.
  - **Target:** one placement test asserting on one scene: layout rect (20, 80, 120, 200), cascade rect min (20, 80), the same rect after a hover and a frame. `fn hovered(id: WidgetId, rect: Rect) -> Response` for the six. Leave `record_at_secs`: its three scenes differ. Drop the inner import.

## Batch 16: the showcase

Files: `palantir-showcase/`

- [ ] **SW2: `--shot --against DIR` into the same folder compares each picture with itself and overwrites the baseline.**
  - **Where and what:** `play` (ps/src/shot/mod.rs:277-291) writes `out/<name>.png`, then reads `against/<name>.png`; the default `out` is `target/shot`, and nothing compares the two folders.
  - **Target:** `ShotError::SameFolder(PathBuf)`, displayed as "the pictures would replace the ones they compare with in {path}; name another folder with --out". At the top of `play`, before the harness opens: `create_dir_all(out)`, then refuse when `against` canonicalizes to the same path as `out`; an `against` that does not exist is not the same folder. Test, in `a_shot_compares_with_an_earlier_run`: play with `out` and `against` both `first`: `SameFolder`, and `first/view.png` keeps its bytes.

- [ ] **SW4: closing a chip left of the selected one selects another layer.**
  - **Where and what:** ps/src/pages/tabs.rs:178-182 only clamps `picked`. Open [0,1,2,3], picked 1; close slot 0: [1,2,3], picked 1 is layer 2, though layer 1 is open. `TabbedView` handles it through `reindex::after_removal`, which is `pub(crate)`.
  - **Target:** `fn close_layer(&mut self, slot: usize)` on the page's `State`, beside `apply`: return if one is open; remove; `if slot < self.picked || self.picked == self.open.len() { self.picked -= 1; }`, the same answers as `after_removal`. Test from `[0,1,2,3]`: picked 1, close 0: slot 0, layer 1; picked 3, close 3: slot 2, layer 2; picked 1, close 2: slot 1, layer 1; picked 1, close 1: slot 1, layer 2; the last chip stays.

- [ ] **SW5: the Shapes meshes and the roomy menu keep the colors of the scheme that showed first.**
  - **Where and what:** `retained_mesh` (ps/src/pages/shapes.rs:92-105) builds once with `k.swatch.*` in the vertices; swatches differ per scheme. `roomy` (ps/src/pages/overlays.rs:322) clones the theme once. The Materials page builds a `MenuTheme` from `ui.theme().menu.clone()` every frame inside the strict-zero allocation gate, so that clone allocates nothing.
  - **Target:**
    - overlays.rs: `let roomy = roomy_menu_theme(ui);` each frame; `State::roomy` goes. No held `Rc<Theme>`.
    - shapes.rs: `#[derive(Debug, Default)] struct HeldMesh { of: Option<Swatches>, mesh: Mesh }`; `fn retained_mesh(ui: &mut Ui, k: Kit, key: &'static str, build: impl FnOnce(&mut Mesh))` rebuilds into a new `Mesh` when `held.of != Some(k.swatch)`, then draws. A settled frame allocates nothing.
    - Test: a harness draws `retained_mesh` with the dark kit, then the light, then the light: `build` ran 1, 2 and 2 times.

- [ ] **SW6: the cross on the Materials page turns about a point 8 px off its own center.**
  - **Where and what:** `DemoCell` pads its body by `CELL_PADDING` (8), so the canvas is 204 wide; both callers pass `Vec2::splat(CELL)`, 220 (ps/src/pages/materials.rs:207, :231). The cross centers on 110 while `Spin::about_owner` turns about 102. effects/mod.rs:249 and :279 subtract the padding.
  - **Target:** `const INNER: f32 = CELL - 2.0 * CELL_PADDING;`; pass `Vec2::splat(INNER)` at both sites; `LIVE_BOX = Rect::new(22.0, 52.0, 160.0, 100.0)`, centered in 204. The local golden `ShowcaseMaterialsPage` is written again.

- [ ] **SW1: `bench-perf.sh` and three documented commands cannot build the bench.**
  - **Where and what:** ps/Cargo.toml:31-34 requires the package's own `internals`, which no default turns on; the dev-dependency turns on `palantir/internals`, another feature. A search for `--bench palantir` finds exactly four commands without it: ps/benches/bench-perf.sh:91, ps/benches/AGENTS.md:50 and :92, ps/benches/profiling.md:114. Every alias passes it.
  - **Target:** script: `--features "internals${FEATURES:+,$FEATURES}"`, which its own echo already prints. The three documented commands gain `--features internals`.

- [ ] **SW10: wrong words on four showcase pages and docs.**
  - **Where and what:** all four opened. "Jabackdropse" (ps/src/pages/text_input.rs:357); `Widget::key_pressed` listed where the code calls `shortcut_pressed` (ps/src/pages/custom_widget.rs:67, :163, against :262-265); "zero-blur" and "σ = 0" over blur 2.0 (ps/src/pages/shadows.rs); the sentence of `card` on `page_body` (ps/src/shell.rs:607).
  - **Target:** "Japanese"; ``api!(Widget::shortcut_pressed as fn(&mut Widget, &mut Ui, Key) -> bool)`` at both sites, as the setter takes `impl Into<Shortcut>`; `sharp` drops at blur 0.0 with the caption "sharp — no blur"; move "The page, on the window's ground: its header, a rule, then the active page's body." to `card`.

## Batch 17: comments and documents

Files: comments, doc comments, `AGENTS.md`, `.notes/PERF.md`; no code but CI-10's two braces

- [ ] **SH-5, AP8, PC-7: eight public or design comments say what the code does not do.**
  - **Where and what:** each site opened. Eight comment edits of one kind.
  - **Target:**
    1. src/shape/triangle.rs: the list of paints adds `EffectPaint` (its `PaintedBy` impl is in effect_paint.rs).
    2. src/effect/effect_source.rs:20-24: delete the first of the two copies of the paragraph; :25-29 stays.
    3. src/effect/contract.rs:24-25: "It follows the app's text, so a parse error's position reads in the app's text; WGSL declarations hold in any order." (the code is `format!("{wgsl}\n{contract}")`).
    4. src/shape/paint/lowered_material/mod.rs:79-81: a theme transition clamps its phase to 0..1 (src/ui/theme_transition.rs:175), so name "an app's own blend or spring, which may carry a lane past its range".
    5. src/primitives/input/interaction/input_delta.rs:3: "returned by `Harness::on_input` and `OffscreenHost::on_input`"; no `Ui::on_input` exists.
    6. src/widgets/grid.rs:59: as `Panel::chrome`: "Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses that."
    7. src/theme/menu/mod.rs:39: "[`Self::padding`] carves the gutter to the rows"; the padding is the theme's, not the chrome's.
    8. src/widgets/AGENTS.md:3-4: the cited section is titled "Public API", not "Public API design".

- [ ] **PG6: four comments state contracts the code no longer has.**
  - **Where and what:** all four opened: `Rect::from_min_max` is total, `Rect::intersect` answers `None` on NaN, `Corners` refuses an authored radius past the lane and saturates a derived one.
  - **Target:** src/primitives/geometry/urect/mod.rs:43-44 "A rect from two corners, the max exclusive; an inverted pair is the empty rect at `min`."; urect/tests.rs:151 drops the comparison with the float rect; rect/tests.rs:86 "`intersect` and `intersects` read a NaN as no overlap."; corners/mod.rs:15-16 "a radius past the lane's range is refused, a derived one saturates at 65504".

- [ ] **AP3: `padding`, `margin` and `content_margin` document a wider kind than they accept.**
  - **Where and what:** src/widget_core/configure.rs:123, :137, :414, :428 and src/widgets/scroll/mod.rs:283 say "length" or "offset"; `Spacing` refuses past 65504. `domain::is_length_lane` and `is_lane` are exported.
  - **Target:** padding, default_padding, content_margin: "Unless every edge is a [length lane](crate::widget::domain::is_length_lane)."; margin, default_margin: "Unless every edge is a [lane](crate::widget::domain::is_lane)." Add 70000.0 for each to the panic table test.

- [ ] **AP9: which errors are `#[non_exhaustive]` follows no stated rule.**
  - **Where and what:** marked: src/gpu/error.rs:11, :65, :130, src/host/winit/error/mod.rs:31, src/driver/error.rs:16, :111. The present marks do fit one rule, so no attribute has to move.
  - **Target:** one bullet in AGENTS.md, "Kinds of type", under Error: "An error whose cases the device, the system or a host adds to is `#[non_exhaustive]`; one that says which of palantir's own rules an input breaks is exhaustive, so a caller's match shows a new rule." One reason line on the four unexplained marks (`DeviceRequirementsError`, `GpuRequestError`, `SurfaceError`, `WinitHostError`).
  - **Decided:** state this rule; no attribute moves. Refused: marking the two driver errors alone, or none, where each new device or host failure breaks every caller's build. Price: darkroom's `DriverError::played` keeps its `other =>` arm.

- [ ] **TH-12: `Ui::set_scheme_theme` documents two different moments.**
  - **Where and what:** src/ui/mod.rs, third paragraph: "It applies at once to the widgets recorded after the call". Under a moving transition `WindowTheme::set` starts a run from the old theme and `shown` returns that blend, so this holds only where transitions snap.
  - **Target:** open the paragraph with "Where transitions snap, it applies at once to the widgets recorded after the call, and asks for a frame that records the rest under it." The list of when they snap follows unchanged.

- [ ] **GP8: Comments name things that do not exist.**
  - **Where and what:** each site read; `WORDS_GROUP` = 3 (src/effect/contract.rs:95) and the gradient rows are in the frame group; `vs_shadow` calls `palantir_template_vertex`.
  - **Target:** quad_pipeline/shadow.wgsl: delete the repeated line at :172; `ShadowQuad` -> `ShadowInstance`; "the inverse of `turned`" -> `palantir_turned` (:276). curve_pipeline/shader.wgsl:39: `gradient.wgsl` -> `gradient_lut.wgsl`. pass_recorder/mod.rs: slot 3 is "an effect's parameter words". composer/template_shape.rs `drop_shadow`: delete "A shadow draws through the blurred-box family, not the template."

- [ ] **GF5: Notes and comments still describe wgpu 30.**
  - **Where and what:** `Queue::present_with_damage` is public in wgpu 31 and "the texture must still contain the whole frame". `Buffer::map` (wgpu-core resource.rs:1118) holds the `map_state` lock across the whole map, which closes the race the test's comment names. In 31 a debug group still copies its label and pushes two commands (render.rs:4364); `as_hal_mut` still sets `EncodingApi::Raw`; `get_order` is unchanged.
  - **Target:** .notes/PERF.md "The partial frame's copy-out": "only buffer age, which wgpu does not expose, would let it write less; its `present_with_damage` still asks for the whole frame". map_state.rs: `headless_test_gpu()`, and the comment's second paragraph deleted. Drop "30" from device/gpu.rs:173, device/power_preference.rs:18, debug_marker.rs:4 and frame/gpu_timings/mod.rs:28; the claims stand.

- [ ] **DU12: A comment says something untrue.**
  - **Where and what:** src/primitives/input/keyboard/key_text.rs:127 against `CAPACITY = 14` at :9.
  - **Target:** "three fit in 14 bytes".

- [ ] **HW-10: a module doc does not say what the errors are of.**
  - **Where and what:** src/host/winit/error/mod.rs, line 1.
  - **Target:** ``//! What running a [`WinitHost`](crate::WinitHost) and reaching it through a handle report.``

- [ ] **HD-13: two host doc lines are out of date.**
  - **Where and what:** src/host/host_options.rs:1 says "both host builders"; the winit builder and, through the headless settings, the offscreen and harness builders take it. `OffscreenHost::wait_for_wake` (src/host/offscreen/mod.rs) does not say what its `bool` means.
  - **Target:** "the settings every host builder takes, so they read and apply them alike"; and on the method: "real time; whether a wake waits for the next frame."

- [ ] **LA7: Four comments contradict the code.**
  - **Where and what:** each opened and compared.
  - **Target:** grid/arrange.rs:25 `track_state.total_used` becomes `TrackSlot::total`; tests/fill_propagation.rs:64 and :163 say a Hug axis passes INF, but ZStack offers its inner extent on a Hug axis too, so say that; counters.rs:26, `kept_runs` accumulates and is not reset; cache/bench.rs:240 `refresh_snapshots` becomes `refresh_desc_by_id`.

- [ ] **WS-14: Dock and scroll comments that state what no longer holds.**
  - **Where and what:** `DockState::load` checks a `DockLayout`, nothing deserializes a `DockState`; `check_canonical` tests depth against `DockPath::CAPACITY` (7), not against `with_max_depth` (default 4), and `a_layout_deeper_than_the_default_cap_loads` holds it; in scroll_state.rs near :306 the anchor is set only on `drag.started()`, so nothing re-anchors within the drag.
  - **Target:** dock/error.rs:1 "What loading a `DockLayout` into a `DockState` refuses"; :8 "found in a dock layout as it loads"; `SplitNesting` doc "A chain of splits is deeper than a `DockPath` addresses, seven levels", its Display "splits nest deeper than seven levels", from the constant; scroll_state.rs "drop it: the bar moves again on the next press".
  - **Public API:** behavior only (one error message)

- [ ] **TX-11: `shape_truncated`'s doc names a result it no longer returns.**
  - **Where and what:** cosmic/mod.rs, doc above `fn shape_truncated(…) -> TextExtent`; `TextExtent` is `size` and `ink` only.
  - **Target:** delete "`intrinsic_min` is 0."

- [ ] **CM-8: Comments state what the code does not.**
  - **Where and what:** all sites read.
  - **Target:** clippy.toml:136 the comment names `Scale`, which lives in src/bench/kind.rs: move it to the criterion entries it explains. src/internals/hot_struct_sizes.rs:228: delete (`Chrome` is corners and a `Paint` of fill, border and shadow). src/common/executor.rs:47: "at least twice". palantir-derive/src/lib.rs:5 and palantir-derive/README.md:37: "text, press and material slots".

- [ ] **WT18: A test's doc sits on its neighbor.**
  - **Where and what:** tests/multiline.rs:95-97 describes `soft_wrapped_motions_move_by_visual_row`, which has no doc, on top of `vertical_moves_keep_a_goal_column`'s.
  - **Target:** move those three lines above `soft_wrapped_motions_move_by_visual_row`.

- [ ] **CI-10: a second bare block around the body of `narrowest_side`.**
  - **Where and what:** src/cascade/plane_cascade.rs:174-198, confirmed: the braces scope nothing.
  - **Target:** remove the braces and one indent.

## Batch 18: file moves only

One commit an item, `git mv` first, so each reads as a move. No behavior changes, and every exported
name stays but AP10's path. New files are declared private from the start.

- [ ] **MG1, HW-11: `window` and `window_set` import each other over `FramePresent` and `Paced`.**
  - **Where and what:** window/mod.rs:31,517-535,544-605; window_set/mod.rs:3; mod.rs:97.
  - **Target:** src/host/winit/frame_present.rs, `mod frame_present;` in winit/mod.rs, with `pub(super) enum FramePresent` and its methods, `resolve` and `held_until`. `impl Paced for Window` goes to window_set/mod.rs beside the trait; `Window::earliest_redraw_at` (:104) becomes `pub(super)`. Then `window_set -> window -> frame_present`. The test `due_deadlines_resolve_to_immediate_and_future_ones_stand` moves into frame_present.rs. `use` lines: window/mod.rs, window/tests.rs:6, window_set/mod.rs:3, window_set/tests.rs:4, winit/mod.rs:97.

- [ ] **MG2: Every platform file imports the type built on top of the platform.**
  - **Where and what:** `DesktopSettings` and `SystemReport` stand in system_follow.rs:24,34, which imports `platform`.
  - **Target:** src/host/winit/system_report.rs with both types, their docs and visibility unchanged; `mod system_report;`. `SystemFollow`, `Started`, `started`, `folded` and all tests stay. Sites: runtime.rs:16, user_event.rs:12, system_follow.rs (the import and its test import at :145), platform/{macos.rs:20, windows.rs:39, linux.rs:20, other.rs:9, desktop_watch.rs:24, desktop_portal.rs:11,97}.
  - **Needs:** the CI lanes of all three systems

- [ ] **MG3: `effect_pipeline` and its store import each other over `EffectDevice`.**
  - **Where and what:** effect_pipeline/mod.rs:41-259 before the file's own `EffectPipeline` at :266; no user of `EffectDevice` or `EffectTarget` outside this folder.
  - **Target:** src/gpu/pipeline/effect_pipeline/effect_device.rs, `mod effect_device;`, with `EffectDevice` (its two `impl`s joined), `EffectTarget`, `BLEND`, `INSTANCE_ATTRS`, `INSTANCE_LAYOUT`, the offset asserts, and the tests mod at :416, which tests this type alone. Sites: wgpu_effect_store/mod.rs:8, effect_pipeline/mod.rs's imports.

- [ ] **HW-12: `WinitHostBuilder` out of `winit/mod.rs`.**
  - **Where and what:** winit/mod.rs:164-283; the file's doc says it holds only what winit's lifecycle dictates. `WinitHost::builder` makes the builder from its fields.
  - **Target:** src/host/winit/winit_host_builder.rs, `pub(crate) mod winit_host_builder;`, with the struct, its `Debug` and its setters and `build`; the fields become `pub(super)` for `WinitHost::builder`. `AppFactory`, `Bootstrap`, `HostPhase` stay, visible to the child. The tests `builder_setters_override_the_defaults` and `the_later_of_title_and_window_wins`, with their `Inert` app, which nothing else uses, move with it. Sites: lib.rs:268, config.rs:3,15 (`super::winit_host_builder::WinitHostBuilder`).
  - **Public API:** none (same exported name)

- [ ] **NEW-1: `OffscreenHostBuilder` stands in `offscreen/mod.rs`, as HW-12's builder in its host's file.**
  - **Where and what:** src/host/offscreen/mod.rs:80-203, 122 of 504 lines; the third host has harness/harness_builder.rs. The rule: one major type per file.
  - **Target:** src/host/offscreen/offscreen_host_builder.rs, `pub(crate) mod offscreen_host_builder;`, with the struct, its `impl` and the gated `swapchain_present` (internals, :380); its fields become `pub(super)` for `OffscreenHost::builder`. `OffscreenTime` and `HostTime` stay, as the host runs on them. Sites: lib.rs:265, offscreen/mod.rs:367.
  - **Public API:** none (same exported name)

- [ ] **MG9: `gpu/spectrum_tables` serves `gpu/backdrop` alone.**
  - **Where and what:** the one import is backdrop/backdrops/mod.rs:35. effect/backdrop.wgsl:31 and effect/stock/glass.wgsl:28 name `spectrum_tables::SpectrumTables`, which stays true.
  - **Target:** src/gpu/backdrop/spectrum_tables/{mod.rs, tests.rs}, `mod spectrum_tables;` in gpu/backdrop/mod.rs. Sites: gpu/mod.rs:29, backdrop/backdrops/mod.rs:35, spectrum_tables/tests.rs:1, internals/module_order.rs:52 (out of `GPU_ORDER`), gpu/AGENTS.md:13.

- [ ] **PC-12: `BackdropReach` sits under the material paint, which never names it.**
  - **Where and what:** it holds `effect::lens::Lens` alone.
  - **Target:** src/primitives/effect/backdrop_reach.rs. Sites: primitives/paint/material/mod.rs:74 to primitives/effect/mod.rs, lib.rs:354, effect/{effect_source.rs:13, effect_registry.rs:22, stock/mod.rs:14, tests/mod.rs:46}, shape/paint/{capture_params.rs:10,115, lowered_material/tests.rs:11}, shape/record_store/tests/lowering.rs:18.
  - **Public API:** none (same exported name)

- [ ] **MG8: `GridDef` lives in `primitives` though only `scene::tree` holds it.**
  - **Where and what:** its doc calls it spans into a `Tree`'s arena; users are scene/tree/mod.rs:31 and scene/tree/rollup_inputs.rs:7 alone.
  - **Target:** src/scene/tree/grid_def/{mod.rs, tests.rs}, `mod grid_def;`. Sites: primitives/layout/mod.rs:10, scene/tree/mod.rs:31, scene/tree/rollup_inputs.rs:7, grid_def/tests.rs:2, the doc link at layout/drivers/grid/mod.rs:78. `GridDefId` stays in layout_mode.rs, which holds it.

- [ ] **SC-8: `id_recipe` sits under `scene::node`, whose doc says a node has no identity.**
  - **Where and what:** nothing in `scene::node` reads it.
  - **Target:** src/scene/id_recipe.rs, the `mod` line from scene/node/mod.rs:8 to scene/mod.rs. Sites: scene/node/id_recipe.rs:65, scene/forest.rs:13, scene/seen_ids/mod.rs:28,535, scene/seen_ids/tests/reference.rs:6, ui/mod.rs:80, ui/frame_stats_readout.rs:14, ui/window_frames/mod.rs:30, internals/layout_rig.rs:22, widget_core/configurator.rs:18, widget_core/widget/mod.rs:33,654, widget_core/widget/tests.rs:17.

- [ ] **SC-7: `BarGeometry` has a file of its own though only `ScrollbarsDef::thumb` makes it.**
  - **Where and what:** src/scene/bar_geometry.rs, 19 lines, built at scrollbars_def.rs:74 only.
  - **Target:** into src/scene/scrollbars_def.rs; delete bar_geometry.rs. Sites: scene/mod.rs:5, scene/scrollbars_def.rs:13,52,74, widgets/scroll/mod.rs:26,82, widgets/scroll/scroll_state.rs:14,119,321.

- [ ] **MG6: `ThemeWalk` and its parts out of `theme/mod.rs`.**
  - **Where and what:** theme/mod.rs:191-400 stands between `Theme`'s fields and its methods.
  - **Target:** src/theme/theme_walk.rs, `mod theme_walk;`, with `ThemeText`, `ThemeTextRef`, `ThemeWalk`, `no_theme_walk!` and the impls. The derive's paths become `crate::theme::theme_walk::...`: palantir-derive/src/theme_walk.rs:17,21,24,31,34,41,44,54,64 (:51 and :61 name `PressEffect` and `Material`, which stay), the doc at palantir-derive/src/lib.rs:75; `use` lines: theme/mod.rs, theme/tests/state_looks.rs:349, theme/tests/lerp.rs:25.

- [ ] **MG7: `FloatMaterial` out of `theme/metrics.rs`.**
  - **Where and what:** metrics.rs:131-215; five themes use it and read no metric through it.
  - **Target:** src/theme/float_material.rs, `pub(crate) mod float_material;`, with `FloatMaterial` and `MaterialRefusal`. Sites: lib.rs:416, theme/{mod.rs:66, color_picker.rs:13, menu/mod.rs:10, modal.rs:7, popup.rs:8, tooltip.rs:9}, theme/metrics.rs (its own `use`), theme/tests/{floors.rs:13, metrics.rs:14}. Darkroom imports it from the root (darkroom/src/gui/theme/mod.rs:31): unchanged.
  - **Public API:** none (same exported name)

- [ ] **WT19: `text_edit/action.rs` holds `EditAction`.**
  - **Where and what:** its siblings are edit_end.rs and edit_state.rs. Five `use` paths name it.
  - **Target:** src/widgets/text_edit/edit_action.rs. Sites: text_edit/mod.rs:3 (doc), :8, input_pass.rs:11, editor.rs:12, tests/mod.rs:2, tests/response.rs:238.
  - **Needs:** batches 5 and 6, which edit the same files

- [ ] **NEW-2: Two more files are not named after their type.**
  - **Where and what:** src/input/scope.rs holds `Scopes`; src/widgets/label_glyph.rs holds the trait `Glyph` and no "label glyph".
  - **Target:** src/input/scopes.rs (sites: input/mod.rs:17,31, its own test import at scope.rs:244); src/widgets/glyph.rs (sites: widgets/mod.rs:28, radio_group/mod.rs:28, radio_group/segment_option.rs:24, toggle_row/mod.rs:19).

- [ ] **MG10: `text/render.rs` holds four types and is named for none.**
  - **Where and what:** `RunPlacement`, `PlacedGlyph`, `GlyphRasterKey`, `SubpixelOrigin`; the crate has a `renderer`, which `render` reads as.
  - **Target:** text/placed_glyph.rs (`PlacedGlyph`, `GlyphRasterKey`, whose doc already says why no cosmic type crosses), text/run_placement.rs, text/subpixel_origin.rs. Sites: lib.rs:393, text/mod.rs:47 and its doc's two `[`render`]` links, text/cosmic/mod.rs:29, text/glyphs/mod.rs:12, text/tests/geometry.rs:6, internals/hot_struct_sizes.rs:75, gpu/raster/text_backend/{mod.rs:29, encode/mod.rs:11 and the doc at :26, encode/encoder.rs:13, encode/cache/mod.rs:22}.
  - **Public API:** none (same exported names)

- [ ] **AP10: `AnimatedLook` sits in `palantir::widget` though a root type's method returns it.**
  - **Where and what:** src/lib.rs:182; `WidgetLook::to_animated` (src/theme/look/mod.rs:76), and `WidgetLook` is at the root. AGENTS.md: an item sits in `widget` "only when no root-exported method takes or returns it".
  - **Target:** export `AnimatedLook` at the root and update its importers and API_SURFACE.md. `Configurator` and `Widget` break the same words and stay: extend the rule's exception with "or only a root trait's methods name it, for the trait's implementors".
  - **Public API:** the path `widget::AnimatedLook` becomes `AnimatedLook`
  - **Decided:** approved.

## Batch 19: visibility only

Files: about 40 `mod.rs` and source files, one word a line

After the moves. The compiler proves the list: a wrong entry does not resolve.

- [ ] **MG4: Modules are `pub(crate)` where only their parent's tree names them.**
  - **Where and what:** each confirmed by two resolvers (aliases, relative paths, `lib.rs` exports, serde strings, tests, benches). Doc links into private modules exist already (host_cpu.rs:19, text/mono.rs:40), and no `redundant_pub_crate` is on.
  - **Target:** `mod <name>;` for each of these 58:
    - `cascade::counters`, `damage::counters`, `layout::counters`, `common::flag_set` (its `#[macro_use]` stays)
    - gpu: `debug_marker`, `flag_names`, `spectrum_tables` (by MG9), `device::device_health`, `pipeline::runs`, `raster::raster_atlas::atlas_slot`, `wgpu_backend::display_frames`
    - host: `realtime_clock`, `winit::{config, frame_summary, owned_input_event, user_event}`
    - icons: `svg_facts`
    - input: `arranged`, `event_outcome`, `focus`, `input_queue`, `scope` (`scopes` after NEW-2), `watches`
    - layout: `depth_scratch`, `layout_scratch`, `measured`, `pass`, `plane_input`, `drivers::scrollbars`, `intrinsic::intrinsic_walk`
    - primitives: `color::{hsv, okhsv}`
    - renderer: `frontend::composer::compose_session`
    - scene: `node::{authored_gaps, gaps}`, `tree::{subtree_end, subtree_rollups, tree_fingerprint}`
    - shape: `closed_shape`, `record_store::text_store`
    - text: `root`; from `pub(super)`: `cosmic::{cache_entry, ellipsis_memo, geometry, glyph_ink, shape_store}`
    - ui: `frame_runtime`, `overlay_stack`, `state`, `resources::shared_device`
    - widgets: `axis_keys`, `checkerboard`, `color_surface`, `label_glyph` (`glyph` after NEW-2), `press_start`, `toggle_row`, `value_area`, `dock::dock_node`

    lib.rs's own `pub(crate) mod` lines stay, as at the root they equal `mod`.
  - **Needs:** the moves, whose new files are declared private from the start

- [ ] **MG5: Items wider than the one file that names them.**
  - **Where and what:** each is named only by its own file, or by that file and its child modules (tests, benches), which see private items. Every entry was searched.
  - **Target:** drop the visibility on each:
    - types: `cutout_plan/mod.rs:170` `CutoutMode`; `primitives/color/hsv.rs:52` `HsvColumn` (MG11 renames it); `gpu/backdrop/backdrop_blur/mod.rs:38` `ResidualLoop`, with `with_loop`. Moot: `RasterEntry` (DU2 deletes it). If that does not land, drop its visibility too.
    - constants: `theme/button.rs:21,23` `ACCENT_HOVER`, `ACCENT_PRESS`; `widgets/dock/dock_state.rs:34` `RATIO_MAX`; `gpu/pipeline/atlas_binding.rs:18` `ATLAS_LISTS`; `backdrop_blur/mod.rs:30` `LEVEL_FORMAT`; `cascade/blur_plan/mod.rs:55,57,59` `MAX_LEVEL_SIGMA`, `MAX_RADIUS`, `MAX_LEVELS`; `renderer/row_table/mod.rs:44,51,55,62` `FIRST_ROWS`, `DEFAULT_MAX_ROWS`, `MAX_ROWS`, `MERGE_GAP_ROWS`; `renderer/render_buffer/clip_chain.rs:17` `DEPTH_BITS`; `renderer/repaint_scissors/mod.rs:15` `AA_PADDING_PX`; `composer/quad_runs/mod.rs:52` `LOOKBACK`; `gpu/resource/effect_image_groups.rs:48` `MAX_GROUPS`; `gpu/resource/decaying_texture.rs:9` `GROWTH_GRANULE`; `gpu/device/device_requirements.rs:37` `PREFERRED_FEATURES`; `text/cosmic/glyph_face.rs:18` `WGHT_AXIS`; `ui/frame_runtime/mod.rs:69` `MAX_WAKES`. `gpu/atlas/page_list/move_budget.rs:28` `DRAWN`; `damage/mod.rs:58` `FULL_REPAINT_THRESHOLD`; `primitives/math/domain/mod.rs:46` `MAX_FILE_LENGTH`; `common/typed_stores.rs:9` `DOWNCAST_ERROR`; `common/sync.rs:11` `POISONED`; `common/non_max.rs:21` `LAST`
    - functions: `backdrop_blur/mod.rs:460` `with_loop`; `gpu/resource/gpu_ctx.rs:140` `write_view`; `theme/mod.rs:546` `faces_valid`; `text_edit/editor.rs:424` `select_range`; `host/winit/window/mod.rs:248` `effective_scale`; `layout/drivers/grid/grid_axis.rs:34,59` `fill_fraction`, `sum_fill`; `animation/spring.rs:55` `velocity_reach`; `primitives/paint/material/mod.rs:234,266` `max_luminance_for`, `min_luminance_for`; `primitives/geometry/rect/mod.rs:212` `spun_radius`; `shape/record_store/mod.rs:591,629` `stage_effect_images`, `stage_mesh`; `ui/frame_runtime/mod.rs:215` `advance_clock`. `domain/mod.rs:273` `is_power_of_two_in`; `backdrop_blur/mod.rs:136` `dest_rect`; `device_requirements.rs:69` `downlevel_against`; `input/scope.rs:184` `grant`; `input/capture.rs:286` `ended_drag`; `primitives/packed/half_simd/mod.rs:75,101` `lane_bits`, `any_lane_above`
    - gated, `pub` to `pub(crate)`: `gpu/test_gpu.rs:77,160` `TestGpu::uncopied_target`, `TestGpu::read_texture` (their callers are the crate's tests alone; `ps/` and Darkroom have none)

    Left as they are: `BackdropFallback::is_theme_surface` (a serde string names it from another module); `ReplayCounters` (made by a macro); single fields of a struct whose other fields are wide (`first_rows`, `soft_rows`, `color_format`, `Watches::shortcuts`, `last_caret_change`, `snapshot_rebuilds`), where one private field would read as an invariant that is not there; a type a wider function returns (`MeshSpans`, `PolylineSpans`, `ResolvedEffect`, `ChipHits`, `Pill`, `FillShare`, `RanFrame` and the like), which `private_interfaces` refuses; an item a child module that ships uses.
  - **Needs:** one commit with MG4

## Batch 20: renames only

Last, so no other batch meets a moved name. One commit an item. The public ones run
`cargo drive surface`; the renames are approved.

- [ ] **HW-1R: `physical_pos` holds points on macOS.**
  - **Where and what:** `WindowPlacement::physical_pos` and `with_physical_pos`, whose unit is the desktop's. `AGENTS.md` keeps `physical` for device pixels.
  - **Target:** `desktop_pos` and `with_desktop_pos`, with its doc: "in the unit the desktop places windows in: points on macOS, pixels elsewhere". Darkroom's preference key follows; its lenient load drops the old key, whose value is in the old unit.
  - **Public API:** two renames
  - **Decided:** approved. Refused: the old name with a corrected doc, as `physical` means device pixels.

- [ ] **AP11: `ScreenshotRefusal` is an error not named `*Error`.**
  - **Where and what:** src/window/error.rs:10, with an `impl error::Error`; the only exported one outside the pattern; no `ScreenshotError` exists. 31 mentions in 8 files, over both repositories.
  - **Target:** rename to `ScreenshotError`, cases unchanged.
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **AP12: `Harness::at` and `OffscreenHost::at` set a clock under the placement preposition.**
  - **Where and what:** src/host/harness/mod.rs:323, src/host/offscreen/mod.rs:256; AGENTS.md: "placement alone is a preposition"; the siblings are `set_system_scale` and `set_refresh_millihertz`.
  - **Target:** `set_time(time: Duration)` on both; `advance(dt)` stays.
  - **Public API:** two renames
  - **Decided:** approved, over at least 122 test calls. Refused: an exception for a preposition that sets a clock.

- [ ] **AP13: a scheme's built-in value is `stock` on two types and `for_scheme` on the third.**
  - **Where and what:** src/theme/palette.rs:100, against `Theme::stock` and `TextStyle::stock`; 23 mentions in 10 files.
  - **Target:** `pub const fn stock(scheme: ColorScheme) -> &'static Self`; the test becomes `stock_picks_each_built_in_palette`.
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **AP14: `Harness::scroll_lines` sends notches.**
  - **Where and what:** src/host/harness/mod.rs:529 plays `WheelDelta::notches`; lines and notches are separate lanes, and a zoom reads notches alone.
  - **Target:** `scroll_notches`, "A wheel turned by `delta` notches at a line each"; three callers (harness/tests/input.rs:165, :172, scroll/tests/zooming.rs:443).
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **LA9: A field's name says something else.**
  - **Where and what:** `hug_offsets` in src/layout/cache/mod.rs holds the offsets of every track, not of the Hug ones alone.
  - **Target:** `MeasureCache::hug_offsets` to `track_offsets`, with its doc. (The test `text_layouts_full_showcase_drawtext_dump`, whose name is wrong too, is deleted by DU5.)

- [ ] **MG11: Names spell out a fixed short form.**
  - **Where and what:** an identifier scan split by word over all three trees, comments and strings cut. It covers the benches, the derive's generated names, the showcase, the tests and WGSL.
  - **Target:** prose, strings and test function names keep whole words. Edit by name in the files given, not by a crate-wide replace.
    - direction -> dir: `TabDirection` -> `TabDir`, and the `direction` params, fields and locals: cascade/mod.rs:80,257,264-277; input/mod.rs:21,99,142,149,163-185; damage/tests/shapes.rs:207. `DockPath::directions` -> `dirs`: widgets/dock/{dock_path.rs:53, dock_state.rs:312, tests.rs:460,465}. `directions` -> `dirs`: composer/polyline_scratch.rs:20,92-161,211-224, composer/tests/curves.rs:120. `OkhsvSlice::from_direction` -> `from_dir`: okhsv/mod.rs:30,41,66.
    - previous -> prev: gpu/atlas/atlas_textures/mod.rs:109,110,144,204.
    - position -> pos: damage/backdrop_walk.rs (field, params, `position`, `node_position`, `gone_position` -> `pos`, `node_pos`, `gone_pos`; :33-220, :323-402), damage/engine.rs:127,235, damage/plane_walk.rs:86,227, damage/row_matcher.rs:22,26 (`gone_position` too), damage/bench/mod.rs:528,539. In damage/bench/sweep `position`, `positions`, `per_position`, `position_time` -> `pos`, `poss`, `per_pos`, `pos_time`: player.rs:182-184, report.rs:162-169,384-400,573,575, score.rs:67-147, tests.rs:424,451,453,466. The CSV's header is a string and stays.
    - current -> cur: common/bit_set.rs:93,119-132; widgets/text_edit/mod.rs:73,156,157,316,328-347 and the doc's two `current` at :151,153; text_edit/tests/response.rs:391-418; ps/src/shell.rs:689,690,702; ps/src/scaffold/rail.rs:174,185,200,215,226,273,308,311; effect/stock/sparkle.wgsl:45-47.
    - execute -> exec: `EditAction::execute`: text_edit/{action.rs:106 (edit_action.rs by WT19), editor.rs:97,126, input_pass.rs:144, tests/mod.rs:65}.
    - column -> col: `GoalColumn` -> `GoalCol` (text_edit/edit_state.rs:22,38, editor.rs:13,156). `HsvColumn` -> `HsvCol` and its `column` locals (color/hsv.rs:17,52,60,125-153). `OkhsvColumn` -> `OkhsvCol`, `OkhsvSlice::column` -> `col`, its locals and doc links (color/okhsv/mod.rs:89-143,209-216). `MeasureColumns` -> `MeasureCols` with its file measure_columns.rs -> measure_cols.rs (layout/mod.rs:33, layout_scratch.rs:10,53,113, cache/{mod.rs:22,23,43,70, node_arenas.rs:4,14, measure_snapshot.rs:7,51, tests/reuse.rs:586}). `RecordedColumns` -> `RecordedCols` (scene/tree/mod.rs:53,178, rollup_inputs.rs:42,54,55). `columns` (widgets/color_field/mod.rs:187,188,192; gpu/pipeline/quad_pipeline/shadow.wgsl:561,564). The derive's method `columns_mut` -> `cols_mut`, its locals and `columns_name` -> `cols_name` (palantir-derive/src/soa.rs) and the callers occlusion_pruner.rs:77, paint_order.rs:396, mesh_draw_row.rs:84-87, scene/tree/mod.rs:560,578. Tests: `column`, `columns`, `column_reads` in gpu/backdrop/tests/mod.rs:109-121, backdrop_blur/tests.rs:85-92, shelf_packer/tests.rs:576-580, layout/cache/tests/frames.rs:909-915, and the `column` vstacks of layout/drivers/{stack,wrapstack}/tests and layout/tests (convergence.rs:89, fill_propagation.rs:149, no_overlap.rs:123, stretch_semantics.rs:43, text_wrap/wrapping.rs:25,136,163). Showcase: ps/src/shell.rs:41,635 `COLUMN` -> `COL`; ps/examples/reel/deck.rs `COLUMNS` -> `COLS` (:28,44,59,60), `fn column` -> `col` (:297-300,680); reel/downscale.rs:46,85,95 `columns` -> `cols`.
    - index -> idx, for a number that names a place: `TemplateIndices` -> `TemplateIdxs`, `Indices` -> `Idxs`, `INDICES` -> `IDXS`, `fn indices` -> `idxs`, `BOX_INDEX_COUNT`, `TRIANGLE_INDEX_COUNT` -> `BOX_IDX_COUNT`, `TRIANGLE_IDX_COUNT` (gpu/pipeline/shape_template/{mod.rs, tests.rs}), and the `indices` fields and params that carry them: format_pipelines.rs:18,55, effect_pipeline/mod.rs:23,286,363,401, image_pipeline/mod.rs:15,41,159,172, quad_pipeline/mod.rs:24,203-239,414-429, frame/debug_overlay.rs:11,43,55, wgpu_backend/mod.rs:88,354,388,935,1048,1060,1079,1122,1143. pass_recorder/mod.rs `index: u32` of `set_bind_group`, `group`, `group_once` and `indices` of `draw_indexed` (:20,26,39,40,63,64,132-145,182,186), tests.rs:31,32,67,138-140 (`mesh_indices` -> `mesh_idxs`, as `Mesh::idxs`). common/non_max.rs:41,74-76,94,103 (`index_overflow` -> `idx_overflow`). text/cosmic: glyph_face.rs:50,51,106,113,114 (`palette_idx`), mod.rs:509,510, glyph_raster.rs:219,220, tests.rs:149,209. host/winit/platform/windows.rs:519.
    - background -> bg, a background color: gpu/backdrop/tests/clear.rs:35-95. description -> desc: layout/tests/no_overlap.rs:226-232.
    - Kept, another meaning or a foreign name: an *index* that is a lookup (`TileIndex`, `GradientIndex`, `RowTable::index`, `IdTable::index`, `index_exact_matches`); the index of refraction (`LensOptics::index`, `violet_index`, `refractive_index`); wgpu's index buffer (`PassRecorder::index`, `IndexBinding`, the public `GpuPassStats::index_buffers`); `background_wait` (work off the thread, not a color); `Menu::context` (a context menu); `context` in macos.rs and desktop_watch.rs; WGSL `position` and `index` where they pass a builtin on.
  - **Public API:** the parameter name of `TextEdit::buffered(current)`, which .notes/API_SURFACE.md:2951 prints; no caller can break
  - **Decided:** the parameter reads `cur` too, as the rule covers every name and no call names a parameter.
  - **Needs:** every batch before it

- [ ] **MG12: Abbreviations outside the allowed list.**
  - **Where and what:** the scan finds about 40 more abbreviations in shipped code than the list allows, most of them used over 30 times and some public (`EffectParams`, `LineCap`).
  - **Target:** rename the rare ones:
    - `btn` -> `button`: input/mod.rs:605,606,677-737,950,951. text_edit/tests/theme.rs:23,54,135,166 `btn_node`, `txt_node`, `ed_node` -> `button_node`, `text_node`, `edit_node`.
    - `cfg` -> `config`: gpu/surface/surface_manager/mod.rs:51,80,94,99,130,143-149,224, host/winit/native.rs:52-72, widgets/scroll/mod.rs:375,381,443,444, widgets/scroll/tests/zooming.rs:458,459; the closure param at ui/tests/frames/cascade_skip.rs:71 -> `configure`, which is what it does.
    - `resp` -> `response`: widgets/menu/mod.rs:169-174,249-254, popup/popup_trigger/mod.rs:96-98, popup/trigger_state.rs:165,175,180 (then the field shorthand), widget_core/menu_landing.rs:26-35, menu/tests/interaction.rs:386,389, ui/tests/frames/{passes.rs:67-85 (`probe_response`), recorder_state.rs:29,31}, ps/src/pages/{focus.rs:358,378, gpu_view.rs:92,96}. combo_box/mod.rs:206,225 -> `menu`, as `response` is the trigger's there. `resp_state` -> `response`: text_edit/input_pass.rs:46,60,85,96,97,109,115, text_edit/mod.rs:437.
    - `pts`, `pt` -> `points`, `point`: composer/polyline_scratch.rs:120-170, combo_box/mod.rs:191,193, composer/tests/curves.rs:86-316, shape/record/tests/hash_coverage.rs:60-1042, primitives/geometry/mesh/tests.rs:105,111, ps/src/pages/strokes.rs:105-192, ps/tests/visual/fixtures/shapes.rs:79-218; curve_pipeline/shader.wgsl:231-233.
    - `val` -> `value`: color_field/mod.rs:114,116,140,143, color_picker/mod.rs:442,492,494, color/hsv.rs:85-95,144,153, color/okhsv/mod.rs:153-155,205,216 and the doc at :150, cubic_bezier/mod.rs:60-68, color_field/tests.rs:30-135, color_strip/tests.rs:41,51.
    - `sat` -> `saturation`: color/hsv.rs:68-75, color/okhsv/mod.rs:94-98, color_field/mod.rs:114,116,137,143, color_picker/mod.rs:441,523,525, color_field/tests.rs, color_strip/tests.rs:41.
    - `lbl` -> `label`, `opt` -> `option`: combo_box/mod.rs:213-219. `seg` -> `segment`: text_edit/unicode.rs:66-125.
    - tests only: `img` -> `image`: ps/tests/visual, src/ui/resources/tests.rs, src/golden/tests.rs, src/primitives/paint/image/tests.rs.
  - **Decided:** the list calls itself closed, but the code also uses `params`, `attrs`, `args`, `buf`, `len`, `rec`, `avail`, `op(s)`, `src`, `dst`, `lo`, `hi`, `def(s)`, `ident`, `init`, `iter`, `req`, `seq`, `num`, `ty`, `str`, `info`, `ref`, `sub`, `coords`, `win`, `acc`, `dim`, `vis`, `mag`, `pre`, `dx` `dy`, `cx` `cy`, `tl` `tr` `bl` `br`, `cmds`. They join the list. Refused: renaming them all, some 4000 sites, public names and std's own among them; a rule that allows any word std uses, which a reader must look up.
  - **Needs:** every batch before it

## Looked at and refused

So that nobody raises them again without new evidence:

- **Keeping the pass counters out of shipping builds** saves a few integer adds a pass, for `cfg`
  fields across a public type and four files.
- **A helper for the mono shaper in the offscreen tests**: 23 one-line calls that read plainly.
- **Removing `Chrome::with_paint` and `Harness::insert_text`**: no caller is no reason.
- **A clock for the sleep in `frame_log`'s test**: std shows no parked waiter, and either order passes.
- **Arrow keys by visual order in right-to-left text**: `README.md` lists it as not yet there.
- **Wide types that a wider function returns, and single fields of wide structs**: a private one would
  not compile, or would read as an invariant that is not there.
