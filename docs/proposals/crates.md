# Palantir as a workspace of crates

Goal: the compiler holds the dependency order, and hides what one part keeps from another. Today a
test (`internals::module_order`) holds the order, and any module can call any of the 4180
`pub(crate)` items.

The counts come from a rust-analyzer index of the shipped code: which item names which. Tests and
benches are counted apart. Two words recur:

- **Reach** is the share of the shipped code that can see a `pub(crate)` item, on average: 100 %
  today.
- **A leak** is such a field or method on a type an app can name, which another crate needs, so it
  turns `pub` and an app can call it too.

## Target

```text
palantir-core
palantir-render     on core
palantir-widgets    on core
palantir-host       on core, render
palantir            what an app depends on: re-exports of the four and the derives, no code
palantir-tests      unpublished, on all: the tests and benches that need more than their own crate
palantir-derive     as today
```

`palantir-widgets` and `palantir-render` do not see each other, and `palantir-host` names no widget.

| Crate | Today's modules | Lines | `pub(crate)` items that turn `pub` | Leaks |
|---|---|---|---|---|
| `palantir-core` | `common`, `primitives`, `animation`, `text`, `display`, `window`, `clipboard` without the system's, `image_registry`, `diagnostics`, `effect`, `icons`, `shape`, `scene`, `layout`, `cascade`, `damage`, `input`, `theme`, `ui` without `window_frames`, `widget_core`; from `gpu`: `gpu_paint`, `device`, the errors | 65 500 | 941 of 2459 | 183 |
| `palantir-render` | `renderer`, the rest of `gpu` | 27 200 | 132 of 1381 | 3 |
| `palantir-widgets` | `widgets`, `ui/edit.rs` | 18 500 | 0 of 181 | 0 |
| `palantir-host` | `ui/window_frames`, `driver`, `host`, the system clipboard | 14 100 | 0 of 159 | 0 |

## Which public types go where

- **`palantir-core`**: all an app describes its UI with and a widget is built from.
  - Values: `WidgetId`, `Rect`, `Size`, `Spacing`, `RgbaF32`, `Brush`, `Stroke`, `Chrome`,
    `Material`, `Image`, `IconSet`, `Sizing`, `Track`, `Align`, `Layer`, `Shape`, `AnimationSpec`.
  - Text and input: `TextShaper`, `TextRun`, `Key`, `Shortcut`, `Click`, `Drag`, `Sense`,
    `InputEvent`.
  - The frame: `App`, `Ui`, `Recorder`, `Window`, `Frame`, `FrameReport`, `Commands`,
    `UiCommands`, `Response`, `ValueEvent`, `EndEvent`, `EditEnd`, `OverlayClose`, `Handler`,
    `ToAction`, `Assets`, `WindowConfig`, `WindowSettings`.
  - Styling and widget building: `Theme`, every `*Theme`, `Widget`, `Configure`, `OverlayScope`.
  - The app's own painting: `GpuPaint`, `GpuInitCtx`, `GpuFrameCtx`, `Gpu`, `DeviceRequirements`.
- **`palantir-render`**: `RenderTarget`, `TargetFormat`, `RequestedGpu`, `PowerPreference`.
- **`palantir-widgets`**: every widget from `Block` to `Tooltip`, `GpuView`, their events (`Edit`,
  `TextEvent`, `TabOperation`, `DockOperation`) and their values (`DockLayout`, `ZoomConfig`).
- **`palantir-host`**: `WinitHost`, `HostHandle`, `OffscreenHost`, `Harness`, `AgentWindow`,
  `Locator`, `PlayStep`, their builders and errors.

## What it costs

