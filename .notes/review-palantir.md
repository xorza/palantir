# Review: the palantir crate

Scope: `src/`, for ownership, structure, files and folders. The test lane ran once: 2 796 crate
tests in 1.33 s, 44 allocation tests in 0.60 s, all green, so no test finding on speed. The import
graph was built from every `crate::` path of the shipped code, gated tails left out.

# Proposal

The ownership graph is sound and stays as it is. Each shared case has a reason that holds, listed
below. What can be simpler is one level down: folders whose order nothing holds, a setting spelled
several ways, and a few files that hold more than one type.

## Root causes

1. **The module order stops at the top level.** `internals::module_order` holds the crate's
   top-level modules and `gpu`'s submodules. Below them, six of the folders in `primitives` form one
   cycle (`math`, `packed`, `geometry`, `identity`, `effect`, `paint`), and `widgets::popup` and
   `widgets::menu` form another. In `primitives` the cause is that `paint` holds three layers in one
   folder: color, which geometry and effects need; brushes, which effects need; and materials, which
   need effects.
2. **The system's reductions have two forms.** `Reductions` is documented as "the one form of the
   system's reports", and `Ui::system_reductions` returns it. The two headless hosts still take it
   as three `bool` setters, on the builder and again at run time: 12 public methods, 3 forwards in
   `HeadlessWindow` and 3 setters on `SystemPreferences`.
3. **One case split in two.** `HarnessPaint::Record` and `HarnessPaint::Compose` differ by one
   field. Each match on them repeats an arm, and `HarnessBuilder::build` and `build_over` each build
   both.
4. **Files that outgrew one type.** `window_frames/present/mod.rs` declares nine types beside the
   `WindowFrames` methods. `clipboard/mod.rs` holds the handle, its state, two backends and the
   error, with the `system-clipboard` gate on items through the file. Two files under `host` are
   both named `system_preferences.rs` and hold different types. `math/animatable.rs` holds the
   `Lerp` impls beside its own trait.
5. **Leftovers of earlier shapes.** `LutRow` sits in `primitives` for a shape store that no longer
   uses it, `PackedLayoutMeta` sits there for its one user in `scene`, `F16x4::fits_lane` and
   `domain::is_lane` are one rule under two names, and the crate documentation lists a `golden`
   feature that does not exist.

## Data structures

Types not listed keep their shape. A type marked *moved* changes its path alone.

```rust
// src/primitives/math/domain/mod.rs: imports nothing from `primitives` outside `math`
/// The largest finite f16; replaces F16x4::MAX_LANE, whose LANE_LIMIT moves here too, private.
pub(crate) const MAX_LANE: f32;
pub const fn is_lane(v: f32) -> bool;                 // the rule; replaces F16x4::fits_lane

// src/primitives/math/domain/vec2.rs
pub(crate) const fn band_fraction(pos: Vec2, extent: Vec2, band: Vec2) -> Vec2;

// src/primitives/packed/half_simd/mod.rs
impl F16x4 {
    pub(crate) const fn saturate_lane(v: f32) -> f32; // reads domain::MAX_LANE
}

// src/primitives/color/mod.rs (moved from primitives/paint/color)
/// Published as `widget::domain::is_color`, as today.
pub const fn is_color(c: RgbaF32) -> bool;
/// Moved from `domain`, beside the rule it words.
pub(crate) const CHANNEL_RULE: &str;
impl RgbaF32 {
    /// Panics with `CHANNEL_RULE` unless every channel is a lane. Replaces `domain::color`.
    #[track_caller]
    pub(crate) const fn validate(self);
}
```

`domain` holds the rules for a scalar and knows no type above `math`. Each type above it holds its
own check, named `validate` as on the other paint and geometry types.

```rust
// src/widget_core/menu_landing.rs (moved from widgets/menu; the public path is the crate root)
pub enum MenuLanding { First, Last, Row(WidgetId) }
impl MenuLanding {
    pub(crate) const fn land<R>(self, ui: &mut Ui, resp: Option<&OverlayResponse<R>>);
}

// src/widgets/popup/mod.rs: Popup::menu_look(&MenuTheme) is deleted
impl Popup<'_> {
    /// The panel it wears where the caller set none.
    pub(crate) fn default_panel(self, chrome: &Chrome, material: Option<&Material>) -> Self;
}
```

