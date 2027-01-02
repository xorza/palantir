<p align="center">
  <img src="https://raw.githubusercontent.com/xorza/palantir/master/assets/logo/palantir-logo.png" width="600" alt="Palantir logo" />
</p>

<p align="center">
  An immediate-mode GUI library for Rust — WPF-style two-pass layout, wgpu renderer.
</p>

<p align="center">
  <a href="https://crates.io/crates/palantir"><img src="https://img.shields.io/crates/v/palantir.svg" alt="crates.io" /></a>
  <a href="https://docs.rs/palantir"><img src="https://img.shields.io/docsrs/palantir" alt="docs.rs" /></a>
  <a href="https://github.com/xorza/palantir/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/xorza/palantir/ci.yml?branch=master&amp;label=CI" alt="CI" /></a>
  <a href="https://crates.io/crates/palantir"><img src="https://img.shields.io/crates/d/palantir.svg" alt="downloads" /></a>
  <a href="https://github.com/xorza/palantir#license"><img src="https://img.shields.io/crates/l/palantir.svg" alt="license" /></a>
</p>

I wanted a cross-platform GUI library — simple yet powerful, WPF-style layout
declaration, good-looking and fast. I made it.

## Highlights

- **Immediate-mode authoring** — builder-style widgets that read like prose.
  `record` describes the whole UI every frame; there is no retained widget
  tree to keep in sync.
- **Typed actions** — a click, a drag, a chord or an edited value is a case of
  your own enum. `update` takes them ahead of the record, so the frame that
  brings a click shows what it changed, and the compiler keeps the two apart.
- **WPF-contract two-pass layout** — measure, then arrange: Hug items shrink
  between their min- and max-content widths as auto table columns do, Fill
  items share the rest as WPF star tracks do, and nothing shrinks below its
  min-content floor.
