# Palantir

A Rust GUI crate: an **immediate-mode authoring API**, **WPF-contract two-pass layout** (Hug
items shrink as CSS 2.1 auto table columns do, Fill items grow as WPF star tracks do), **wgpu
rendering**.

## Posture

- **Rewrite freely, except the public API.** No deprecation shims, compat aliases or migration
  helpers; the public API waits for a go-ahead (**Public API**).
- **Per-frame allocation is a regression.** After warmup a frame allocates nothing.
- **Micro-optimize freely**; a structural change for speed with no workload that needs it waits,
  with a note.
- **One behavior in every build.** Refused: a diagnostic on in debug alone.
- **One behavior on every platform is the direction, not a strict rule**: of two designs, take the
  one that behaves alike on more systems, and close a gap where that can be done well. One that
  stays says why where it is decided: it is speed alone, the system decides it (a person's
  settings, what a device can hold), or closing it costs more than it gives.
- **A relayout, a redraw or a repaint asked for is the last resort**: settle the state before it
  records, or in the pass that reads it, so the frame that brings a change shows it whole. A
  relayout, a second record pass, another frame or a repaint past what changed stays only where it
  is the idiomatic answer, with a comment at the site.
- **Nothing shows a frame late.** Where a layout leaves false what a pass read, the frame records
  again before it paints; the second pass is the price, and it is paid. A design whose missed case
  shows a frame late is refused, however much time it saves. What waits for the next frame all the
  same, as a hover that the layout moved, says why where it is decided.
- **Docs are starting positions**, this file included. When one contradicts the user's intent or
  the code, flag the conflict and ask.

## Architecture

Each frame rebuilds the tree and runs **record → layout → cascade → damage → encode + compose →
paint**, one top-level module per step. Color is linear-RGB f32 on the CPU; the GPU encodes sRGB
at the swapchain write. The compiler holds the order of the crates:

```text
palantir-core ─┬→ palantir-render ──→ palantir-host ─┬→ palantir    re-exports alone
               ├→ palantir-widgets ──────────────────┤
               └→ (palantir-host)                    └→ palantir-tests    unpublished
```

Within a crate a top-level module imports only modules to its left, by its full `crate::` path
(`internals::module_order` of `palantir-tests` tests it):

```text
core    common → primitives → {animation, text, display, window, clipboard, image_registry,
                               diagnostics, effect, panels}
               → {shape, icons, gpu_paint} → scene → layout → cascade → {damage, input}
               → theme → ui → widget_core
widgets {axis, domain, recipe} → layouts → the widgets' theme files → theme → widgets
render  common → {renderer, device} → gpu
host    driver → host
```

and so do the submodules of `primitives`:

```text
{math, preference, reduction} → packed → color → geometry → value_check
       → file → {brush, identity, layout, text} → effect → {paint, input}
```

- **The order is stated one level down only where layers exist**, in `primitives`, `gpu`, `ui`,
  `host` and `host::window_frames`; the widgets are held to no import circle. Refused: tiers for the
  widgets, a list each new one edits; the check on every folder, as `shape`, `layout` and `text`
  hold circles inside one concept.