`Menu::dressed` applies `MenuTheme` itself: `default_panel`, then the padding, minimum size and gap
defaults and `arrow_focus(Axis::Y)`, as `menu_look` does. `Popup` then names no menu type but
`MenuLanding`, which its trigger, the combo box and the tab strip share from the layer below.

```rust
// src/clipboard/system_backend.rs, compiled under `system-clipboard` alone
pub(super) struct SystemBackend(arboard::Clipboard);
impl SystemBackend {
    /// `None` where the system has no clipboard to open.
    pub(super) fn open() -> Option<Self>;
    pub(super) fn text(&mut self) -> Result<String, ClipboardError>;
    pub(super) fn image(&mut self) -> Result<Option<Image>, ClipboardError>;
    pub(super) fn write(&mut self, content: Content<'_>) -> Result<(), ClipboardError>;
}
```

`write` takes `Content`, as `MemoryBackend::write` does, and the test backend `Scripted` alike, so
`Primary::write` only forwards. The feature gate stays on `mod system_backend`, the
`Primary::System` variant with its arms, and `Clipboard::system_or_memory`; no other item has one.

```rust
// src/internals/module_order.rs
/// Prefix "crate::primitives::", the tiers of Module layout, `mod` outside them.
const PRIMITIVES: Order;
/// A circle among a folder's submodules, by each one's sibling imports; `None` where there is none.
fn circle(imports: &BTreeMap<String, BTreeSet<String>>) -> Option<Vec<String>>;
```

```rust
// src/host/harness/mod.rs
enum HarnessPaint {
    /// No device. `rows` is what the draw list's gradients take rows in; `None` builds no list.
    Cpu { size: UVec2, rows: Option<RowTable> },
    Gpu { target: OwnedTarget, device: HostDevice },
}

// src/host/harness/harness_builder.rs: what `build` and `build_over` share, at Record and Compose
impl HarnessBuilder {
    fn open_cpu(self, cpu: HostCpu, rows: Option<RowTable>) -> Harness;
}

// src/host/harness/harness_builder.rs, and OffscreenHostBuilder alike       PUBLIC
pub const fn system_reductions(self, reductions: Reductions) -> Self;
// src/host/harness/mod.rs, and OffscreenHost alike                          PUBLIC
pub fn set_system_reductions(&mut self, reductions: Reductions) -> &mut Self;

// src/host/headless_window.rs: one setter in place of three
pub(super) fn set_system_reductions(&mut self, reductions: Reductions);
```

`SystemPreferences::set_motion_reduced`, `set_transparency_reduced` and `set_power_reduced` are
deleted: the field is written whole. `HarnessDepth` stays public and unchanged.

*Moved*, with no change of shape: `FrameSpec`, `TargetKey`, `PresentStrategy`, `BuiltFrame`,
`PaintJob`, `Fitted`, `BuildCtx`, `CpuFrame`, `WindowSpec`, `Lens`, `FrostedParams`, `GlassParams`,
`BackdropFallback`, `FillKind`, `LutRow`, `PackedLayoutMeta`, `SystemFollow`, `ClipboardError`,
`ClipboardState`, `Authority`, `Primary`, `Content`, `MemoryBackend`, `Keep`.

## Ownership graph

Unchanged but for `HarnessPaint`.

