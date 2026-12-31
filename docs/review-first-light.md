# First Light: glass over the picture

First Light works, but it does not sell palantir: the galaxy sits in a box on flat grey, and the
code behind it is hard to read for someone new. This proposal lets the picture fill the window, puts
every control on frosted glass above it, and cuts the app to about half its code. The screens are
drawn on the design page that goes with it.

Step 1 is done: the picture is a real photograph of Andromeda, 1200×800, with a clean Denoise and all
its work on one thread. `examples/first-light/AGENTS.md` holds its decisions.

A rough version of Tonight was built on palantir to test the idea, then thrown away. The glass, the
full-window picture and the timeline all drew with today's public API. Process, Develop and Settings
exist only as drawings.

## What is wrong

- **The best thing on screen is the smallest.** The picture shares a grey page with four outlined
  cards of equal weight. Glass has nothing to blur there.
- **Time has four axes.** The altitude gauge, the seeing chart, the frame bars and the slider in the
  bar each show the night their own way.
- **Process is hard to read.** The grid is as loud as the wires, and in a small window the graph
  shows at half size.
- **Develop hides its best parts.** Three docks hold one tab each, a slider at zero looks half full,
  presets are bare words, and "Hold for before" has to be guessed.
- **Settings is an empty page** with a draft, Save, Discard, a reset dialog and a question on close,
  for a dozen values.
- **A first reader meets the hard parts first:** a theme part with two derives, an accent solved per
  scheme, a trait for the docks, and more than 30 files.

## The new screens

**The picture is the window.** It covers every view, and what is worked on changes behind the
controls. Glass goes on what floats above it, never on the picture itself, as Apple
[says of its own](https://developer.apple.com/design/human-interface-guidelines/materials).

**One timeline, in every view.** A strip at the bottom holds play, the hour, the target's height and a
tick for each frame in its filter's color. Dragging it moves the night. It replaces the gauge, the
frame bars and the slider in the bar.

**Tonight** keeps the name, the counts, and two small cards: seeing and guiding.

**Process** lies over the picture, darkened and blurred, with no grid. A step is a glass card whose
picture runs to its edges, with a stock slider under it in place of the dial. A plus on a wire adds a
step right there.

**Develop** splits the picture into before and after with a handle that is dragged. The handle is a
lens, the one place where palantir's bent glass helps: it shows what lies under it. One panel holds
the curve over the histogram, the sliders, and the presets as small pictures.

**Settings** is a sheet over the picture. A value takes hold as it changes, so the timeline moves with
it. Reset becomes Undo until the next change, which needs no dialog.

## Decisions

**Colors are constants.** A reader finds the whole look in one file, and the glass is one function:

```rust
pub fn glass(ui: &mut Ui, id: &'static str, size: SizeSpec, body: impl FnOnce(&mut Ui)) {
    let frost = Material::frosted(22.0).with_max_luminance_for(DIM, GLASS);
    Panel::zstack().id_salt(id).size(size).show(ui, |ui| {
        ui.add_shape(
            Shape::rect().corners(16.0),
            Paint::from(GLASS).with_border(GLASS_EDGE).with_material(frost),
        );
        Panel::vstack().size(SizeSpec::FILL).padding(16.0).gap(10.0).show(ui, body);
    });
}
```

`with_max_luminance_for` keeps text readable when a bright part of the galaxy lies under a panel.

**An edit hands over the whole value.** `Settings` and `Recipe` are small `Copy` structs, so a slider
needs no action of its own:

```rust
Slider::new(settings.horizon_deg, 0.0..=60.0)
    .show(ui)
    .on_change(ui, move |horizon_deg| Action::Settings(Settings { horizon_deg, ..settings }));
```

**The app implements `App` and no other trait of palantir's.** It writes no macro and no palantir
derive; `fmt!` stays, as each example needs it. Docks, dialogs, themes and accents are left to
`palantir-showcase`, whose job is to show each part alone.

## The code

One folder, one file for each thing on screen, read from the top down. I expect about 2,500 lines
before tests, against 5,387 today.

```
main.rs        opens the window
lib.rs         the modules, for the tests that play the app
app.rs         FirstLight, View, Action: the state, and what each action does to it
look.rs        the colors, the text styles, glass()
night.rs       Clock, and where the target stands and which frames are taken at an hour
timeline.rs    the strip
tonight.rs     the title, seeing, guiding
process.rs     the cards and wires        graph.rs     Graph, Step, Kind
develop.rs     the split and the panel    recipe.rs    Recipe, the presets
curve.rs       the curve's points and their dragging
settings.rs    Settings and its sheet
pictures/      as it is
```

```rust
pub struct FirstLight {
    view: View,
    clock: Clock,
    settings: Settings,
    sheet: Option<Sheet>,
    graph: Graph,
    recipe: Recipe,
    /// Where before meets after, 0 to 1.
    split: f32,
    pictures: Pictures,
}

pub enum View { Tonight, Process, Develop }

/// The open settings, and what Undo brings back.
pub struct Sheet { undo: Option<Settings> }

pub enum Action {
    Show(View),
    OpenSettings,
    CloseSettings,
    ResetSettings,
    UndoReset,
    Settings(Settings),
    Seek(f32),
    TogglePlay,
    Graph(GraphAction),
    Recipe(Recipe),
    Split(f32),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Settings { latitude_deg: f64, horizon_deg: f32, plan: Plan, text_scale: f32 }
```

`FirstLight` owns all state, and each view is a function that borrows what it shows:

```
FirstLight::update   action ─► state;  clock + settings + graph + recipe ─► Order ─► thread
FirstLight::record   picture ─► view (tonight | process | develop) ─► timeline ─► settings sheet
thread               sky ─► steps of the graph ─► before, after, tones ─► wake the window
```

The mount's name and the park switch go, as neither changes the picture or the timeline. The tests
that play the app from `palantir-showcase` stay, and so do its checks of an idle frame.

## Decided

- **One dark look.** Photo and astronomy tools are mostly dark because the picture is. It removes the
  scheme, the accent picker and the theme part, about 600 lines. The cost: First Light no longer shows
  palantir's theming, and stops following the system's scheme.
- **The node graph stays**, about 400 lines more than a plain list of steps, as it shows wires,
  dragging and zoom at work together.
- **`Slider` fills from a point inside its range**, by a new public call, `Slider::fill_from(f64)`.
  Without it "0.00" looks half full. Material does it with a [centered
  track](https://developer.android.com/reference/kotlin/androidx/compose/material3/SliderDefaults).
  Refused: a slider drawn by the app, some 60 lines a newcomer has to read.

## Order of work

Each step leaves the gate green and the app whole.

1. The picture. Done.
2. The look: constants and `glass()`, the picture behind every view, the timeline, Tonight.
3. Settings as a sheet; the draft, the dialogs and the close question go.
4. Process: glass cards, the plus on a wire.
5. `Slider::fill_from`, then Develop: the split, the lens, one panel; the docks go.
6. What is left of the theme part goes, files settle into the layout above, and the lasting decisions
   move to `examples/first-light/AGENTS.md`, which today says the opposite of several.

Two things are still unmeasured: what the glass costs the GPU while the night plays, when the blur is
redrawn each time the picture changes, and how the app feels in a real window. Step 2 answers both
before the rest is built on it.