- **Fast** — a full 2560×1440 app screen costs 20–85 µs of CPU per frame
  when nothing changed and 50–212 µs while the window resizes, and a
  steady-state frame allocates nothing. See [Performance](#performance).
- **Widgets included** — buttons, text and text editing, sliders, checkboxes,
  combo boxes, scroll and pan-zoom views, grids, tabs, a dock, popups, modals,
  tooltips, context menus and a menu bar, all styled from one serializable
  `Theme`.
- **SVG artwork** — icons rasterize at their exact physical size into the
  icon atlas, so they stay crisp at any scale factor and cost nothing until
  first drawn. Gradients and filters included.
- **Materials** — blur, frosted glass and refracting glass on any rect or
  widget chrome, with a luminance ceiling that keeps text on it legible.
- **Your own shaders** — a WGSL effect paints any rect, circle or triangle,
  over what is beneath it or as a glow around it, with your parameters, images
  and a clock, and palantir clips and antialiases its edge.
- **Shapes** — rounded rects, circles, arcs, triangles, lines, curves and
  polylines, with gradients, images, drop and inset shadows, and rounded clips
  that cut anything inside them.
- **Keyboard all the way** — `Tab` reaches every widget, dialogs and menus
  trap focus, and widgets take the keys WAI-ARIA gives their role.
- **IME text** — an input method composes inline in a `TextEdit`,
  underlined at the caret, and its candidate list follows the caret.
- **Raw `wgpu` inside a widget** — implement `GpuPaint` and a `GpuView`
  runs your renderer into a widget-sized target, then composites it like any
  image: it clips, rounds and z-orders with everything else. Several views of
  one scene share its pipelines and meshes, each with a camera of its own.
- **Embeddable** — the winit host owns the window by default; `OffscreenHost`
  renders into a `wgpu::Texture` you supply, inside an event loop you own.
- **Headless UI tests** — `Harness` runs the real UI with no window, and a GPU
  only when a test wants pixels. See [Testing](#testing).

## See it

<img width="1712" height="1144" alt="Screenshot 2026-11-15 at 20 37 09" src="https://github.com/user-attachments/assets/1ce393d7-233b-47e2-805f-b000c01f863c" />
<img width="1712" height="1144" alt="Screenshot 2026-11-15 at 20 37 02" src="https://github.com/user-attachments/assets/3b9b4312-8a30-4699-a121-0802d41dbb4e" />
<img width="677" height="527" alt="Screenshot 2026-11-15 at 20 38 03" src="https://github.com/user-attachments/assets/3a5017fe-39e8-4bbd-9ab9-3e371059126f" />
<img width="712" height="734" alt="Screenshot 2026-11-15 at 20 37 27" src="https://github.com/user-attachments/assets/54245ac8-7178-4942-856a-20111a8e3c5b" />

A short screen recording of the
[showcase](https://github.com/xorza/palantir/tree/master/examples/palantir-showcase), a page for each
feature, live over its code:

https://github.com/user-attachments/assets/6ae8305c-dba6-4998-8fb1-9522f9331e02

Built with Palantir: [Darkroom](https://github.com/xorza/Darkroom), a
node-graph editor for image and data pipelines.

<img width="2285" height="1976" alt="Darkroom" src="https://github.com/user-attachments/assets/8ae87047-429d-4aef-8cbc-0d2dfe8a8e8c" />

## Getting started

```sh
cargo add palantir
```

The default features carry the winit host and the OS clipboard. With
`default-features = false` the only host left is `OffscreenHost`, the build
for an app that already owns its window and event loop.

Palantir draws with Vulkan or Metal, and with OpenGL on a machine that has
neither, as a single-board computer without a Vulkan driver. wgpu 31.0.1 draws
wrong on OpenGL, and panics where an offscreen host waits on a device just lost,
so an app for such a machine, or one that recovers offscreen, takes the fixed one
in its root `Cargo.toml`:

```toml
[patch.crates-io]
naga = { git = "https://github.com/xorza/wgpu", rev = "89354b46a07558058a4cf3b83a92aef6471724ec" }
wgpu = { git = "https://github.com/xorza/wgpu", rev = "89354b46a07558058a4cf3b83a92aef6471724ec" }
```

```rust no_run
use palantir::{
    App, Button, Commands, Configure, Frame, Panel, Sizing, Text, Window, WindowSettings,
    WindowToken, WinitHost, WinitHostError, fmt,
};
use std::vec;

struct Counter { clicks: u32 }

// What the person can do.
enum Action { Count }

impl App for Counter {
    type Action = Action;

    // Runs ahead of the record, so the frame shows what the actions changed.
    fn update(&mut self, _: &Window, actions: vec::Drain<'_, Action>, _: &mut Commands<Action>) {
        for action in actions {
            match action {
                Action::Count => self.clicks += 1,
            }
        }
    }

    // `frame.token()` names the window being drawn, for an app with several.
    fn record(&self, frame: Frame<'_, Action>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack()
            .gap(8.0)
            .size(Sizing::HUG)
            .show(ui, |ui| {
                // `fmt!` formats into the frame's text arena — no `String`.
                Text::new(fmt!(ui, "clicks: {}", self.clicks)).show(ui);
                Button::new("click me")
                    .show(ui)
                    .on_click(ui, |_| Action::Count);
            });
    }
}

fn main() -> Result<(), WinitHostError> {
    WinitHost::builder(WindowToken(0))
        .title("counter")
        .build(|_assets, _host| Ok(Counter { clicks: 0 }))?
        .run()
}
```

The same app is a package of its own,
[`examples/counter`](https://github.com/xorza/palantir/tree/master/examples/counter):
`cargo run -p counter`.

For every widget and shape, run the
[showcase](https://github.com/xorza/palantir/tree/master/examples/palantir-showcase), a page for each
feature, live over the code that draws it:

```sh
cargo run --profile release-dev -p palantir-showcase
```

For a whole app, run
[First Light](https://github.com/xorza/palantir/tree/master/examples/first-light), a night at a
telescope: charts, a graph of nodes, a picture to develop and a form:

```sh
cargo run --profile release-dev -p first-light
```

**Your own widgets.** The crate root is what an application types;
`palantir::widget` is what a widget is built from. The showcase's
**custom widget** page,
[`examples/palantir-showcase/src/pages/custom_widget`](https://github.com/xorza/palantir/tree/master/examples/palantir-showcase/src/pages/custom_widget),
builds a stepper entirely against the published API, and two panels that lay their
children out by a `Layout`, the trait that the stock stacks measure and place by.

## Performance

The `frame` bench drives the showcase's Controls page on a 2560×1440 surface at
2× scale. Each scenario runs two ways: the deviceless **CPU pipeline** (record →
measure → arrange → cascade → damage → encode + compose), and the full
public path through `OffscreenHost`, the **CPU + GPU frame**, with the GPU
drained before the next iteration.

|                     | Apple M5<br>Metal | Raspberry Pi 5<br>V3D, Vulkan | Steam Deck<br>RADV, Vulkan | Intel i9-13980HX<br>RTX 4090 Laptop, Vulkan |
| ------------------- | ----------------: | ----------------------------: | -------------------------: | ------------------------------------------: |
| **CPU pipeline**    |                   |                               |                            |                                             |
| `cached`            |           19.2 µs |                       85.0 µs |                    51.7 µs |                                     22.5 µs |
| `hovering`          |           22.5 µs |                        106 µs |                    64.8 µs |                                     27.1 µs |
| `partial`           |           28.2 µs |                        142 µs |                    87.4 µs |                                     34.0 µs |
| `alternating`       |           29.7 µs |                        160 µs |                     138 µs |                                     38.7 µs |
| `scrolling`         |           30.6 µs |                        170 µs |                    99.0 µs |                                     42.6 µs |
| `resizing`          |           43.5 µs |                        212 µs |                     127 µs |                                     52.5 µs |
| `typing`            |           35.3 µs |                        251 µs |                     154 µs |                                     63.8 µs |
| `theming`           |           66.7 µs |                        362 µs |                     224 µs |                                     99.2 µs |
| **CPU + GPU frame** |                   |                               |                            |                                             |
| `cached`            |           19.3 µs |                       86.9 µs |                    66.9 µs |                                     22.7 µs |
| `hovering`          |            278 µs |                       2.42 ms |                     661 µs |                                      140 µs |
| `partial`           |            278 µs |                       2.70 ms |                     753 µs |                                      152 µs |
| `alternating`       |           1.66 ms |                       5.41 ms |                    1.04 ms |                                      156 µs |
| `scrolling`         |           1.59 ms |                       4.20 ms |                     797 µs |                                      171 µs |
| `resizing`          |           1.77 ms |                       4.29 ms |                     930 µs |                                      185 µs |
| `typing`            |            281 µs |                       2.60 ms |                     894 µs |                                      197 µs |
| `theming`           |           1.89 ms |                       5.13 ms |                    1.57 ms |                                      373 µs |

- **Scenarios.** `cached` changes nothing, so layout hits its cache and
  damage skips the paint. `hovering` moves the pointer between two widgets,
  one move a frame. `partial` changes one counter, a small damage rect.
  `alternating` takes a scroll step, then a counter tick. `scrolling` moves a
  transform. `resizing` changes the surface size every frame, so every
  measure runs again. `typing` types a character into a focused field, then
  deletes it. `theming` blends two themes at a new phase every frame, so text
  reshapes and rasterizes anew.
- **Run.** The Apple M5 column is the lower median of two full runs,
  unpinned, measured on 2026-12-31 over the page below. The others ran an
  earlier look of it, flat and opaque, and older builds: the median of one
  full run, pinned to one core, the Raspberry Pi 5 on 2026-11-11, the Steam
  Deck and Intel before that. So read them down, not across.
- **The look has a price.** A frame that repaints the whole window takes
  1.7 ms of GPU work and wait here, against 0.32 ms on the flat page: the
  three lights behind everything cost 0.55 ms, and the frosted bar 0.17 ms.
- **Build.** An aarch64 build sets no flag; an x86 build sets
  `-C target-cpu=x86-64-v3` (see
  [Recommended build flag](#recommended-build-flag)).

The bench screen, the showcase's Controls page:

![Frame bench screen](https://raw.githubusercontent.com/xorza/palantir/master/docs/media/frame_bench.png)

### Zero per-frame allocation

A steady-state frame allocates nothing after warmup. Per-frame data lives on
retained scratch that keeps its capacity across frames, and the `alloc`
test suite fails on any new per-frame allocation.

### Recommended build flag

Color, corner radii, spacing and shadow geometry are stored as f16. Without
F16C in the target features, each conversion takes a runtime feature check
into a `#[target_feature]` fn that can't inline into its caller — a spill and
a call every time. x86-64-v3 carries F16C, plus AVX2 and FMA:

```toml
# .cargo/config.toml
[target.'cfg(target_arch = "x86_64")']
rustflags = ["-C", "target-cpu=x86-64-v3"]
```

F16C alone is worth **5–8%** on the `frame` bench. The flag moves the CPU
floor to Haswell (2013), so it's the application's call — palantir keeps the
runtime fallback either way. An application that must run on older CPUs can
set `-C target-feature=+f16c` instead, for an Ivy Bridge (2012) floor.

## Testing

### Headless UI tests

`Harness` drives your interface with no window, no GPU and no event loop. It
records frames, feeds synthetic input, and reads the result back. A whole
interaction test costs microseconds, so UI behavior stays a plain `cargo test`.

- **Act like a user** — `click("Save")` by text, `click(id)` by id or
  `click(point)`, `right_click`, `drag_to`, `scroll`, `pinch`,
  `type_text("hi")`, `key(Shortcut::ctrl('z'))`, `hold_modifiers`.
- **Ask what happened** — the actions the input gave, a widget's arranged rect
  and response, the widget at a point, the visible widgets and their text, and
  the clipboard.
- **Ask what it drew** — `drawn(id)` lists the boxes, texts and strokes a widget
  painted, each with its place and colors, so the look of a widget of your own
  has a test with no GPU and no image to compare.
- **Work sizes out by hand** — under `TextShaper::mono()` every glyph is half its
  font size wide, whatever the font.
- **Own the clock** — step animations frame by frame, or move past the
  double-click interval. Every run is deterministic.
- **Pick the surface** — size, DPI scale, user scale, pixel snap, refresh
  rate. Test a 4K HiDPI layout on any machine.
- **Play it as a person** — `Harness::session(&mut app)` opens a session whose
  `play` runs a list of `PlayStep`s, settling after each, and whose `shot`
  returns the window's pixels, with a GPU
  (`Harness::builder(size).depth(HarnessDepth::gpu(gpu))`).

```rust
use palantir::glam::UVec2;
use palantir::{Button, Harness, Shortcut, Ui};

#[derive(Debug, PartialEq)]
enum Action { Count, Undo }

let screen = |ui: &mut Ui<Action>| {
    Button::new("click me").show(ui).on_click(ui, |_| Action::Count);
    ui.on_shortcut(Shortcut::ctrl('z'), |_| Action::Undo);
};

let mut h = Harness::builder(UVec2::new(400, 200)).actions().build();
h.prime(2, screen);
h.click("click me");
h.frame(screen);
h.key(Shortcut::ctrl('z'));
h.frame(screen);

assert_eq!(h.take_actions(), [Action::Count, Action::Undo]);
```

### Golden images

For pixels as well as behavior, the `png` feature adds golden-image
regression tests. `OffscreenHost` renders a frame into a `wgpu::Texture`,
and the comparison reports exactly which pixels moved.

## Not yet implemented

Known gaps, not design rejections:

- **Rich text** — one family / size / color per `Text`; no inline spans.
- **Visual caret motion in bidirectional text** — `TextEdit`'s arrow keys
  step graphemes in logical order, so inside a right-to-left run `←` moves
  the caret visually rightward.

## License

Licensed under either of

- [Apache License, Version 2.0](https://github.com/xorza/palantir/blob/master/LICENSE-APACHE)
- [MIT license](https://github.com/xorza/palantir/blob/master/LICENSE-MIT)

at your option.

The bundled Inter and JetBrains Mono faces under `crates/palantir-core/assets/fonts` are licensed
separately under the SIL Open Font License 1.1; their `*-OFL.txt` sit beside
them.