```
WinitHost<T>                                       event-loop thread
├─ owns HostPhase::Running(Box<WinitRuntime<T>>)
│  ├─ owns T (the app)
│  ├─ owns HostCore
│  │  ├─ owns HostCpu
│  │  │  ├─ shared UiResources (Rc<SharedResources>)
│  │  │  ├─ owns Frontend { Encoder, Composer, RenderBuffer }
│  │  │  └─ owns RenderOwners
│  │  └─ owns HostDevice
│  │     ├─ owns WgpuBackend ── shared Rc<WgpuImageStore>
│  │     └─ owns BackendSpec ── shared Rc<WgpuImageStore>
│  ├─ owns SurfaceManager
│  ├─ owns WindowSet ─ Vec<Window>
│  │  ├─ shared Arc<winit Window> with its wgpu surface
│  │  ├─ owns WindowSurface
│  │  └─ owns WindowFrames
│  │     ├─ owns Ui
│  │     │  ├─ owns Forest, WindowTheme, Memory, FrameRuntime, HostSeam, OverlayStack
│  │     │  ├─ owns Input ─ owns Arranged { Cascade, Layout }
│  │     │  └─ shared UiResources
│  │     ├─ owns LayoutEngine, CascadeEngine, DamageEngine
│  │     ├─ owns RenderStream, BackdropCaptures, ScreenshotLane
│  │     └─ handle RenderOwnerId → what WgpuBackend keeps for the window
│  └─ owns SystemFollow ─ owns SystemWatch
│        ══ thread boundary: SystemReport, through the event-loop proxy
└─ shared HostHandle<T> { event-loop proxy, Arc<FrameLog> }   ══ any thread
   ├─ channel UserEvent<T> (winit's event queue, unbounded) → event-loop thread
   └─ channel reply of a remote call (sync, bound 1) → the calling thread

OffscreenHost                                      Harness
├─ owns HeadlessWindow                             ├─ owns HeadlessWindow
│  ├─ owns HostCpu, WindowFrames                   └─ owns HarnessPaint
│  └─ shared Arc<WakeSignal>  ══ any thread           ├─ Cpu { size, Option<RowTable> }
└─ owns HostDevice                                    └─ Gpu { OwnedTarget, HostDevice }
```

### Shared ownership, every case

| Case | Verdict |
| --- | --- |
| `UiResources(Rc<SharedResources>)` | Kept. Every window's `Ui` and the host read it. A borrow needs `Ui<'res>` at 356 signatures, as its doc comment says. |
| `Cell`s of `AppSettings` and `SharedDevice`, `RefCell` of `WindowDirectory`, `EffectRegistry`'s `RefCell` and `Cell` | Kept. They are the write side of `UiResources`. No borrow outlives one call, but for the module view the backend reads in a submit. |
| `Rc<WgpuImageStore>` and `Rc<dyn ImageStore>`, `RefCell` of `attached` | Kept. `ImageHandle::update` and its drop reach the store outside a frame, and the store outlives a lost device. The `dyn` keeps `wgpu` types inside `gpu`. |
| `ImageHandle(Rc<ImageToken>)`, its `Cell` | Kept. The app clones the handle, and the last drop frees the texture. |
| `IconRegistry(Rc<RefCell<Inner>>)`, `IconSet(Rc<IconSetToken>)` | Kept. The token queues its id on drop, so it must reach the table. Holding `UiResources` instead would point `icons` at `ui`. |
| `Rc<IconTable>` in the token and the slot | Kept. Immutable and too large to copy; the slot lives until the drain, after the token. |
| `TextShaper(Rc<Shared>)`, its `RefCell` and `Cell` | Kept. Public: two hosts may share one shaper and its cache. |
| `FamilyKeys(Rc<RefCell<Table>>)` | Kept. The record store mints keys below the shaper, and both must mint from one table. |
| `Clipboard(Rc<RefCell<ClipboardState>>)` | Kept. Public handle a widget holds past its `&mut Ui`. |
| `Rc<Theme>` in `ThemePair`, `ThemeTransition`, `Ui::theme` | Kept. A widget reads the theme across the `&mut Ui` of its body, and a copy is 28 KiB. |
| `GpuPaintRef(Rc<RefCell<dyn GpuPaint>>)` | Kept. The app owns the painter and changes it between frames; the backend calls it in one. |
| `Waker(Arc<dyn Fn>)`, `Arc<WakeSignal>`, `WakeLatch` | Kept. Any thread wakes a window. |
| `Arc<FrameLog>`, the remote's `given_up` flags | Kept. A caller's thread waits on the event-loop thread, or stops waiting. |
| `Handoff`, `Stop`, the desktop watch's `Mutex` | Kept. Each platform watch reports from a system thread. |
| `Arc<winit Window>`, `Arc<dyn InstanceDisplay>` | Kept. wgpu's surface and instance keep them. |
| `DeviceHealth`, `MapState`, both tracers' `done` | Kept. wgpu callbacks are `'static + Send` and outlive the call that set them. |
| `IdCounter`'s atomic, the stock effects' `LazyLock` | Kept. Ids must differ across hosts in one process; the stock effects are checked once and never change. |
| `Arc` of a font's bytes in `text` | Kept. `fontdb::Source::Binary` asks for it. |
| `common::executor`'s `Arc<ThreadWaker>` | Kept. `std::task::Wake` asks for it. |
| `TestOnly<Cell<u32>>` in `rect_grid` and `occlusion_pruner` | Kept. Test counters on `&self` paths; they do not ship. |

