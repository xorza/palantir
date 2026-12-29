# A boundary the compiler holds between an app and palantir's insides

An app that depends on `palantir` cannot name or call what only palantir's crates share, and no item
carries `#[doc(hidden)]`. The choice of this shape over plain `pub`, one crate, or today's marks is
the owner's (2026-12-29).

## Today

Counted on `f925b8e7f`; the last two in a copy with every mark removed.

- **598 items carry `#[doc(hidden)]`**, which hides them from the docs alone: each is `pub`.
- **146 are fields and methods of 60 types an app holds**, so `ui.input`, `window.clock` and
  `gpu.poll()` compile in an app. `Window` has 18, `Recorder`, `TextShaper` and `GpuPassStats` 7
  each, `Display` and `Gpu` 6, `Rect` and `ImageHandle` 5.
- **The other 452 no app can name**, as `palantir` re-exports by name and leaves them out: types,
  functions, `parts`, the feature-gated test modules, two derives. The mark is there so that
  `missing_docs` passes over them; without it the lint asks 475 docs of core and render.
- **The check that would hold the boundary is blind to it.** `docs/API_SURFACE.md` ends in the types
  that leak through an exported signature, `(none)`, and skips each hidden item: with the marks
  gone it lists 48, `Input`, `Forest` and `WindowClock` among them.
- **The test that holds the widgets to the public API looks for hidden names in text**, so a name
  something public has too, as `new`, passes unseen (`internals::widgets_public`).

## Decisions