- **Color is a layer of its own, below geometry and brushes**, as a colored mesh, an effect's
  parameters and a brush all hold one. Linebender splits its crates so: `color`, then
  [`kurbo`](https://docs.rs/kurbo/latest/kurbo/)'s geometry, and
  [`peniko`](https://docs.rs/peniko/latest/peniko/)'s brushes over both. Refused: color among the
  paints, which ties geometry and effects to them in a circle.

### Crates

- **Four crates and a facade.** `palantir-widgets` and `palantir-render` do not see each other, and
  `palantir-host` names no widget. `ui`, `theme` and `widget_core` stay in core, as
  [`masonry_core`](https://github.com/linebender/xilem/tree/main/masonry_core) holds the app, the
  passes and the widget base, so `Response` stays one type. Of a theme, core holds the base and
  carries the parts: the look of the stock widgets is a part of `palantir-widgets`. Refused: one
  crate, where any module calls any `pub(crate)` item; the winit host apart, as egui, iced and
  masonry have it, which hides nothing more here and can be cut later on its own; `ui` and `gpu`
  apart as well, which turns 300 items more `pub` ([facts](docs/research/2026-12-28-crates.md)).
- **`palantir` re-exports the four by name and holds no code**, as
  [iced](https://github.com/iced-rs/iced/blob/master/src/lib.rs) and
  [masonry](https://github.com/linebender/xilem/blob/main/masonry/src/lib.rs) do: an app keeps one
  dependency. An item is listed in its crate and here. Refused: an app on core, widgets and host by
  name, which spreads the split over every import and the derives' paths; a glob, which exports what
  nobody chose.
- **`crates/` holds the library, its derive and its tests, `examples/` the apps built on it**, each
  a package named as its folder, as [iced](https://github.com/iced-rs/iced/tree/master/examples) and
  [ratatui](https://github.com/ratatui/ratatui/tree/main/examples) keep theirs.
- **The four promise no stability**: `palantir` pins them with `=`, and their READMEs say so, as
  Slint's [`i-slint-core`](https://docs.rs/i-slint-core).
- **The widgets stand on core's public API alone**, so an app can write any of them itself, as in
  Flutter ["no layer has privileged access to the layer
  below"](https://docs.flutter.dev/resources/architectural-overview). A test holds each shipped line
  of them to it (`internals::boundary`). What one of them needs is a public call that serves
  any widget, not that one. Refused: hidden calls for the stock widgets, with which none of an app's
  own is as good; a call for each caller, twice as many as the general ones.
- **The stacks, wrap stacks, canvas and grid are widgets' code too**, in `layouts` of
  `palantir-widgets`, on the public `Layout` an app's own panel implements, and core names none of
  them. What one of them needs is a public call, as for the widgets. The module docs of `panels` in
  core and of `layouts` hold the decisions. Refused: a crate of their own, a boundary that holds
  nothing more.
- **What palantir's crates share is under `parts`**, a module of core and of render that the facade
  does not re-export, so what an app cannot name it cannot call, which the compiler checks: Rust has
  no visibility between `pub(crate)` and `pub`
  ([reference](https://doc.rust-lang.org/reference/visibility-and-privacy.html)). A test holds the
  types that leak through an exported signature to none (`internals::boundary`). Render and the host
  are halves of one engine, and what they share is the recorded frame; an app that draws its own has
  `GpuPaint` and effects. Refused: a public renderer interface, which freezes the tree, the layout
  and the lowering for a user nobody has named; plain `pub`, the frame's insides for an app to read
  past; `#[doc(hidden)]`, a convention that tools honor and the compiler does not
  ([cargo-semver-checks](https://predr.ag/blog/checking-semver-for-doc-hidden-items/)).
- **An app's handle is a newtype over its insides, and the inner type gives them**, as
  `WindowParts::of(&window)`, as Slint's `Window(pub(crate) WindowInner)`
  ([`api.rs`](https://github.com/slint-ui/slint/blob/master/internal/core/api.rs)) and
  [C-NEWTYPE-HIDE](https://rust-lang.github.io/api-guidelines/future-proofing.html). Refused: a
  method that takes a token only palantir's crates can name, which stays among the app's methods; an
  extension trait, one per type and an import at each use; a view struct of borrowed fields, built
  at each access and twice, for `&` and `&mut`.
- **A handle holds all its fields in its parts**, its private ones too, so one borrow lends any two:
  the host sweeps a window's memory while it reads the forest beside it. Refused: a `Recorder` with
  its `Window` outside of its parts, which cannot lend both.
- **A handle whose fields only its own crate reads has no parts type**: what another crate does with
  it is a function of `parts` that takes it, as `parts::commands::next(&mut commands)`.
- **An image, an icon set, an effect and a GPU painter keep a handle type each**: an image is freed
  alone, icon sets in batches, an effect never, and a painter is edited. A window that draws
  one its own host never loaded panics, whichever it is. Refused: one generic handle, with a flag for
  each difference; a placeholder, which hides the mistake.
- **A rule about a plain value that only drawing or a host needs is a function of `parts`**, as
  `parts::corners::fit`, or a constructor of the internal type it makes, as
  `FillAxis::of(&gradient)`; core calls the same one. Refused: a parts type for each value, whose
  fields are public already.
- **What no other crate's shipped code calls is `pub(crate)`.** A test of another crate reaches it
  through a public call that says the same, else through the file's `internals`.
- **`cargo surface` asks a doc of each exported item, field, variant and member**, through the
  re-exports that rustc's `missing_docs` does not follow, so the lint is on in the facade alone.
  Refused: the lint in core, render, host and widgets, which asks a doc of whatever `parts` lists; a
  doc on each internal field, which restates its name.
- **`window_frames` is the host's whole.** Refused: its record half in core, as the presenter hands
  the record its damage base, its screenshots and its debug marks.
- **The system clipboard is the host's**, behind core's `SystemClipboard`, as egui and iced keep
  arboard in their winit crates.
- **A type is erased in a few files of core, one for each kind of value**: a store
  (`common::type_slots`), an event (`ui::routing::erased_event`), an action on its way out
  (`ui::routing::row_store`), a theme part (`theme::part_slot`) and a GPU view's painter
  (`gpu_paint::painted_view`). An app picks those types, so the sets are open. `clippy.toml` refuses
  the calls that cast back or tell a type elsewhere, and what compares or hashes a type says so with
  an `expect`. Refused: one file for all, as the five go back to their type by different rules;
  egui's [`IdTypeMap`](https://docs.rs/egui/latest/src/egui/util/id_type_map.rs.html) is one file
  for one job, its widget memory.
- **Erased values stay in a `Vec` for each type, not as bytes in one buffer**, as Bevy's
  [`CommandQueue`](https://github.com/bevyengine/bevy/pull/6391) keeps its commands. A mistake with
  the bytes corrupts memory, where the checked cast panics, and they save about 2 % of a frame's CPU
  time and no warm allocation ([facts](docs/research/2027-01-01-closures-as-bytes.md)). A real page
  that records thousands of rows would reopen it for rows, maps and handlers, which are written once
  and cleared together; state, animations and layouts are swept or walked by type, which a typed
  `Vec` serves better.
- **`GpuView` is there to host a complex 3D scene at full speed**, as a modeling suite's with
  several viewports on one scene, and not only a small picture. That settles what its API owes: the
  scene's GPU resources exist once however many views show it, a view at rest costs nothing, and a
  frame neither copies nor compares the scene. Refused: an API shaped for a cube or a chart alone,
  whose costs grow with the views and the size of the scene.
- **The device is render's, and `GpuPaint` alone is core's with wgpu**, as `Window` keeps the
  callbacks: a paint gets wgpu's own `device` and `queue`, as
  [egui-wgpu](https://github.com/emilk/egui/blob/main/crates/egui-wgpu/src/renderer.rs) and
  [iced](https://github.com/iced-rs/iced/blob/master/wgpu/src/primitive.rs) hand theirs. Refused:
  `Gpu` in the two contexts, which brings the device's request, requirements and health into core
  for one field; the callbacks behind `Any`, for a core with no wgpu, which moves a mismatch to run
  time.
- **The WGSL that pipelines and effects share is core's, in `effect::wgsl`**, as the contract an
  effect is checked against at its load includes it; what the pipelines alone include is render's.
- **Core and render have no `winit` feature**: what only a window reaches, as `SurfaceError`,
  compiles there always, and `palantir` gates its re-export. Refused: a feature of each crate for a
  few items that need no dependency.
- **An example is tested in the crate it documents**, whose hidden lines import by that crate's own
  name, as [bevy's](https://docs.rs/bevy_ecs) do, and a doc names a crate above in plain code, which
  no link reaches. Refused: a dev-dependency on `palantir`, a circle that builds each crate's unit
  tests after all the others.

### The parts of a frame

Each host drives its windows' frames, and each window's frames own five parts that know neither the
host nor each other, but for the schedule's plan and the dispatcher the rounds run
(`crates/palantir-core/src/ui/AGENTS.md`, **The parts of a window**):

```text
WinitRuntime → NativeWindow ───┐
Harness → HeadlessWindow ──────┼→ WindowFrames ─┬→ Ui → Recorder → Window
OffscreenHost → HeadlessWindow ┘                ├→ Dispatcher     edges → rows, handlers → actions
                                                ├→ UpdateRounds   actions → App::update → commands
                                                ├→ Engines        layout → cascade → damage
                                                ├→ FrameSchedule  why the next frame runs
                                                └→ Presenter      encode + compose → submit
```

A subsystem's decisions sit in an `AGENTS.md` beside it; read it before changing the subsystem:

| file | covers |
| --- | --- |
| `crates/palantir-render/src/gpu/AGENTS.md` | rendering, `renderer` included: shapes on the GPU, the rounded clip, GPU memory, the swapchain, device loss |
| `crates/palantir-core/src/shape/AGENTS.md` | shapes and their paints, effects |
| `crates/palantir-widgets/src/widgets/AGENTS.md` | widgets |
| `crates/palantir-core/src/input/AGENTS.md` | chords, labels, the wheel, activation |
| `crates/palantir-core/src/theme/AGENTS.md` | what a theme is, and how a window shows one |
| `crates/palantir-widgets/src/theme/AGENTS.md` | the look of the stock widgets |
| `crates/palantir-core/src/ui/AGENTS.md` | actions: `App`, `Window`, `Ui`, rows, commands; reductions; the parts of a window; why a frame runs |
| `crates/palantir-host/src/host/AGENTS.md` | hosts and the harness |
| `examples/palantir-showcase/benches/AGENTS.md` | benches, measuring, profiling |
| `examples/palantir-showcase/AGENTS.md` | the gallery |
| `examples/first-light/AGENTS.md` | the sample app |

## Platforms

- **OpenGL is a must-have fallback**: palantir runs on single-board computers whose GPU has no
  Vulkan driver, so a frame draws the same there as on Vulkan, and a fault of wgpu's GL backend is
  fixed in wgpu, not avoided by dropping the backend. CI runs the tests on Mesa's software OpenGL
  too, as `WGPU_BACKEND=gl cargo gate-test` does on Linux. Refused: Vulkan and Metal alone, which
  leaves those boards with no window.
- **OpenGL opens only where no other backend has a device on a GPU** (`GpuInstance`), as its
  instance alone costs a driver's start and, on Windows, a hidden window that wgpu has crashed on
  ([gfx-rs/wgpu#9760](https://github.com/gfx-rs/wgpu/issues/9760)). It opens before Vulkan on the
  CPU is taken. Refused: one instance of every backend, which has each Vulkan machine pay for it.
- **wgpu comes patched from [a fork](https://github.com/xorza/wgpu)** through `[patch.crates-io]`,
  with fixes of its GL backend, and of a wait that ends the process on a lost device, that no
  release holds yet; the fork's commits say what each fixes. The patch goes with the first release
  that holds them. Refused: `git` beside `version` on the dependency, as an app that uses wgpu too
  then holds two of it. Cost: cargo reads a patch from the root workspace alone, so an app that runs
  on OpenGL, or paints offscreen, states it too.
- **Vulkan, Metal and GL; no Direct3D**, by the owner's choice. A machine with neither Vulkan nor a
  GL whose fragment shaders read storage buffers gets a refusal that names why; compute is not asked
  for, as no pipeline here uses it. CI runs Mesa's lavapipe on Windows, as
  [wgpu's CI](https://github.com/gfx-rs/wgpu/blob/trunk/.github/actions/install-mesa/action.yml)
  does. Cost: old Intel GPUs and driverless VMs on Windows may have nothing to draw with.
- **A transcendental float function goes through `primitives::math::libm_ext`**, as
  `clippy.toml` enforces, so a result has the same bits on every system, as `bevy_math::ops`
  routes them. It stays the trait Darkroom's `common::Libm` is: free functions in one alone would
  give the two a spelling each.

## Dependencies

- **A crate stays for what palantir should not write**: the GPU, windows, text shaping, SVG and the
  clipboard. What palantir needs a small part of is written here, where a crate costs more of the
  tree than its code saves. Refused: a git dependency, which `cargo publish` refuses.
- **A thread starts through `common::thread`**, which names it; `clippy.toml` refuses the direct
  calls. One thread waits for everything a platform's `SystemWatch` follows, and none where the
  system calls back by itself, as macOS does. Refused: a thread for each source, which sleeps
  beside the others.
- **One worker does ahead of time what would stall a frame** (`common::worker`): it scans the fonts,
  then builds the pipelines no frame has drawn. Work moves there only where a frame can go on
  without it; what a frame needs now it does itself, or waits for where the worker has begun it, as
  Bevy keeps a pool apart for work "that may span across multiple frames"
  ([`AsyncComputeTaskPool`](https://docs.rs/bevy/latest/bevy/tasks/struct.AsyncComputeTaskPool.html)).
  - Refused: to skip a draw until its pipeline is ready, as Bevy and Unreal do ([PSO
    precaching](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine)),
    which shows a window with no text; an enum of all jobs, which would have core name render's
    types; one the backend owns, which a lost device would end; an app's jobs on it, as a long one
    would hold up palantir's.
  - Cost: a quit waits for the job that runs, seconds on a single-board computer's first launch.
- **SVG icons and glyphs rasterize in the frame**, as their size is known only there and late they
  would leave a hole; iced rasterizes SVGs in the frame too
  ([`vector.rs`](https://github.com/iced-rs/iced/blob/master/wgpu/src/image/vector.rs)). Cost: a
  very large icon takes milliseconds of its first frame
  (`docs/research/2026-12-29-pipeline-builds.md`).
- **Work a person waits to see takes a `Worker` of its own**, under another name, as a text
  editor's parses or a PNG's decode: on a first launch it would queue behind the pipelines, about a
  minute on a single-board computer.
- **Logs go through `log`**, the facade wgpu and winit already log through, so an app's logger,
  or `tracing` through its `log` bridge, gets palantir's records beside theirs. Refused: `tracing`
  itself, three crates more for events alone, as palantir opens no span.

## Public API

- **Never change it on your own.** Adding, renaming, removing or re-signing an exported item waits
  for a go-ahead: propose it, then stop.
- **No caller is no reason to remove.** An item goes when it is wrong for the surface: a second
  spelling of the canonical one, obsolete, unidiomatic or ambiguous.
- **Match its neighbors**: read what new surface will sit beside and match its names, argument
  shapes and order.
- **`palantir::widget` holds what only a widget's author names**: an item sits there only when no
  root-exported method takes or returns it, or only a root trait's methods name it, for the trait's
  implementors. A trait that only bounds a root method's parameter (`Animatable` on `Ui::animate`)
  stays in `widget`, as an app names it only to implement it. `widget::domain` exports each kind's
  predicate; the checkers that assert stay crate-private, as a caller wants to test a value, not to
  panic on it.
- **`validate` returns why a value is refused, `assert_valid` panics with it**, the second
  crate-private, as naga's
  [`Validator::validate`](https://docs.rs/naga/latest/naga/valid/struct.Validator.html#method.validate)
  returns its error. Refused: a public check that panics, which its name does not say; a public
  `is_valid`, which leaves each widget to word the rule.
- **An exported item that breaks a rule below is a bug.** `cargo surface` writes the surface to
  `docs/API_SURFACE.md`, which CI compares with the tree, and fails on an item with no doc
  (`cargo install --locked --git https://github.com/xorza/drive`).

### Kinds of type

- **Builder**, consumed by `show`, `build` or `Ui::add_shape`: setters are bare, take and return
  `Self`.
- **Typestate builder**: a builder whose last type parameter names a mode that changes which
  methods exist, its common mode the default, as `EffectPaint<U, K = ColorEffect>`: the setters
  every mode has sit in one `impl`. Refused: a mode checked at run time, whose wrong branch is an
  `unreachable!`; a mode one constructor alone uses, as for a menu whose open state its caller
  keeps: `Menu::open_at` opens one under an id, and a `Popup` is the float an app holds open.
- **Value**, stored, passed or compared: a chaining setter is `with_*`, and one without `self`
  constructs, as `Vec::with_capacity`; a shorthand with no argument keeps its adjective
  (`TextStyle::bold`). So one edge of a `Spacing` or side of a `Corners` is `with_top(8.0)`, and the
  bare name only reads. Refused: a constructor for one edge, as iced's
  [`padding::left`](https://github.com/iced-rs/iced/blob/0.14.0/core/src/padding.rs), which leaves the
  reader no name and sets no second edge.
- **Plain data**: public fields, no invariant, checked where it enters.
- **Checked value**: private fields behind a checked constructor; a newtype unwraps through
  `get()`.
- **Flag set**, `flag_set!`: named flags, `NONE`, `ALL`, set operations, never its bits.
- **A macro or a derive stays where a slip by hand is silent**: a field left out of a `Lerp`, a key
  in one of `shared_key!`'s two tables and not the other.
- **Sealed trait**: a public marker over a crate-private supertrait.
- **Error**, `*Error`: an enum of the cases a caller tells apart; a foreign cause as `source`,
  never also in `Display`
  ([error-handling project group](https://blog.rust-lang.org/inside-rust/2021/07/01/What-the-error-handling-project-group-is-working-towards.html)).
  A one-case error is a struct named for what failed, as std's `ParseIntError` and `RecvError`.
  An error whose cases the device, the system or a host adds to is `#[non_exhaustive]`; one that
  says which of palantir's own rules an input breaks is exhaustive, so a caller's match shows a new
  rule. Refused: the mark on none, with which each new device or host failure breaks every caller's
  build.
  A case that wraps another error is transparent where it adds no context, its `Display` the
  inner one's and its `source` the inner one's `source`, as `PlayError::Locate` is; one that
  adds context names its own failure and returns the inner error from `source`. A test walks
  every exported chain and holds that no message prints twice.

### Names

- **Spelling**: American, whole words. An abbreviation stays where a web search for it finds the
  meaning: a term of the field (`uv`, `lut`, `ime`, `sdf`, `ppem`), a format, a math function or a
  unit. As Google's C++ guide, "probably OK if it's listed in Wikipedia"
  ([Choosing names](https://google.github.io/styleguide/cppguide.html#choosing-names)), and
  Swift's, "easily found by a web search"
  ([Terminology](https://www.swift.org/documentation/api-design-guidelines/#use-terminology-well)).
  A short form of our own is a fixed one or one of these, singular or plural: `id`, `x` `y` `w`
  `h`, `min` `max`, `dt`, `bbox`, `eps`, `inf`, `ctrl` `alt` `mods`, `fmt`, `config`, `spec`,
  `stats`, `params`, `attrs`, `args`, `buf`, `len`, `rec`, `avail`, `op`, `src` `dst`, `lo` `hi`,
  `def`, `ident`, `init`, `iter`, `req`, `seq`, `num`, `ty`, `str`, `info`, `ref`, `sub`, `coord`,
  `win`, `acc`, `dim`, `vis`, `mag`, `pre`, `diff`, `alloc`, `approx`, `tl` `tr` `bl` `br`,
  `cmds`. One letter may stand before an axis or an operand: `dx` `dy`, `cx` `cy`, `iw` `ih`, `ha`
  `hb`. Refused: a closed list of every abbreviation, which each new term of the field breaks;
  any word std uses, which a reader must look up; a local's initials (`lc` for a `PlaneCascade`),
  which only its author can read. A setter's one argument may be a letter its type names
  (`padding(p)`), `px` for a length; a `bool` is named for the setting (`editable(editable)`).
- **Fixed short forms**: `idx`, `pos`, `ctx`/`Ctx`, `dir`, `bg`, `col`, `exec`, `desc`, `cur`,
  `prev`, plurals with `s`; prose, strings and test names keep whole words. A foreign name keeps
  its own.
- **A shape is geometry, a paint what covers it.** *Shape*: a rect, circle, arc, triangle, line,
  curve, polyline, text or mesh laid out in a rect. *Paint*: `Paint` for a box, `Stroke` for a
  line, a color for text, a tint for a mesh, `ImagePaint`, `IconPaint`, `EffectPaint`. *Fill* is
  a box's brush; *brush* a color or a gradient; *border* a box's edge, inside its rect; *stroke* a
  line's paint, centered on its path; *tint* multiplies an image, an icon or a mesh; *fit* is how a
  point shape, an icon or an image fills its rect.
- **`Chrome` is a node's box**, its corners and its `Paint`, a node's box and a modal's scrim alike,
  as Flutter's `BoxDecoration`; `with_fill`, `with_border` and the rest are sugar over `Paint`'s.
  `bg` is a background color alone. Refused: `background` for a `Chrome`, which holds more than a
  fill; "chrome" for a widget's scaffolding; a scrim type beside it.
- **What is behind**: *backdrop* is the pixels painted under a shape, which a backdrop effect
  reads; *material* a backdrop effect a box wears under its fill; *barrier* what stands between an
  overlay and the layers below. Refused: "pane" for any of them, the dock's word.
- **Constructors**: `new` first; a named one names the kind (`Panel::hstack`); `from_*` converts;
  `on(&snapshot)` attaches an overlay, `for_id(id)` by id. No widget constructor takes `ui`. Refused:
  `Panel::row` and `col` for `hstack` and `vstack`, a change of every call that makes none clearer.
- **Setters** name the setting (`padding`, not `set_padding`). A boolean takes a `bool`; more
  values an enum, passed to that one setter (`visibility(Visibility::Hidden)`). Refused: a setter for
  one of its values beside it (`hidden()`), a second route a reader must compare. `default_*` is a
  fallback, `start_*` a first-frame state; placement alone is a preposition (`at`, `beside`).
- **An axis is sized alone**, by `width`, `min_width` and the rest, which leave the other axis as it
  is, and `size`, `min_size` and `max_size` are sugar that sets both. `Sizing` is the one vocabulary.
  Refused: constants for a pair (`FILL_W`), a second one, which resets the axis it does not name.
- **A widget over an app's own children has a `gap`** (`Panel`, `Popup`, `RadioGroup`); one that lays
  out its own parts takes theirs from its theme slot, which `style` sets for one instance. The
  exception is `Expander`: its body is one child as a rule, and an app with more puts them in a
  `Panel`. Refused: a `gap` on the widgets that lay out their own parts, a second route to the slot's.
- **Getters** are the noun, never `get_*`; a command is a verb (`focus`, `open_window`), and a
  setting `x()` / `set_x(v)`. A read of what the pointer or the modifiers hold wakes the frame its
  change lands in. One that wakes none is `peek_*` and palantir's own, as what an app draws from it
  goes stale.
- **Conversions** as std: `as_*` views, `to_*` computes, `from_*` goes back.
- **Predicates**: a method that answers yes or no is `is_*`, `has_*` or `can_*`, as std's `is_empty`
  and `is_finished`, or a third-person verb for a relation (`contains`, `matches`). The read of a
  setting keeps the setting's name (`Authored::focusable`), as a public field does
  (`Response::disabled`). Refused: a bare participle (`hovered()`), as egui names its `Response`'s,
  which reads as the thing hovered, as `Input::hovered` is, and stood beside `is_pressed`.
- **Participles** for derived values (`scaled_by`). What happened is a row, `on_*` (`on_click`).
  Algebra is a verb, as std names it (`union`, `clamp_to`).
- **Ids**: derived ids are `*_id` associated functions, the root's id first; a part's id is
  `id.with("part")`, and a fixed id a constant, by `WidgetId::named`.
- **Sentinels**: `NONE` holds nothing, `ZERO` is geometric, `TRANSPARENT` a color, `ONE` or
  `IDENTITY` multiplicative, `ALL` a full set, `EMPTY` empty text.
- **Units**: lengths are logical pixels with no unit in the name, device pixels say `physical`;
  angles are radians, a fraction of a circle a `turn`, time a `Duration`, other units named in full
  (`refresh_millihertz`). A multiplier is a `factor`, a share a `ratio` or `fraction`. A color is linear `RgbaF32`; `SrgbaU8` is bytes.
- **Lines and corners**: a line's `width`, a bar's `thickness`, one `radius`, four `Corners`.

### Arguments

- **Concrete types**, so a setter can be `const`; `impl Into<T>` only for shorthand a call site
  wants: numbers and tuples for geometry, a color for `Brush`, text.
- **A shorthand stays where it spares a call site a nested value or a struct**, as
  `TranslateScale::from_scale(2.0)`, `Gradient::centered_radial(ramp)` and a bare `Material` as a
  paint do, by a `From` impl and an `impl Into` parameter where they serve. Refused: one that only
  respells an equally short call, as a `From<Chrome> for WidgetLook` beside `WidgetLook::new`, which
  leaves a reader to check whether the two differ.
- **Required input goes in the constructor**, optional input through setters.
- **A fact of a headless host** (system scale, refresh rate, color scheme, reductions) goes in its
  builder, as each other fact does, and has a setter, as a test changes it mid-run. Refused: the
  setter alone, which costs each caller its one-line build; one struct of them all, as a call sets
  one fact and would reset the others.
- **Text** a widget reads during the frame takes `impl Into<TextInput<'a>>`.
- **Many results** from a per-frame call go into `&mut Vec<T>` or a borrowing iterator.

### Input validation

Every public input meets two questions, as WPF asks them: *validation* of the value alone,
*coercion* against its context. The kinds are in `primitives::math::domain`.

1. **Coercion is total, silent and documented**: a list shrinks, a min above its max raises the
   max, as in CSS and WPF.
2. **Validation follows the source**: per-frame authoring takes a release `assert!` with
   `#[track_caller]`, as a wrong value never draws quietly; cold configuration a release
   `assert!`; data from outside the program an `Option` for
   one rule, a `Result` with an error enum for several. A rule a type can hold needs no assert:
   a count of at least one is a `NonZeroU16` or `NonZeroU32`, and a rate that may be unknown an
   `Option<NonZeroU32>`, so zero cannot be passed
   ([C-VALIDATE](https://rust-lang.github.io/api-guidelines/dependability.html#c-validate):
   static enforcement first).
3. **Plain data stays plain**, checked where it enters a widget, a shape or a node.
4. **A theme is held to one set of kinds**, `primitives::value_check`, whether a file or code made
   it: a file as it is read, a style built in code where a widget is given it, a whole theme as it
   loads. Its lengths stop at 8192 px, more than any window shows, so the sums a widget makes of
   them still pack. A paint built in code is held to what it packs, as a paint given to a widget
   is: a corner radius of 9999 px is a usual pill. Refused: lengths in code held to "finite" alone,
   which let a knob of 140,000 px through to a panic inside palantir.
5. **An index into a list that changes is coerced**; a handle the crate minted that names nothing
   panics.

Every numeric parameter's doc names its kind; every setter that can panic says so under
`# Panics`.

## Verification

The gate, from the root, each an alias in `.cargo/config.toml`, `gate-doc` beside the rest:

```
cargo fmt --all && { cargo gate-doc & cargo gate-lint && cargo gate-lint-nowinit && cargo gate-kit && cargo gate-ship && cargo gate-ship-nowinit && cargo gate-test && cargo gate-test-nowinit && cargo gate-doctest && wait $!; }
```

`gate-doc` runs rustdoc on one core for most of a minute, so it runs beside the other lanes, in a
build directory of its own, as cargo locks one for each command. `wait $!` makes the chain's status
`gate-doc`'s too; a chain that fails before it leaves `gate-doc` to finish and print alone.

**Run it once the work asked for is done, and before each push**: master takes direct
pushes, and CI runs the same lanes on three OSes. A filtered `cargo gate-test <name>` is the
cheapest check of an edit. Run the aliases, not cargo with flags of your own, which builds
another copy of the crates.

- **A public API change** runs `cargo surface`; what it writes goes in the change's commit.
- **A rendering change** runs `cargo visual [filter]`, the visual suite with its goldens. They are
  local to an adapter: run the unchanged tree first and rewrite stale ones with `UPDATE_GOLDEN=1`;
  a failure leaves its images in `examples/palantir-showcase/tests/visual/output/<name>/`.
- **The gate runs the visual tests that need no golden**, on every system: those that probe pixels
  or hold one render to another, the only check that a partial repaint equals a full one pixel for
  pixel. A test that draws a golden is `#[ignore]`d.
- **A change a user can see** ends with `cargo shot SCRIPT` over the showcase, or `cargo shot-app
  SCRIPT` over the sample app, `--against DIR` marking what moved; goldens are a test, never a viewer.
- **A change in how keys, chords or the input method reach a window** runs `cargo gate-window` on
  macOS and on Windows, which play Option chords and a Korean composition into a real window. It
  takes the focus and turns a keyboard layout or an input method on while it runs, so the gate
  leaves it out and CI runs it on both. Refused: it as an `#[ignore]`d test, which runs off the main
  thread, where macOS opens no window.
- **A bench change** runs `cargo bench-once`; read
  `examples/palantir-showcase/benches/AGENTS.md` before measuring.
- **CI runs on [`xorza/rust-ci`](https://github.com/xorza/rust-ci)**, x64 at x86-64-v3 as a local
  gate builds. Refused: a `RUSTFLAGS` env, which replaces the config's flags.
- **The tests without `winit` run on every OS**, as those with it do. Refused: Linux alone, as
  clippy sees that the build holds elsewhere and not that its tests pass.
- **Every test needs a GPU adapter**; a headless machine a software Vulkan driver (lavapipe).
- **A slow first Metal call can be the build folder**, which Metal lists: `cargo clean`.
- **A slow `gate-doc` is the index in `target/doc`**, which rustdoc only adds to: `cargo clean
  --doc`.
- **`--all-features` is clippy's alone**, as `profile-with-tracy` opens a socket in tests.
- **A manifest follows the Rust style guide's [Cargo.toml
  conventions](https://doc.rust-lang.org/nightly/style-guide/cargo.html)**, its sections in the
  [Cargo reference](https://doc.rust-lang.org/cargo/reference/manifest.html)'s order. Refused:
  dependencies grouped by blank lines or by origin, an order no tool holds and each edit drifts
  from.

## Non-shipping code

One feature, `internals`, opens what does not ship. Every alias that builds a test, a bench or an
example turns it on, by `--all-features` or `--features internals`, but `gate-kit`. No crate
dev-depends on itself: the edge made cargo build each crate's unit tests after its library.

- **`palantir-tests` holds the tests that need a crate above their own**, most of which lay out
  widgets through `Harness`, and the benches that need one; a folder mirrors its crate's. One
  library, its tests linked once
  ([matklad](https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html)). A test that
  needs its own crate alone sits beside its code. Refused: a dev-dependency on a crate above, with
  which cargo links two copies of a crate, whose types differ
  ([resolver](https://doc.rust-lang.org/cargo/reference/resolver.html#dev-dependency-cycles)). The
  one folder of integration tests is `palantir-host`'s `tests/window`, which needs the main thread.
- **A bench of what render draws with alone sits in render, beside its code**, and the bench kit
  with it; the one bench target runs them through `palantir-tests`. Render then opens to other
  crates only what they reach. Cost: criterion as an optional dependency, behind `internals`.
  Refused: every bench in `palantir-tests`, for which render opened its passes to every crate; a
  bench target for render, a second release link.
- **`palantir-widgets` tests itself through `palantir-host`**, and the host's tests that drive
  widgets the reverse: neither depends on the other as it ships. The two dev-dependencies are paths
  with no version, which `cargo publish` strips.
- **The widgets' tests call the public API alone**, so an app can test a widget of its own as well.
  `gate-kit` builds them with no feature on, so the compiler refuses what the features open, and
  `internals::boundary` holds them off `parts`, which ships. What they share is in `tests_kit`, as
  an app could write it; a test that looks inside the engine sits in `palantir-tests`. Refused: a
  search of the source for both, which misses a hidden method of a public type.
- **A reach-in to private items** sits at the end of its file, in the module its callers name:
  - `internals` under `#[cfg(feature = "internals")]`, for a bench or another crate's test;
  - `test_internals` under `#[cfg(test)]`, for tests of other files of the crate;
  - the private `tests`, where the file's own tests alone call it.

  Never `any(…)`. What another crate reaches is `pub`, and each crate's own `internals` lists it by
  name. The methods of a helper type stay together, unless one needs the other gate. Refused: one
  module with a gate on each test-only item; every helper in `tests`, which opens it to the crate.
- **A counter tests or benches read is a `Probe`**, kept under `internals`, so a bench runs with the
  counters live, for 0.3 to 1.1 % of a frame; a shipped build holds none. One bumped in a loop over
  what it counts slows that loop, so it is a `#[cfg(test)]` field that its own crate's tests read.
  Refused: a second feature for the counters of tests alone, which split the hidden helpers in two
  for the few that read one.
- **A crate's `internals`** holds the fixtures it shares, **`bench.rs`** sits at the place of the
  code it measures, and core's **`golden`** compares images under `feature = "png"`. The test and
  bench GPUs sit in render's `gpu`, which `clippy.toml` keeps the wgpu types in; a process holds one
  test GPU instance (`gpu::test_gpu`).
- **Items code outside the crate calls are `pub`**; the rest are `pub(crate)`.
- **A showcase is a crate**, as egui's
  [`egui_demo_lib`](https://docs.rs/crate/egui_demo_lib/0.34.0/source/README.md): it reaches the
  public API alone, and the nowinit lanes leave it out. Refused: the tour in `src` behind a feature,
  which reaches crate privates.
- **A gallery and an app stand side by side.** `palantir-showcase` has a page for each feature, live
  over its code, and holds the benches and the integration tests, which run over both crates.
  `first-light` is one sample app, which shows the parts at work together. Refused: a second gallery,
  as a change palantir forces on a page then lands in both; an app alone, which hides what each part
  can do.
- **The example apps share one command line**, `examples/shot`: the page to open, a script to play with
  no desktop, the log and the report of an error. A sample holds only what an app's author would
  write.
- **The frame benches run over the showcase's Controls page**, so a number comes from a screen a person
  opens; the page holds no bench code. Refused: a view of `first-light`, whose numbers compare with
  none of the machines measured before.
- **One oracle per property**, over every column it covers, and **one fixture per costly
  resource**, built once per test. No real sleep where the code takes a clock or a waker.
