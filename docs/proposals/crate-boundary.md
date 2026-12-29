# A boundary the compiler holds between an app and palantir's insides

An app that depends on `palantir` cannot name or call what only palantir's crates share, and
`#[doc(hidden)]` goes from everything but test modules and palantir's own derives. The choice of
this shape over plain `pub`, one crate, or today's marks is the owner's (2026-12-29).

## Today

- **About 600 items carry `#[doc(hidden)]`**, which hides them from the docs alone: each is `pub`.
- **Some 360 are types and functions the facade never exports.** No app can name them, as
  `palantir` re-exports by name and leaves `parts` out. The mark is there so that `missing_docs`
  passes over them.
- **146 are fields and methods of 60 types an app holds**, so `ui.input`, `window.clock` and
  `gpu.poll()` compile in an app. `Window` has 18, `Recorder`, `TextShaper` and `GpuPassStats` 7
  each, `Display` and `Gpu` 6, `Rect` and `ImageHandle` 5.
- **The test that holds the widgets to the public API looks for hidden names in text**, so a name
  something public has too, as `new`, passes unseen (`internals::widgets_public`).

## Decisions

- **The boundary is the facade's list of exports.** What an app cannot name it cannot call, which
  the compiler checks. Rust has no visibility between `pub(crate)` and `pub`
  ([reference](https://doc.rust-lang.org/reference/visibility-and-privacy.html)). Slint's internal
  crates list their insides as plain `pub` items too, and say on the front page that an app does
  not depend on them ([`i-slint-core`](https://docs.rs/i-slint-core)). Refused: `#[doc(hidden)]`,
  a convention that tools honor and the compiler does not
  ([cargo-semver-checks](https://predr.ag/blog/checking-semver-for-doc-hidden-items/)).
- **An inside of an app's type is reached through a type an app cannot name.** The app's type keeps
  one private field, `parts`; the type of it has the public fields and methods, and two associated
  functions, `of` and `of_mut`, that take the app's type. Both are listed in `core::parts` alone.
  Refused: a method on the app's type, which an app can call; an extension trait, one per type and
  an import at each use; a free function per field, 40 for the handles alone, which cannot lend two
  fields at once.
- **A rule about a value that only drawing needs is a function of `parts`**, beside the ones there
  (`parts::corners::fit`), or a method of the internal type it makes: `EdgeRounding::scale(rect, k)`
  in place of `Rect::scaled_by`. Core calls the same one.
- **A helper becomes public when an app has a use for it and its signature names no inside.** Three
  do: `PointerButton::ALL`, as `BatchKind::ALL` and `ColorScheme::ALL` are; `WindowCommand::token`,
  which both cases hold; `Corners::inner`, the radii of a box nested in a rounded one, as
  `Corners::inset_by`, which each app with a card in a card works out by hand. The padding of
  `PressParams` becomes a documented field, as an app that paints the effect itself must write it.
- **What no other crate's shipped code calls is `pub(crate)`**, or in `internals` where a test of
  another crate does: `Response::settle_disabled`, `Gpu::pass_traffic`, `Gpu::copy_pitch`,
  `Layer::PAINT_ORDER`, `Lens::coerce`, `PaintAnimation::rotates` and their like, some 20.
- **The docs check reads the exported surface**, not each crate: every item of
  `docs/API_SURFACE.md` has a doc. `missing_docs` goes from core, render, host and widgets, as it
  asks a doc of whatever `parts` lists. Refused: `expect(missing_docs)` on each internal module, as
  `primitives`, `shape` and `ui` hold both kinds.
- **Two uses of the mark stay**: the feature-gated `internals`, `suite_internals` and `bench`
  modules, which are no part of a shipped build, and the derives `ThemeWalk` and `Soa`, which a
  proc-macro crate can only export.

## Target

```rust
// palantir-core, exported by the facade
pub struct Window { parts: WindowParts }
pub struct Recorder { window: Window, parts: RecorderParts }
pub struct Ui<A> { recorder: Recorder, rows: RowStore<A> }

// palantir-core, listed in `parts` alone
pub struct WindowParts { pub look: WindowLook, pub memory: Memory, pub input: Input, /* … */ }

impl WindowParts {
    pub const fn of(window: &Window) -> &Self;
    pub const fn of_mut(window: &mut Window) -> &mut Self;
    pub fn window(self) -> Window;
    pub fn open_frame(&mut self, stamp: FrameStamp, shown_again: bool);
}
```

| App's type | Where its insides go |
|---|---|
| `Window` | `WindowParts`: the eight fields, the frame's calls, `window()` in place of `new` |
| `Recorder` | `RecorderParts`: `forest`, `overlays`, `routes`, `asks`, `note_arranged` |
| `Ui`, `Frame`, `Commands` | `UiParts::of_mut(ui)` lends recorder and rows at once; `FrameParts`, `CommandsParts` |
| `TextShaper`, `TextGlyphs` | `ShaperParts`: `root`, `resolve`, `tick_frame`, `frame`, `font_epoch`; the glyph calls take the lease |
| `Gpu`, `RenderTarget` | render's own: `pub(crate)` but for `poll` and `wait_until`, which the host calls through `GpuParts` |
| `Display`, `GpuPassStats` | a plain `DisplayFacts` and `GpuSample` the host and the backend fill; the app's type wraps one |
| `ImageHandle`, `IconHandle`, `Screenshot`, `Waker`, `Assets` | made and read by functions of the store that mints them |
| `Rect`, `Corners`, `Spacing`, `Fit`, `Sense`, `Dash`, `Gradient` and the other values | functions of `parts`, or public as above |

An accessor is one inlined field borrow, so a frame does the same work; `hot_struct_sizes` holds the
sizes as they are.

## Plan

Each batch leaves the build and the gate green.

1. **The docs check, then the marks.** The surface check fails on an exported item with no doc; a
   known undocumented item shows that it can. Then `missing_docs` and the 360 marks go.
2. **Narrow the 20** no other crate ships a call of.
3. **The values**: functions of `parts`, the three public helpers and the padding's docs.
4. **The small handles**: `Display`, `GpuPassStats`, `ImageHandle`, `TextShaper`, `Gpu` and theirs.
5. **`Window`, `Recorder`, `Ui`, `Frame`, `Commands`**, the largest: up to 200 lines of the host, 40
   of render and most recorder tests read a field of one. The frame benches run before and
   after.
6. **The test and the rules.** `widgets_public` keeps its search for `parts` alone, and a second one
   refuses `#[doc(hidden)]` outside the two uses that stay. The two decisions of `AGENTS.md` on
   `parts` and hidden types become the ones above, and this file goes.

## Open

- **Where does the docs check live?** `cargo surface` runs the `drive` tool, which already reads the
  rustdoc JSON that holds each item's docs, but lives in a repository of its own.
  1. **In `drive` (recommended)**: an option that fails on an exported item with no doc. One reader
     of the JSON, and Darkroom's other crates can use it. Cost: a change and a new pinned commit in
     two repositories.
  2. In `palantir-tests`: self-contained. Cost: a second build of the JSON and a second reader of a
     format that changes with the compiler.
