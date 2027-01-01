# Proposal: palantir's widgets are tested as an app's own would be

No stock widget is built on a hidden call, but nearly every stock widget is tested with them. So an
app can write a widget as good as ours and cannot test it as well. This gives authors a small public
way to test, has our widgets use nothing else, and then needs one test feature instead of two.

## What is wrong

**The widgets' tests use what an author cannot.** The ship lanes compile the widgets with both test
features off, so their code stands on the public API. Their tests reach hidden helpers about 3,600
times, in 100 files. Nothing therefore shows that the public API can test a widget, and it cannot:

- text has no fixed width, so a test cannot work out a layout by hand;
- nothing tells what a widget drew, short of a screenshot on a GPU.

The rest is habit. By a rough sort, of each hundred uses 27 have a public call that says the same and
44 are shorthand a test module can hold. About 24 are the two gaps, and 5 look inside the engine.

Flutter had this gap: its own tests checked painting with a private helper, authors [asked for
it](https://github.com/flutter/flutter/issues/59413), and it [moved to
`flutter_test`](https://github.com/flutter/flutter/pull/101035).

**Some behavior is hidden too, and rewritten worse.** How a key moves a value is private to
`palantir-widgets`. The showcase's stepper, our example of a widget of one's own, wrote it again: it
steps on Ctrl+Up and Alt+Up, which our slider leaves alone, and Shift+Up goes one step instead of ten.

**Two features do the work of one.** `suite-internals` exists because some counters are kept in test
builds alone. Of its 324 helpers, a scan
finds 21 that read such a counter.

## What changes

### A test kit in the public API

```rust
impl TextShaper {
    /// Measures every glyph as half its font size wide, so a test works out a layout by hand. It
    /// shapes no text, so a frame painted with it shows none.
    pub fn mono() -> Self;
}

impl<A: 'static> Harness<A> {
    /// What the widget `id` and all under it drew in the last frame, in paint order. Empty for one
    /// the frame does not hold. What lies wholly outside the window or a clip is left out.
    pub fn drawn(&self, id: WidgetId) -> Vec<Drawn>;
}

/// One draw, in the window's logical points, as it stood at the frame's time.
pub struct Drawn {
    /// The widget that drew it: the one asked for, or one inside it.
    pub by: WidgetId,
    /// Where it lies, before its clips and before a paint animation turns it.
    pub rect: Rect,
    pub paint: DrawnPaint,
}

/// Each variant is `#[non_exhaustive]` too, so a field can join it later.
#[non_exhaustive]
pub enum DrawnPaint {
    /// A box, its chrome's or a shape's. The focus ring is two with no fill.
    Box { corners: Corners, fill: DrawnFill, border: Border, has_material: bool },
    Triangle { fill: DrawnFill, border: Border, has_material: bool },
    /// The whole run, also where the widget cuts it short.
    Text { text: String, font: GlyphFont, color: RgbaF32 },
    Stroke { path: DrawnPath, width: f32, cap: LineCap, color: RgbaF32 },
    Shadow { shadow: Shadow },
    Image { tint: RgbaF32 },
    Icon { tint: RgbaF32 },
    /// `time_s` is how far its paint animation is.
    Effect { time_s: f32 },
    Mesh,
}

pub enum DrawnFill { Solid(RgbaF32), Gradient }

pub enum DrawnPath {
    Cubic(CubicBezier),
    Arc { center: Vec2, radius: f32, start: f32, sweep: f32 },
    Points(Vec<Vec2>),
}
```

`Window::is_hover_within` joins `is_focus_within`, so a harness answers it, and `Recorder`'s goes, as
it derefs to `Window`.

A test of the slider's fill, before and after:

```rust
let node = h.node_of(id.with("fill")).expect("recorded").node;
let fill = h.ui().tree(Layer::Main).chrome(node).expect("a fill").fill;
assert!(matches!(fill, LoweredBrush::Solid(got) if got == RgbaF16::of(ACCENT)));
```

```rust
let drawn = h.drawn(id.with("fill"));
assert!(matches!(&drawn[..], [Drawn { paint: DrawnPaint::Box { fill: DrawnFill::Solid(got), .. }, .. }]
    if got.to_srgba8() == ACCENT.to_srgba8()));
```

A frame keeps colors in half floats, so a test compares them in 8 bits; every 8-bit color comes
through a half float unchanged.

**How `drawn` is made.** The encoder starts at the asked widget instead of the roots, under the clips
and transforms of the widgets around it, and paints into a sink that keeps `Drawn`:

```
Harness::drawn(id) ─► Cascade::endpoint(id)
                   ─► render parts::drawn(FrameScene, Endpoint) -> Vec<Drawn>
                        ├─► PlaneCtx::enter(node)        each widget around it, outermost first
                        └─► PlaneCtx::encode_node(node)  the same walk a frame paints by
                              └─► DrawnSink: PaintSink
```

- `PlaneCtx::enter` pushes a node's clip and transform. It is cut out of `encode_node`, which then
  calls it too, so there is one rule.
- `PaintSink::painter(&mut self, node: NodeId) {}` is new and says whose draws follow. Only
  `DrawnSink` fills it in, so a painted frame pays nothing.

### The behavior an author rewrites

`AxisKeys` and `Travel` move from `palantir-widgets`' private module to `palantir::widget`, as they
are but for two calls:

```rust
/// The keys that move a value along one axis, by pairs.
pub struct AxisKeys {
    pub steps: &'static [KeyPair],
    pub page: Option<KeyPair>,
    pub ends: Option<KeyPair>,
}
pub struct KeyPair { pub back: Key, pub forward: Key }

/// What a key asks of a value: steps, a Shift step counting ten, pages, or an end.
pub struct Travel { pub steps: i32, pub pages: i32, pub end: Option<AxisEnd> }
pub enum AxisEnd { Start, End }

impl AxisKeys {
    // By the WAI-ARIA pattern of each role.
    pub const SLIDER: Self;
    pub const SPIN_BUTTON: Self;
    pub const SPLITTER_X: Self;
    pub const SPLITTER_Y: Self;

    /// The key classes its widget takes from an enclosing scope: the caret's, and the page's where
    /// it has pages.
    pub const fn scope(self) -> KeyFilter;
    /// `None` for a key that is none of these, or is held with Ctrl, Alt or the command key.
    pub fn travel(self, press: KeyPress) -> Option<Travel>;
}

impl<T: Clone> Edit<T> {
    /// A change and its commit at once: a pick, or a key's step.
    pub fn step(value: T, edits: &mut Vec<Self>);
}
```

The showcase's stepper moves onto `AxisKeys::SPIN_BUTTON`, and so teaches the way our own widgets go.
The scroll's and the color field's key sets stay constants beside those widgets, built from the same
struct as an author's would be.

### Who uses what

```
app's tests ──────┐
palantir-widgets' ├─► Harness, TextShaper::mono, drawn      (public)
tests ────────────┘
palantir-tests ───► internals of core, render, host, widgets (one feature)
palantir-render, -host ─► parts                              (shipped, not exported)
```

- **`palantir-widgets`** takes `palantir-host` for its tests with no feature on, and no longer
  `palantir-render`. A `tests_kit` module of its own holds the shorthand: a layout rig over `Harness`,
  `mono(size)`, `acts`, `assert_close`, and a theme set by the public `load_theme` and
  `edit_settings`.
- **White-box tests move to `palantir-tests`**: cache hits, shaper call counts, damage, draw buffers,
  and what a press effect's shader is handed.
- **A gate lane holds the boundary**: `gate-kit = "clippy -p palantir-widgets --tests …"`, with no
  feature on, so the compiler refuses a hidden call.

## Decisions

- **Publish what answers an author's question, never what the engine keeps.** `drawn` says what was
  painted. Refused: making `Tree`, `NodeId`, `ShapeRecord` and the lowered types public, which is what
  removing the feature alone would take. It would freeze the recorder's storage, and our tests would
  still break with each change of it.
- **`drawn` runs the encoder's own walk, from the asked widget.** So what a test reads is what is
  painted. Refused: the output of a whole frame, whose draws do not say which widget made them; a
  second walk of the tree in core, which worked in a trial and would be a second home for the rules
  of placing, fading and skipping.
- **Each draw names its widget.** A stock widget is several nodes, and a test asks now about one,
  now about all. Refused: two calls, one with and one without what is inside.
- **A gradient is told only as one.** The frame keeps its ramp baked, so the authored stops are gone,
  and how it looks is a screenshot's question.
- **No color type or conversion for tests.** `to_srgba8` exists and compares exactly. Refused:
  `RgbaF32::as_drawn`, one more public call that says how the frame stores a color.
- **No `set_theme` on the harness.** `assets().load_theme` and `edit_settings` do it in public today,
  with the fade an app shows. Refused: a call that skips the fade, a behavior no app has.
- **One spelling for predictable text**, `builder.shaper(TextShaper::mono())`, which the builders of
  an app and of an offscreen window take too. The hidden `HarnessBuilder::mono` goes.
- **How a key moves a value is public.** Two widgets that answer the same key differently read as a
  bug, and our own example got it wrong. Refused: mending the stepper alone, which would teach each
  author to write the rule again.
- **`AxisKeys` stays a struct of key pairs.** Our own color field and scroll need sets of their own.
  Refused: an enum of roles, which would leave them, and any author with another set, to write the
  matching again.
- **The kit is on with no feature**, as `Harness` is. Refused: a crate of its own, as Masonry's
  [`masonry_testing`](https://docs.rs/masonry_testing), since `Harness` already ships in the host and
  Darkroom drives its editor with it.
- **Render and the host keep `parts`.** They are halves of one engine, and what they share is the
  recorded frame itself. An app that draws its own has `GpuPaint` and effects. Refused: a public
  renderer interface, which would freeze the tree, the layout and the lowering for a user nobody has
  named.
- **One feature, `internals`.** With the counters live, a cached frame costs the same, and a scrolled
  or resized one up to about 1 % more. Two composer benches read 1 to 4 % slower, from counters bumped
  inside a loop; those are added up after it. Refused: no feature at all, as `#[cfg(test)]` does not
  reach another crate, and `palantir-tests` and the benches do look inside.
- **The compiler, not a search, holds the widgets' tests.** The workspace's test build turns
  `internals` on for every crate at once, so a lane of its own builds the widgets' tests without it.
  Refused: a search of the source by `internals::boundary`. About 1,280 of today's uses are hidden
  methods of public types, as `h.encode_paint()`, and nine files make such calls and name no hidden
  module.

## What was tried

The widgets' layout tests ran on a rig written over `Harness` in a throwaway copy, with their bodies
unchanged. Of 125 tests, 99 passed and none gave a wrong rectangle. The other 26 stopped at what the
rig lacked:

| Tests | What they ask | Where it goes |
| --- | --- | --- |
| 20 | a measured size, a content size, a text's size | a probe layout in `tests_kit` that asks its child |
| 4 | a cache hit or the engine's scratch | `palantir-tests` |
| 2 | a window of 100.25 px | a box of that size inside the window |

`drawn`'s walk ran in a throwaway copy too: for each of 5,736 nodes on the showcase's 25 pages, the
draws from that node were exactly its part of the whole frame's, in the same order. The lane for the
widgets' tests refuses them today with 133 errors; it takes about 10 s from scratch and 2 s after an
edit of core.

Not tried: the `Drawn` types over that walk, the probe layout, and merging the two features' modules.

## Plan

Each step leaves the gate green.

1. **The kit.** `PlaneCtx::enter` and `PaintSink::painter`, then `Harness::drawn`, `TextShaper::mono`
   in place of `test_mono` and `HarnessBuilder::mono`, and `is_hover_within`, each with its tests and
   `API_SURFACE.md`. A test of the showcase's stepper uses them. One test holds `drawn` of every
   widget of every showcase page to its part of `encode_paint`.
2. **The keys.** `AxisKeys`, `Travel` and `Edit::step` become public, and the stepper moves onto them,
   which mends it. The `widget` module's doc names the stepper's folder, where it names a file that is
   gone.
3. **The widgets' layout tests** onto the rig in `tests_kit`.
4. **The widgets' other tests** onto public calls and `drawn`, folder by folder; the white-box ones to
   `palantir-tests`, in a batch of their own. Then no test of the widgets needs a feature, and
   `gate-kit` joins the gate and CI. The crate keeps `internals` for the fixtures `palantir-tests`
   and the benches reach.
5. **One feature.** The two composer counters leave their loops, `suite-internals` folds into
   `internals`, and about 40 helpers only their own crate uses become `test_internals`.
6. **The documents.** The decisions go to `AGENTS.md`, this file and the lines on it in `TODO.md` go.

## Left out

- **`Widget::respond`** stays as it is. No stock widget calls it, but it says nothing wrong and no
  defect here asks for a change.
- **`first-light`'s split handle** takes the arrows, Home and End and answers only Left and Right.
  Home and End are two more rows in its own list, a fix that needs nothing from here.
- **A name for a widget that shows no text**, as an icon button, for the inspector and a test to find
  it by. AccessKit needs the same value, so it belongs to that work.
- **Darkroom's use of `internals`**: it takes a test GPU and the bench kit. Eight calls to `mono` go
  with step 1; the rest is another question.
- **What an app that hosts palantir in its own window lacks**: the changed rectangles to present, a
  clipboard of its own, a clear background. None is asked for yet.