## Call graph

Only the paths the target changes. The frame path of the windowed host is as today.

```
Harness::drive(&mut self, &mut impl App) -> RecordedFrame
├─ HarnessPaint::Cpu { size, rows: None }
│  └─ HeadlessWindow::record_frame(app, TargetKey, now) -> RecordedFrame
├─ HarnessPaint::Cpu { size, rows: Some(rows) }
│  └─ HeadlessWindow::compose_frame(app, ComposeCanvas, now) -> RecordedFrame
└─ HarnessPaint::Gpu { target, device }
   └─ HeadlessWindow::paint_frame(app, HeadlessCanvas, now) -> RecordedFrame      [I/O: GPU]

Harness::set_system_reductions / OffscreenHost::set_system_reductions (Reductions)
└─ HeadlessWindow::set_system_reductions(Reductions)
   ├─ SystemPreferences::apply(self, &UiResources) -> bool
   └─ Ui::request_repaint()                        when it answers true

Menu::show(self, &mut Ui, body) -> Option<OverlayResponse<R>>    a trigger's; Menu::at's alike
├─ Menu::dressed(self, &Ui) -> Popup
│  └─ Popup::default_panel(self, &Chrome, Option<&Material>) -> Popup
├─ Popup::show(self, &mut Ui, body) -> OverlayResponse<R>
└─ MenuLanding::land(self, &mut Ui, Option<&OverlayResponse<R>>)                  [widget_core]
```

## Module layout

`primitives`, each tier importing only the tiers before it:

```
{math, wgsl, preference, reduction} → packed → color → geometry → file
     → {brush, identity, layout, text} → effect → {paint, input}
```

```
primitives/
├─ color/      from paint/color/
├─ brush/      from paint/brush/, and fill_kind.rs from paint/
├─ effect/     + backdrop_fallback.rs, frosted_params.rs, glass_params.rs, lens.rs
│                from paint/material/
├─ paint/      what is left: antialias, border, chrome, content_type, image, line_style,
│              material, paint, raster_image, shadow, stroke
└─ layout/     − packed_layout_meta.rs
scene/node/packed_layout_meta.rs
renderer/row_table/lut_row.rs
widget_core/menu_landing.rs
clipboard/
├─ mod.rs              Clipboard; the test backend in its gated tail
├─ clipboard_state.rs  ClipboardState, Authority, Primary, Content
├─ error.rs            ClipboardError
├─ memory_backend.rs   MemoryBackend, Keep
└─ system_backend.rs   SystemBackend: the one file that names arboard
ui/window_frames/
├─ mod.rs              WindowFrames
├─ window_spec.rs      WindowSpec
└─ present/
   ├─ mod.rs               the present half of WindowFrames
   ├─ build_ctx.rs         BuildCtx
   ├─ built_frame.rs       BuiltFrame, PaintJob, Fitted, CpuFrame
   ├─ frame_spec.rs        FrameSpec, TargetKey
   ├─ present_strategy.rs  PresentStrategy
   ├─ present_facts.rs     as today
   └─ screenshot_lane.rs   as today
host/realtime_clock.rs         from host/clock.rs
host/winit/system_follow.rs    from host/winit/system_preferences.rs
```

The tiers were checked against today's import graph with the moves applied, by the rules of
`module_order`'s own scan. Three edges remained against them, and batch 1 cut each: `math::domain`
to `packed`, to `color` and to `geometry`. For `widgets`, the one edge that closes its cycle is
`popup_trigger` to `MenuLanding`.