- **The boundary is the facade's list of exports.** What an app cannot name it cannot call, which
  the compiler checks; Rust has no visibility between `pub(crate)` and `pub`
  ([reference](https://doc.rust-lang.org/reference/visibility-and-privacy.html)). Refused:
  `#[doc(hidden)]`, a convention that tools honor and the compiler does not
  ([cargo-semver-checks](https://predr.ag/blog/checking-semver-for-doc-hidden-items/)).
- **An app's handle is a newtype over its insides, and the inner type gives them**:
  `WindowParts::of(&window)`. As Slint's `Window(pub(crate) WindowInner)`
  ([`api.rs`](https://github.com/slint-ui/slint/blob/master/internal/core/api.rs)) and its
  `WindowInner::from_pub`
  ([`window.rs`](https://github.com/slint-ui/slint/blob/master/internal/core/window.rs)), and
  [C-NEWTYPE-HIDE](https://rust-lang.github.io/api-guidelines/future-proofing.html). Refused:
  a method that takes a token only palantir's crates can name, Slint's `InternalToken`, which stays
  among the app's methods and so keeps the mark; an extension trait, one per type and an import at
  each use; a view struct of borrowed fields, built at each access and twice, for `&` and `&mut`.
- **A handle holds all its fields in its parts**, its private ones too, so one borrow lends any two:
  the host sweeps a window's memory while it reads the forest beside it. Refused: a `Recorder` with
  its `Window` outside of its parts, which cannot lend both.
- **A rule about a plain value that only drawing or a host needs is a function of `parts`**, beside
  the ones there (`parts::corners::fit`), or a constructor of the internal type it makes
  (`FillAxis::of(&gradient)`). Core calls the same one. Refused: a parts type for each value, whose
  fields are public already.
- **An accessor beside a field goes**: `Window::input()`, `Window::cascade()` and
  `Recorder::overlays()` are second routes to `parts.input`, `parts.input.arranged.cascade` and
  `parts.overlays`; the host reads a `Gpu`'s device through the public `Gpu::device`.
- **What no other crate's shipped code calls is `pub(crate)`**, or in `internals` where a test of
  another crate calls it. The compiler finds them: each hidden member is made `pub(crate)`, and
  those the other crates' builds refuse go on to the batches below. A count by name gives some 20,
  `Gpu::pass_traffic`, `Layer::PAINT_ORDER` and `Lens::coerce` among them.
- **No mark stays**, on the gated `internals`, `suite_internals` and `bench` modules and the derives
  `ThemeWalk` and `Soa` neither: the facade exports none of them. So the rule is one a test can hold
  with no list of exceptions.
- **The surface check holds the boundary.** With no mark to skip, a type that leaks is in
  `docs/API_SURFACE.md`, which CI compares with the tree; a test holds that list empty.
- **The docs check is `cargo surface`'s**, by the owner's choice (2026-12-29): it fails and names
  each exported item, field, variant and method with no doc. `drive` reads the rustdoc JSON that
  holds the docs and decides there what is exported, so Darkroom's other crates can use it.
  `missing_docs` goes from core, render, host and widgets, as it asks a doc of whatever `parts`
  lists. Refused: a test in `palantir-tests`, a second build of the JSON and a second reader of a
  format that changes with the compiler; the lint kept with 475 docs more, many the field's name
  again; `expect(missing_docs)` on each internal module, as `primitives`, `shape` and `ui` hold both
  kinds.
- **The surface leaves out a trait impl that names a type no export reaches**, as an app has no
  value of it ([C-HIDDEN](https://rust-lang.github.io/api-guidelines/documentation.html)). `drive`
  finds these by the mark today, so it changes before the marks go.
- **The padding of `PressParams` is two documented fields**, as an app that paints a press effect
  itself must write them, as it writes its own parameters' padding. Refused: a constructor of seven
  arguments.

## Target

```rust
// palantir-core, exported by the facade
pub struct Window { pub(crate) parts: WindowParts }
pub struct Recorder { pub(crate) parts: RecorderParts }
pub struct Ui<A> { pub(crate) parts: UiParts<A> }

// palantir-core, listed in `parts` alone, each in a file beside its handle
pub struct WindowParts {
    pub look: WindowLook,
    pub memory: Memory,
    pub resources: UiResources,
    pub input: Input,
    pub clock: WindowClock,
    pub facts: HostFacts,
    pub place: WindowPlace,
    pub gpu_pass_stats: Box<GpuPassStats>,
    pub(crate) token: WindowToken,
    pub(crate) levels: RecordLevels,
    pub(crate) waker: Waker,
}
pub struct RecorderParts {
    pub window: Window,
    pub forest: Forest,
    pub overlays: OverlayStack,
    pub routes: Routes,
    pub asks: FrameAsks,
    pub(crate) layout_reads: LayoutReads,
}
pub struct UiParts<A> { pub recorder: Recorder, pub rows: RowStore<A> }

impl WindowParts {
    pub fn open(
        token: WindowToken,
        resources: UiResources,
        facts: HostFacts,
        waker: Waker,
    ) -> Window;
    pub const fn of(window: &Window) -> &Self;
    pub const fn of_mut(window: &mut Window) -> &mut Self;
    pub fn open_frame(&mut self, stamp: FrameStamp, shown_again: bool);
}

// palantir-host
let RecorderParts { window, forest, overlays, asks, .. } = RecorderParts::of_mut(recorder);
let ended = self.dispatcher.end_record(window, overlays);
let window = WindowParts::of_mut(window);
window.memory.sweep(forest.ids.rollover(), window.clock.pass_stamp());
```

`of` and `of_mut` are on every parts type; the ones that make a handle are named as the table says.

| App's type | Where its insides go |
|---|---|
| `Window` | `WindowParts`, with `apply_settings`, `open_frame`, `close_frame`, `want_effects`, `settings`, `press_rules`, `placed_ime_area` |
| `Recorder`, `ShownFrame` | `RecorderParts`, with `note_arranged`; `shown(&Recorder) -> ShownFrame` |
| `Ui`, `Frame` | `UiParts`, with `open(Window) -> Ui`, `record_pass`; `of_frame(Frame) -> &mut Ui` for `Frame::keep` |
| `Commands` | `CommandsParts`: `take_skip`, `next_command`, `next_ask` |
| `TextShaper` | `ShaperParts`, today's private `Shared`: `root`, `resolve`, `layout`, `tick_frame`, `frame`, `font_epoch`, `family_keys` |
| `TextGlyphs` | `GlyphParts`: `extract_glyphs`, `keep`, `rasterize_within` |
| `GpuPassStats` | `GpuSample`, plain fields that the backend fills |
| `Display` | `DisplayFacts`, plain fields that the host fills, with `display(self) -> Display`; `EdgeRounding::of(Display)` |
| `ImageHandle` | `ImageToken`: `id`, `generation`; the registry and the store make handles |
| `RenderTarget` | render's `TargetParts`: `size`, `format`, `gives_copy`, `texture` |
| `Gpu`, `DeviceRequirements` | fields `pub(crate)`; render's `parts::gpu::{poll, wait_until}`, `parts::device::met_by` |
| `Assets`, `Screenshot`, `IconSet`, `IconHandle`, `Waker` | `UiResources::assets`, `ScreenshotId::screenshot` and `of`, `IconId::handle`, `IconRef::of`, `parts::waker::new` |
| `Response`, `LookPlan`, `AnimationSpec`, `Image`, `InternedStr` | fields `pub(crate)`: a public read exists where one is wanted |
| `Gradient`, `EffectSource`, `Rect::scaled_by` | `FillAxis::of`, `FillKind::of`, `EffectModule::of`, `EdgeRounding::scale` |
| `BatchKind`, `PointerButton` | `idx` is `as usize`, `COUNT` is `ALL.len()`, or stays in `parts` for a button if its `ALL` does |
| the rest: values, scales, chords, events, `WindowConfig`, `LoopPolicy` | functions of `parts`, in a module named for the type |

An accessor is one inlined field borrow, so a frame does the same work; `hot_struct_sizes` holds the
sizes as they are.

## Plan

Each batch leaves the build and the gate green, and regenerates the surface.

1. **`drive`, then the 452 marks.** In `drive`: the two rules above, each with a test over a fixture
   crate, and its commit pinned in palantir's `gate.yml`; the owner installs it. In palantir: an
   exported item left bare on purpose shows that the check can fail; then `missing_docs` and the
   marks no app's type carries go, and the exported surface stays as it is, line for line.
2. **Narrow** what no other crate ships a call of, and drop the three second routes.
3. **The values**: functions of `parts`, constructors of the internal types, the padding's docs, and
   the helpers **Open** settles.
4. **The small handles**: `Commands`, `TextShaper`, `TextGlyphs`, `GpuPassStats`, `Display`,
   `ImageHandle`, `RenderTarget`, `Gpu` and the makers in the table.
5. **`Window`**: its parts, some 55 lines of the host and 90 of core, and the tests that read a
   field.
6. **`Recorder`, `Ui`, `Frame`**: some 30 lines of the host, and the tests. The
   `integration/frame/cpu` benches run before batch 5 and after this one: a case slower by more than
   the 1 % the crate split moved them by is looked into before the batch lands.
7. **The tests and the rules.** `widgets_public` keeps its search for `parts` in shipped lines
   alone; a new test beside it refuses `doc(hidden)` anywhere and a leak in the surface. The
   decisions of `AGENTS.md` on `parts` and hidden types become the ones above, and this file goes.

## Open

- **Which helpers become public, in batch 3?** Three hidden ones are plain values an app could use.
  No example and nothing in Darkroom uses one today; to open one later is cheap, to take it back
  breaks apps. One not picked is a function of `parts`.
  1. **`Corners::deflated_by(size, padding)` (my pick)**, today's `Corners::inner`: the radii of a
     box nested in a rounded one of `size`, named as `Rect::deflated_by`. Flutter has
     [`EdgeInsets.deflateRRect`](https://api.flutter.dev/flutter/painting/EdgeInsets/deflateRRect.html)
     and SwiftUI
     [`ConcentricRectangle`](https://developer.apple.com/documentation/swiftui/concentricrectangle).
  2. **`PointerButton::ALL` (my pick)**, as `BatchKind`, `ColorScheme` and `ColorModel` have theirs.
  3. `WindowCommand::token`: an app that reads these commands matches on the two cases already, each
     of which holds the token.