- **Tests.** 115 files, 39 900 of 161 900 test lines, move to `palantir-tests`: 92 files of core and
  23 of render. Most lay out `Panel`s through `Harness`, which are crates above. They cannot stay
  unit tests, as cargo then links two copies of the crate, whose types differ
  ([cargo](https://doc.rust-lang.org/cargo/reference/resolver.html#dev-dependency-cycles), and tried
  here). Tests also read about 580 shipped items that stay hidden and 450 test helpers of another
  crate.
- **Dead code.** rustc does not report an unused `pub` item that another crate can reach, so about
  1100 items lose that check.
- **Private items of the frame loop.** `window_frames` sits under `ui` to read private fields. About
  35 fields and methods of `Ui`, `Window`, `Recorder` and `Commands` turn `pub` besides those in the
  table, most of them leaks.
- **Doc links.** 237 links name an item of a crate above, as core's to `Harness`. rustdoc resolves a
  link in the crate it is written in, so they become plain code names.
- **`cargo drive surface`** skips items of another crate, so `API_SURFACE.md` would come out empty.
  The tool has to follow the re-exports first.
- **Speed.** Not measured. A small fn is inlined across crates less readily without `#[inline]`;
  release has thin LTO, `dev` has none.
- **Upkeep.** Five manifests in place of one, published together, `internals`, `png` and
  `profile-with-tracy` forwarded, and Darkroom's `[profile.dev.package.palantir]` once per crate.

## Decisions taken

- **Four crates: core, render, widgets, host.** Fewer hide nearly as much as more:

  | Split | Reach | Turn `pub` | Leaks | Test lines that move | Doc links cut |
  |---|---|---|---|---|---|
  | One crate, as today | 100 % | 0 | 0 | 0 | 0 |
  | core with widgets, render, host | 56 % | 857 | 94 | 71 600 | 53 |
  | **core, render, widgets, host** | 50 % | 1073 | 186 | 39 900 | 237 |
  | the same, winit apart | 50 % | 1122 | 187 | 39 900 | 252 |
  | the same, `ui` and `gpu` apart as well | 46 % | 1383 | 210 | 47 600 | 509 |

  Refused: winit apart, as egui, iced and masonry have it, one more crate that hides nothing more
  here and can be cut later on its own.
- **`palantir` re-exports the four**, each public item by name, and holds no code, as
  [iced](https://github.com/iced-rs/iced/blob/master/src/lib.rs) and
  [masonry](https://github.com/linebender/xilem/blob/main/masonry/src/lib.rs) do. Apps keep one
  dependency and their imports. `rust.md` takes one more exception to "no crate re-exports another":
  a facade over a project's own internal crates. Cost: an item is listed in its crate and here.
  Refused: apps on core, widgets and host by name, which changes every import and the derives'
  paths.
- **`ui`, `theme` and `widget_core` stay in core**, as
  [`masonry_core`](https://github.com/linebender/xilem/tree/main/masonry_core) holds the app, the
  passes and the widget base, and `masonry` the widgets and themes. So `Response` stays one type.
- **One `on_change`, `on_commit` and `on_end` for every widget.** Rust takes an inherent `impl` only
  in the crate of its type, and `Response` is core's. So core says what an event with a value is,
  and each event says which value it has, beside its own type in `palantir-widgets`: core names no
  widget's event.

  ```rust
  // palantir-core, beside `Response`'s other rows
  pub trait ValueEvent: 'static {
      type Value;
      fn changed(&self, id: WidgetId, window: &Window) -> Option<Self::Value>;
      fn committed(&self, id: WidgetId, window: &Window) -> Option<Self::Value>;
  }
  pub trait EndEvent: 'static {
      fn ended(&self) -> Option<EditEnd>;
  }
  impl<E: ValueEvent> Response<E> { /* on_change, on_commit */ }
  impl<E: EndEvent> Response<E> { /* on_end */ }

  // palantir-widgets
  impl<T: Clone + 'static> ValueEvent for Edit<T> { type Value = T; /* … */ }
  impl ValueEvent for TextEvent { type Value = String; /* … */ }
  impl EndEvent for TextEvent { /* … */ }
  impl ValueEvent for TabOperation { type Value = usize; /* … */ }
  ```

  - Calls stay as they are, with no import, and `on_change` of a `Button` still does not compile.
  - A tab strip's value is the slot it shows, so its `on_activate` becomes `on_change`; a pick is
    both the change and the commit.
  - A text event still holds no text: `changed` and `committed` read the field's draft, once a row
    asks. `Response::event_row`, `EventToAction` and `TextEdit::draft` stay internal.
  - An app names neither trait. A widget of its own hands over an `Edit<T>`, or implements
    `ValueEvent` for an event of its own.
  - `OverlayClose` and `EditEnd` stay in core, whose overlays and routing make them. A dock keeps
    `on_event` alone, as its operation is no value.

  Refused: traits that hold the rows, which an app has to import; one general row, which makes every
  use of a text field a `match`; the events in core, which then knows widgets by name; an
  `Edit<String>` from a text field, which copies the text at every key.
- **`GpuPaint` stays in core, with wgpu.** Its contexts hand the app wgpu types, and `Window` keeps
  the callbacks. The wgpu list in `clippy.toml` stays, to hold those types to one module. Refused:
  an erased `Any` callback, as
  [egui's](https://docs.rs/epaint/latest/epaint/struct.PaintCallback.html), whose cast can fail; a
  crate for it alone, which cannot sit below core, as it needs core's `TextShaper`.
- **`GpuInitCtx` and `GpuFrameCtx` lose `#[non_exhaustive]`**, which stops the renderer, now another
  crate, from building them. egui's `PaintCallbackInfo` is open too. Refused: a constructor of nine
  arguments.
- **The system clipboard moves to the host**, as egui and iced keep arboard in their winit crates.
  Core declares what it writes through, and tests script the same trait, so the `Primary` enum and
  its `cfg`s go:

  ```rust
  pub trait SystemClipboard: fmt::Debug {
      fn text(&mut self) -> Result<String, ClipboardError>;
      fn image(&mut self) -> Result<Option<Image>, ClipboardError>;
      fn write(&mut self, content: Content<'_>) -> Result<(), Box<dyn error::Error>>;
  }
  // Clipboard::new(system: Option<Box<dyn SystemClipboard>>)
  ```
- **`window_frames` goes to the host whole.** Refused: its record half in core, which keeps the 35
  private items private. The presenter gives the record its damage base, its screenshots and its
  debug marks, so that is a redesign, and it keeps few tests in place, as most need widgets as well.
- **A leak is `#[doc(hidden)] pub`**, as `Recorder::fmt` is today: out of the docs, though an app
  can call it. Refused: plain `pub`, 220 more things to read past; internal traits, one per type and
  an import at each use.
- **What only another palantir crate names is under `palantir_core::parts`**, a `#[doc(hidden)]`
  module, and so in render. Each crate's root lists what an app gets, and `palantir` re-exports that
  list by name, never by glob.
- **What only tests reach is `pub` in a private module and re-exported in the crate's `internals`**,
  so a shipped build hides it. `unreachable_pub` goes off in core and render, as it reports such
  items; rustc still reports one that nothing uses.
- **`palantir-tests` is one library crate**: the tests are its unit tests, linked once
  ([matklad](https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html)), and the
  showcase's bench target runs its `bench::run`. Refused: a `tests/` folder per crate, a
  dev-dependency cycle each.
- **The tests of `palantir-widgets` stay**, with a dev-dependency on `palantir-host`, which does not
  depend on widgets; the host's few tests with widgets do the reverse.
- **The derives' paths hold.** They name `::palantir::widget::…`; core keeps `extern crate self as
  palantir` and its `widget` module, and an app finds the same paths in `palantir`.
- **Shared macros**: `fmt!` is core's and re-exported; `zone!` and `flag_set!` are `#[doc(hidden)]`.
- **The order inside a crate stays a test**: `module_order` is split between core and render.
- **Crates sit flat in `crates/`**, a folder named as its crate, as in Darkroom.
- **The four crates promise no stability**: `palantir` pins them with `=`, and their README says so,
  as Slint's [`i-slint-core`](https://docs.rs/i-slint-core).

## Plan

Each batch leaves the gate green. Moves have commits of their own.

**Batch 1, still one crate: moves**
- [ ] `renderer/render_plan.rs` to `damage`, `ui/window_frames` to `host`, whose
  private items of `ui` turn `pub(crate)`.
- [ ] `gpu/gpu_paint`, `gpu/device`, `gpu/error.rs` and `gpu/flag_names.rs` to a module `device`,
  below `ui`; the rest of `gpu` stays above it.
- [ ] State the new order in `module_order`: core's modules, then render's, then widgets and host.

**Batch 2, still one crate: changes**
- [ ] `SystemClipboard`, with its arboard side in `host`.
- [ ] `ValueEvent` and `EndEvent`, with the rows over them, in place of the three `impl` blocks on
  `Response<Edit<T>>`, `Response<TextEvent>` and `Response<TabOperation>`. `on_activate` becomes
  `on_change` at each use. Tests: each event gives its value to the row it is for and `None` to the
  others, and `on_change` of a `Button` and `on_end` of a `Slider` do not compile.
- [ ] `ui/edit.rs` to `widgets`, in a commit of its own.
- [ ] Two test helpers that a crate boundary would break become free fns of their test module: the
  `impl Harness<Edit<T>>` in `ui/edit.rs`, and `Response::<TextEvent>::typed` of the text field.
- [ ] `GpuInitCtx` and `GpuFrameCtx` without `#[non_exhaustive]`.
- [ ] The doc links that name a module above become code names; `module_order` refuses new ones.

**Batch 3: `palantir-core` and `palantir-render`**
- [ ] The facade's exception in `rust.md`.
- [ ] `cargo drive surface` follows a re-export into its crate, in the tool's own repository.
- [ ] Move the package to `crates/palantir`, the derive and the showcases beside it, and the paths
  in Darkroom.
- [ ] Lift the two out, with `parts`, `internals` and the forwarded features. `palantir` keeps
  widgets and host for now.
- [ ] Move the 115 test files to `palantir-tests`.
- [ ] Measure the frame benches against the commit before, and a rebuild after an edit in `widgets`.
  A slower frame is fixed before batch 4, or the cut goes back.

**Batch 4: `palantir-widgets` and `palantir-host`**
- [ ] Lift them out; `palantir` keeps re-exports alone.
- [ ] Fold the decisions into `AGENTS.md` and the crates' READMEs, delete this file, and
  drop the line in `docs/TODO.md`.