## Decisions

- **Color is a layer of its own, below geometry and brushes.** A colored mesh, an effect's
  parameters and a brush all hold one. The Linebender crates split the same way: `color` is its own
  crate, [`kurbo`](https://docs.rs/kurbo/latest/kurbo/) holds geometry, and
  [`peniko`](https://docs.rs/peniko/latest/peniko/) builds brushes and re-exports both. Refused:
  moving `Mesh` to `paint`, which leaves the effects' edge to color; leaving the cycle documented,
  as each new edge then hides in it. Cost: a path change in about 280 files, with no change of the
  published surface.
- **The order is stated and tested one level down.** `module_order` takes a third `Order` for
  `primitives`, and a check that no two submodules of `widgets` import each other in a circle.
  matklad asks for invariants to be called out, the absence of a dependency above all
  ([ARCHITECTURE.md](https://matklad.github.io/2021/02/06/ARCHITECTURE.md.html)). Refused: tiers for
  the 40 widgets, a list each new widget edits; the check on every folder, as `shape`, `layout` and
  `text` hold cycles inside one concept.
- **A menu is built on a popup, never the reverse.** The popup takes a panel and defaults; the menu
  brings its theme. egui also builds menus on its
  [`Popup`](https://docs.rs/egui/latest/egui/containers/struct.Popup.html), but gives `Popup` the
  menu constructors. Refused here, as `Menu` is a public widget of its own.
- **A host takes `Reductions` whole.** The API guidelines ask for arguments that
  "convey meaning through types, not `bool` or `Option`"
  ([C-CUSTOM-TYPE](https://rust-lang.github.io/api-guidelines/type-safety.html)), and Flutter's
  test dispatcher takes one
  [`FakeAccessibilityFeatures`](https://api.flutter.dev/flutter/flutter_test/FakeAccessibilityFeatures-class.html)
  assigned whole. Refused: three setters that take `Reduction`, 12 methods still and 4 more for a
  fourth reduction; the `bool` setters, which keep what is set and what is read in two forms; a
  public `SystemPreferences`, which would publish the double-click time too. Cost: a caller that
  moves one reduction at run time states the other two, or spreads `Ui::system_reductions`. The
  public API change is approved.
- **A color's check is `RgbaF32::validate`.** `Border`, `Stroke`, `Shadow`, `Rect` and `Corners`
  name theirs so. Refused: `checked`, which returns the value and which `f16x4_lanes` and
  `EffectName` use for a constructor's checked pack; a caller that keeps the color validates it on
  its own line.
- **A clipboard backend writes `Content`.** One call per backend in place of a text and an image
  setter that `Primary` matches on. Refused: a `trait` over the backends, as they are a closed set.
- **`BuiltFrame`'s satellites share its file.** `PaintJob`, `Fitted` and `CpuFrame` are what a build
  hands out. Refused: a file each, three for some twenty lines of fields.
- **`WindowFrames` stays in `ui`.** Only hosts use it, but it reads `Ui`'s private fields as a
  descendant module. Moving it out would open those fields to the crate.

## Looked at and left

- **The cycles in `layout`, `shape` and `text`.** An engine and its passes, a shape and its draw, a
  key and its wrap: each is one concept, and a cut would add an indirection.
- **`ui/mod.rs`, 1 579 lines.** It is one type with one `impl` of short forwards, and a type's
  `impl`s stay in its file.
- **`FrameReport` and `RecordedFrame` share three fields.** A shared struct would add a type to save
  three lines, and the public report would lose its flat fields.
- **`UiResources::load_image` and `IconRegistry::register`.** The first checks one resource's limit
  and mints into another, so the bag that owns both is its place; in `ImageRegistry` it would take
  the limit through its caller. A rename of the second gains nothing: `RowTable` registers too.
- **`gen_slab` and `sync` in `common`.** `gen_slab` serves `gpu` alone and `sync`
  mostly `host`, but neither names anything of its users.
- **`Phase`, `IconRasterizer` and `FontScan`.** Each has one user, in another module, and belongs to
  the concept it is filed under.

# Plan

Each batch leaves the build and the tests green. Batch 1 has landed; the rest stand alone.
Batch 5 changes the public API, as approved.

## 2. Layer `primitives`

Files: `src/primitives/`, every importer, `src/internals/module_order.rs`,
`AGENTS.md`.

- [ ] `paint/color/` becomes `color/`.
- [ ] `paint/brush/` becomes `brush/`, with `paint/fill_kind.rs`.
- [ ] `paint/material/{backdrop_fallback,frosted_params,glass_params,lens}.rs` move to `effect/`,
  beside `press_params.rs`, which already holds a stock effect's parameters there.
- [ ] `module_order.rs`: add `PRIMITIVES` to the scan of `no_module_imports_against_the_order`.
- [ ] `AGENTS.md`, Architecture: state that order beside the top-level one.

## 3. Untie `popup` from `menu`

Files: `src/widgets/{popup,menu}/`, `src/widgets/{combo_box,menu_bar,tabs}/`, `src/widget_core/`,
`src/internals/module_order.rs`.

- [ ] `menu/menu_landing.rs` moves to `widget_core/`.
- [ ] `popup/mod.rs`: `Popup::menu_look` names `MenuTheme`. Replace it by `Popup::default_panel`,
  and apply the menu's theme in `Menu::dressed`.
- [ ] `module_order.rs`: add `circle` and a test that `widgets` has none, over the shipped lines the
  order scan reads; a second test gives `circle` a chain, a pair and a ring of three.
- [ ] `menu/tests/theming.rs`: extend `per_instance_style_overrides_global_menu_theme` so a menu's
  own chrome wins over the theme's panel and wears no material, and a menu with none wears both.

## 4. One headless paint without a device

Files: `src/host/harness/{mod,harness_builder}.rs`.

- [ ] `HarnessPaint`: merge `Record` and `Compose` into `Cpu { size, rows: Option<RowTable> }`.
- [ ] `HarnessBuilder::build` and `build_over`: open the `Cpu` case through `open_cpu`. The panics
  at `HarnessDepth::Record` keep their messages.

## 5. Reductions in one form (public API)

Files: `src/host/{headless_window,system_preferences}.rs`, `src/host/harness/`,
`src/host/offscreen/`, 36 test call sites, `.notes/API_SURFACE.md`.

- [ ] `HarnessBuilder`, `OffscreenHostBuilder`: `system_reductions` in place of the three
  `system_*_reduced` setters.
- [ ] `Harness`, `OffscreenHost`: `set_system_reductions` in place of the three
  `set_system_*_reduced` setters.
- [ ] `HeadlessWindow`, `SystemPreferences`: one setter, and a plain field write.
- [ ] Tests: each call site names its reduction over `..Reductions::NONE`; one that sets two in turn
  on one host states both in the second call, as a write replaces all three.
- [ ] `.notes/API_SURFACE.md`: regenerate it with `cargo drive surface`.

## 6. One type a file

Files: `src/ui/window_frames/`, `src/clipboard/`, `src/host/`.

- [ ] `window_frames/present/mod.rs`: split as Module layout draws it. The fields `WindowFrames`
  reads across the new files are `pub(super)`.
- [ ] `clipboard/mod.rs`: split as Module layout draws it, with one `impl SystemBackend` that opens
  itself and writes `Content`. The tests of `answer` and `image_or_none` go with it.
- [ ] `host/winit/system_preferences.rs` becomes `system_follow.rs`, and `host/clock.rs` becomes
  `realtime_clock.rs`, each after its type.

## 7. Values beside their users

Files: `src/primitives/`, `src/renderer/row_table/`, `src/scene/node/`, `src/lib.rs`.

- [ ] `primitives/paint/lut_row.rs` moves to `renderer/row_table/`. Its comment gives the shape and
  record stores as users; neither names it now.
- [ ] `primitives/layout/packed_layout_meta.rs` moves to `scene/node/`, its one user.
- [ ] `lib.rs`, Feature flags: the table lists a feature `golden`. The feature is `png`, which gates
  the `golden` module and reading and writing an `Image` as a PNG.
