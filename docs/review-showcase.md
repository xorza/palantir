# A new showcase

`palantir-showcase` rebuilt from the ground: what it shows, how it looks, and the code under it. The
target first, then the work in batches. Nothing here changes palantir's public API. Mockups of
Home, a sample and two feature pages go with this file.

# Part 1: Proposal

## Today

Read from the code and from pictures of all 24 pages at 1600 × 1000, scale 1, dark.

- **It opens on a settings form.** Nothing on the first screen says what palantir is or why a person
  would pick it.
- **It is a list of API variants.** 103 sections and 91 captioned tiles, most of them colored
  rectangles; apart from the settings form, no page shows widgets working together as an app.
- **Ten pages show the same thing twice**: a "Live" section with knobs, and static tiles of the
  same feature at fixed settings (clip, gradients, icons, images, materials, shadows, shapes, sizing,
  strokes, text input).
- **The demo is the smallest thing on the page.** A tile is 168 px. Content stops at 1040 px, and the
  Gradients page's at about 530: 712 px to its right are empty.
- **Settings outweigh content.** Five preference rows, seven swatches, the scale and the diagnostics
  hold the rail's lower 290 px for good, so it lists 15 of 24 pages, and the most striking ones
  (Gradients to GPU view) start below its fold.
- **The accent marks everything**: five filled segments, each slider and the open page, so it marks
  nothing.
- **Almost no code.** A page names its file and its APIs; only Custom widget shows a call that
  follows its knobs.
- **Test material sits in the tour**: "Rounded clip cases", "Plain keys with an input method on",
  lists to check by hand.
- **The README's strongest claims are not shown**: frames that stop when nothing moves, UI tests with
  no GPU, a theme as one value. By a name search of `src`, neither are `Stroke::with_dash`,
  `AnimationSpec::spring`, `TextEdit::buffered`, `Scroll::zoom_by`, `Ui::stream_image`,
  `Ui::drop_target`, `Ui::load_font`, `Ui::probe_text` and `Ui::gpu_pass_stats`.
- **Shortcuts read `Ctrl+K` on every system**, six hand-typed strings in `src/shell.rs`, where
  `Shortcut`'s `Display` gives the platform's label, as `src/input/AGENTS.md` decides.

## Root causes

1. **The unit is an API variant, not something a person wants to do.** Hence tiles, twins, and no
   whole app.
2. **A page has no single stage.** Knobs, variants, prose and code are separate blocks in a column,
   so each is small and none leads.
3. **The shell gives settings the room of content.**
4. **One page plays three parts**: the first screen a person sees, the scene of the frame benches, and
   a place for test cases. The benches need a form that holds still, so the tour opens on one.

## The target

### Three kinds of page

- **Home** says what palantir is in one sentence, runs the README's counter beside its own source, and
  opens the samples. Star trails turn behind it, drawn by a WGSL effect, and stop. A line under them
  counts the frames drawn, and says that a window where nothing moves draws none: the count stands
  still until the pointer or a key brings a frame.
- **Samples** are four small apps, each whole, each made of many features. *Show parts* pins a label
  on each part that opens its feature page.
- **Features** are 31 pages in six groups, one stage each.

Checks by hand move to one page at the rail's foot.

| Group | Pages |
|---|---|
| Arrange | Sizing, Containers, Text, Scroll & zoom, Clip & transform |
| Control | Buttons, Choices, Values, Text field, Color, Overlays, Tabs, Dock |
| Paint | Shapes, Strokes, Gradients, Shadows, Images, Icons |
| Light | Materials, Shaders, GPU view |
| Respond | Motion, Drag, Focus & keys, Windows, Background work |
| Extend | Custom widget, Theme, Frames, Testing |

| Sample | What it is | What it proves |
|---|---|---|
| Settings | a device's settings, with a reset dialog | forms, focus, validation, overlays; holds still, so the benches run on it |
| Develop | a photo editor: panels, sliders, a curve, a zoomable picture | dock, images, color, scroll and zoom, drag |
| Telemetry | a night at the telescope: charts, a gauge, a table | strokes, shapes, grid, motion, reflow |
| Patchbay | a node graph: pan, zoom, wires, a context menu | custom widgets, curves, transforms, hit testing |

### A feature page

- **One large stage** fills the window, with something real on it: a card of tonight's weather for
  Shadows, a toolbar for Sizing. Where a number explains the result, the stage measures it: the widths
  layout gave, how far a shadow reaches.
- **An inspector** at its side holds the knobs, each named as the field it sets.
- **Presets** under the stage are named settings of those knobs. Each old static tile worth keeping
  becomes one, so a feature is shown once and any variant can be taken further.
- **The code** under that is the stage's own source with the knobs' values in it. The value changed
  last is marked, in the inspector and in the code.
- **The page itself does not scroll.** The stage takes the height the presets and the code leave; the
  inspector and the code each scroll in their own box, the code at 260 px. The window opens at
  1600 × 1000 and goes down to 1000 × 680.

### Look

- **The stock theme and fonts**, as the tour shows what an app gets for free.
- **The accent marks two things**: the value changed last with its place in the code, and Home's one
  main action. The inspector's sliders and segments are neutral; a stock widget *on* the stage keeps
  its stock look.
- **A rail of 232 px, not 312.** A group is one row with its page count; a click opens or closes it in
  place, and going to a page opens its group. At a window height of 900 px every group's row shows with
  any one group open.
- **Appearance is one row at the rail's foot** that opens a popover: scheme, accent, motion,
  transparency, power, frame rate, scale, diagnostics.
- **Fewer boxes.** Stage, inspector and code are the only surfaces; a page has one line of prose.
- **Search finds APIs too**: `with_spread` finds Shadows.

### Where the old pages go

| Old page | New place |
|---|---|
| Controls | the Settings sample; its parts in Buttons, Choices, Values |
| Colors | Color; used in Develop |
| Tabs, Dock | Tabs, Dock; both used in Develop |
| Custom widget | Custom widget, the stepper kept |
| Overlays | Overlays, a preset for each kind; the menu bar also in Develop |
| Text input | Text field; the input-method cases to Checks |
| Focus & keyboard | Focus & keys; the ring's look to Theme |
| Sizing & spacing | Sizing, the old playground its start |
| Containers | Containers; the grid also in Telemetry |
| Text | Text; the property grid and the chat as presets |
| Clip & transform | Clip & transform; the rounded clip cases to Checks |
| Scroll & zoom | Scroll & zoom; used in Develop and Patchbay |
| Shapes, Strokes, Gradients, Shadows, Icons, Images | the page of the same name, tiles turned into presets |
| Materials | Materials; reduced transparency as a preset |
| Effects | Shaders |
| Motion | Motion; its drag to Drag |
| GPU view | GPU view |
| App & windows | Windows, and Background work for the job |

New: Frames (what a change repaints, what a pass costs, read from `gpu_pass_stats`), Testing (runs a
`Harness` test of the counter on a click and shows what it asserted), Theme, Drag.

## Shape

### Data structures

Types kept as they are: `PerScheme`, `Kit`, `Kits`, `Swatches`, `Tokens`, `Job`, `MadeImage`,
`CubeRenderer`, `Script`, `UnknownPage`, `RunError`, `Dialog`, and the windows page's `ExitState`.
Every type below derives `Debug`, by hand where a field is generic, as the workspace's lints ask.

```rust
// src/page.rs
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page { Home, Settings, Develop, Telemetry, Patchbay, Sizing, /* each feature */ Checks }
impl Page {
    pub const ALL: [Self; 37];
}

// src/entry.rs
#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) kind: PageKind,
    pub(crate) label: &'static str,
    pub(crate) blurb: &'static str,
    /// What the page answers to, shown as keycaps in its header.
    pub(crate) gestures: &'static [Gesture],
    pub(crate) source: Source,
    pub(crate) show: fn(&mut Ui, &mut AppState, Kit),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PageKind { Home, Sample, Feature(Feature), Checks }

#[derive(Clone, Copy, Debug)]
pub(crate) struct Feature {
    pub(crate) group: Group,
    /// Checked API names, from `api!`, which the search finds.
    pub(crate) apis: &'static [&'static str],
    /// The samples this feature is a part of.
    pub(crate) seen_in: &'static [Page],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Group { Arrange, Control, Paint, Light, Respond, Extend }
impl Group { pub(crate) const COUNT: usize = 6; }

/// Its `Display` is the platform's label.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Gesture { Chord(Shortcut), Wheel(ShortcutMods), Act(&'static str) }

/// A file of the crate, from `source!("src/demos/paint/shadows.rs")`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source { pub(crate) path: &'static str, pub(crate) text: &'static str }
```

- `Page` names a page. A link to a page that does not exist fails to compile, where today a label is
  compared at run time.
- `PageKind` holds what only a feature has, so Home cannot name a group or a sample its APIs.
- `Gesture` prints a chord through palantir's own label, so a page shows `⌘K` on macOS and `Ctrl+K`
  elsewhere. `Act` is a word that no key names: "drag", "pinch".
- `Source` holds a path and that file's text; `source!` builds both from one literal through
  `include_str!`, so a wrong path fails to compile.

```rust
// src/catalog.rs
pub(crate) fn entry(page: Page) -> &'static Entry;
pub(crate) fn find(label: &str) -> Option<Page>;
pub(crate) fn matching(query: &str) -> impl Iterator<Item = Page>;
```

- The one table from a page to its content, an exhaustive `match`, so a page with no entry fails to
  compile. `find` ignores case, for `--page` and a script's `page`.

```rust
// src/stage/mod.rs
pub(crate) trait Demo: Default + 'static {
    const ENTRY: &'static Entry;
    /// The first is what the page opens on; one alone shows no row of presets.
    const PRESETS: &'static [Preset<Self>];
    fn knobs(&mut self, inspector: &mut Inspector<'_>);
    fn stage(&mut self, ui: &mut Ui, app: &mut AppState, k: Kit);
}

pub(crate) struct Preset<D> { pub(crate) name: &'static str, pub(crate) set: fn(&mut D) }

/// One demo's state in its window's `Ui`.
struct StageState<D> {
    demo: D,
    listing: Listing,
    values: Vec<Shown>,
    marked: Marked,
}
impl<D: Demo> Default for StageState<D>;

/// What the person did last: picked a preset, or changed a knob.
#[derive(Clone, Copy, Debug)]
enum Marked { Preset(usize), Knob(&'static str) }

pub(crate) fn show<D: Demo>(ui: &mut Ui, app: &mut AppState, k: Kit);
```

- An empty `PRESETS` fails to compile, by a `const` assert in `StageState::default`.
- `StageState` starts at the first preset, so the opening state is written once. `Marked` holds one of
  the two: changing a knob clears the preset's mark, and picking a preset clears the knob's.

```rust
// src/stage/inspector.rs
pub(crate) struct Inspector<'a> {
    pub(super) ui: &'a mut Ui,
    pub(super) k: Kit,
    pub(super) quiet: &'a Quiet,
    pub(super) values: &'a mut Vec<Shown>,
    pub(super) marked: &'a mut Marked,
}
impl Inspector<'_> {
    pub(crate) fn group(&mut self, title: &'static str);
    pub(crate) fn number(&mut self, field: &'static str, value: &mut f32, knob: Number);
    pub(crate) fn count(&mut self, field: &'static str, value: &mut i32, range: RangeInclusive<i32>);
    pub(crate) fn choice<T: Copy + PartialEq>(
        &mut self, field: &'static str, value: &mut T, options: &[Choice<T>]);
    pub(crate) fn flag(&mut self, field: &'static str, value: &mut bool);
    pub(crate) fn color(&mut self, field: &'static str, value: &mut RgbaF32);
}

#[derive(Clone, Debug)]
pub(crate) struct Number {
    pub(crate) range: RangeInclusive<f64>,
    pub(crate) step: f64,
    pub(crate) unit: &'static str,
}
impl Number {
    /// The decimals the step has, 3 at most, as `Knob::decimals` finds them today.
    fn decimals(&self) -> usize;
}

/// From `choice!("Fill", Sizing::FILL)`, which takes `code` from the value's own tokens.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choice<T> {
    pub(crate) label: &'static str,
    pub(crate) value: T,
    pub(crate) code: &'static str,
}

/// A knob's value as the code shows it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown { pub(super) field: &'static str, pub(super) value: ShownValue }
#[derive(Clone, Copy, Debug)]
pub(super) enum ShownValue {
    Number { value: f32, decimals: usize },
    Count(i32),
    Code(&'static str),
    Flag(bool),
    Color(RgbaF32),
}
```

- `Inspector` draws a knob and notes its value for the code in one call, so the two cannot differ.
- `Number` holds no count of decimals beside its step, which already says it. In the code a `Number` has
  one decimal at least, as an `f32` literal does; a `Count` has none.

```rust
// src/stage/listing.rs
#[derive(Debug)]
pub(crate) struct Listing { lines: Vec<Line>, runs: Vec<Run> }
#[derive(Clone, Debug)]
struct Line { indent: usize, runs: Range<u32> }
#[derive(Clone, Copy, Debug)]
struct Run { text: &'static str, role: Role }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Role { Plain, Quiet, Field(&'static str) }
impl Listing {
    /// The body of `function` in `source`, its common indent removed.
    ///
    /// # Panics
    ///
    /// When `source` has no such function, or its body is over 40 lines.
    pub(crate) fn of(source: Source, function: &str) -> Self;
    pub(super) fn show(&self, ui: &mut Ui, k: Kit, values: &[Shown], marked: Option<&str>);
    pub(super) fn text(&self, values: &[Shown]) -> String;
}
```

- `Listing` is cut and lexed once, when the page first opens. A `Field` run is `self.name` in the
  source; it shows the knob's value, or itself where no knob sets it. `text` serves the copy button.

```rust
// src/look/quiet.rs
#[derive(Debug)]
pub(crate) struct Quiet { pub(crate) slider: SliderTheme, pub(crate) segmented: SegmentedTheme }

// src/look/appearance.rs, added
quiet: PerScheme<Quiet>,
pub(crate) const fn quiet(&self, scheme: ColorScheme) -> &Quiet;

// src/app_state.rs, fields added
pub(crate) show_parts: bool,
goto: Option<Page>,
impl AppState {
    pub(crate) fn goto(&mut self, page: Page);
    pub(crate) fn take_goto(&mut self) -> Option<Page>;
}

// src/samples/part.rs
/// Pin `page`'s label on the widget `on`, while parts show; a click opens the page.
pub(crate) fn mark(ui: &mut Ui, app: &mut AppState, k: Kit, on: WidgetId, page: Page);

// src/shell/mod.rs
#[derive(Debug)]
pub struct Shell { page: Page, app: AppState, kits: Kits, rail: Rail, preferences_set: bool }
impl Shell { pub fn open(page: Page) -> Self; }

// src/shell/rail.rs
#[derive(Debug, Default)]
pub(super) struct Rail {
    pub(super) query: String,
    /// The open page waits to be scrolled into view.
    reveal: bool,
    /// The groups a person has open, by `Group as usize`.
    open: [bool; Group::COUNT],
}
impl Rail {
    pub(super) fn show(&mut self, ui: &mut Ui, page: Page, app: &mut AppState, k: Kit);
    /// Open the group of `page` and scroll its row into view.
    pub(super) fn reveal(&mut self, page: Page);
}

// src/shell/appearance_panel.rs
pub(super) fn show(ui: &mut Ui, look: &mut Appearance, k: Kit);

// src/shell/shortcuts.rs
pub(super) fn handle(ui: &mut Ui, page: Page, rail: &mut Rail, app: &mut AppState);

// src/shot/mod.rs, changed
pub(crate) enum Mode {
    Window { page: Page },
    Shot { script: PathBuf, out: PathBuf, against: Option<PathBuf> },
}
```

- `Appearance` builds `quiet` with its palettes, once an edit.
- A search lists every match under its group's row and leaves `open` alone, so clearing it brings the
  list back as it was. Alt+↑ and Alt+↓ step through what it finds, or through every page.
- `AppState::goto` is the one way to a page, for the rail, a shortcut, a card of Home, a link and a part's
  label. `Shell` applies it between the rail and the page, so a page never changes under itself; one
  asked by the page itself waits for the next frame, which `Shell` asks for.

### Ownership

```
WinitHost
└─ owns Shell
   ├─ owns Page (the open one)
   ├─ owns Rail
   ├─ owns Kits
   └─ owns AppState
      ├─ owns Appearance ─ owns PerScheme<Quiet>
      └─ owns Option<Job>
         ├─ owns JoinHandle ─ thread: the worker
         └─ shared Arc<AtomicU16> → the worker

Ui (one per window)
├─ owns StageState<D>, one per feature opened
│  ├─ owns D
│  │  └─ GPU view only: shared Rc<RefCell<Cube>> → the frame's paint callback
│  ├─ owns Listing ─ borrows &'static str of the source
│  └─ owns Vec<Shown>
├─ owns one state per sample opened (Settings, Develop, Telemetry, Patchbay)
└─ owns ExitState, of the Windows page's close question

Inspector<'_>: borrows Ui, Quiet of Appearance, and StageState's values and mark, for one record
```

Every shared owner in the crate, with its verdict:

- **`Rc<RefCell<Cube>>`** (`src/pages/gpu_view.rs`, now a field of the GPU view's demo): kept.
  `GpuView::new` takes the renderer this way, as the framework calls it after the app's record returned.
- **`Arc<AtomicU16>`** (`src/job.rs`): kept. The worker and the frame overlap, neither outlives the
  other for certain, and the frame wants the latest count alone. Refused: a channel, which queues
  counts nobody reads.

### Calls

```
Shell::record(&mut self, WindowToken, &mut Ui)
├─ shortcuts::handle(&mut Ui, Page, &mut Rail, &mut AppState)
├─ Ui::set_focus_policy(FocusPolicy::default())           Focus & keys sets its own after it
├─ Appearance::apply(&self, &mut Ui)                      builds themes once an edit
├─ Rail::show(&mut self, &mut Ui, Page, &mut AppState, Kit)
│  ├─ catalog::matching(&str) -> impl Iterator<Item = Page>
│  └─ appearance_panel::show(&mut Ui, &mut Appearance, Kit)
├─ AppState::take_goto(&mut self) -> Option<Page>          then Rail::reveal(&mut self, Page)
├─ catalog::entry(Page) -> &'static Entry
├─ header(&mut Ui, &Entry, Kit)
├─ (entry.show)(&mut Ui, &mut AppState, Kit)
│  ├─ home::show
│  ├─ samples::telemetry::show ─ part::mark
│  └─ stage::show::<D>
│     ├─ Ui::with_singleton::<StageState<D>>              [allocates: first open]
│     │  └─ Listing::of(Source, "stage")
│     ├─ D::knobs(&mut self, &mut Inspector)              recorded first, in the right-hand cell
│     ├─ D::stage(&mut self, &mut Ui, &mut AppState, Kit)
│     ├─ presets(&mut Ui, &[Preset<D>], &mut Marked)
│     └─ Listing::show(&self, &mut Ui, Kit, &[Shown], Option<&str>)
├─ demos::windows::intercept(&mut Ui, Kit, &Appearance)    on every page: it answers the window's close
└─ Appearance::apply(&self, &mut Ui)                      an edit of this frame builds its theme now

run() -> ExitCode
├─ Mode::of(args) -> Result<Mode, RunError>
├─ WinitHost::run                                          [I/O: window, GPU]
└─ shot::shots(&Path, Folders) -> Result<(), RunError>   [I/O: files, GPU]
```

The knobs are recorded before the stage, in explicit grid cells, so a change shows in the frame that
made it and no page needs `request_relayout`.

### Modules

```
src/
├─ lib.rs, main.rs, error.rs, app_state.rs, job.rs, made_image.rs, cube_renderer.rs,
│  dialog.rs
├─ page.rs            Page
├─ entry.rs           Entry, PageKind, Feature, Group, Gesture, Source, api!, source!
├─ catalog.rs         entry, find, matching
├─ look/              appearance, kit, per_scheme, tokens, quiet
├─ stage/             mod (Demo, Preset, StageState, show), inspector, listing
├─ demos/<group>/     one file per feature: its Demo and its ENTRY
├─ samples/           settings, develop, telemetry, patchbay, part
├─ home/              mod, trails.wgsl
├─ checks.rs
├─ shell/             mod (Shell), rail (Rail), appearance_panel, shortcuts
├─ shot/              as today
└─ bench.rs
```

```
lib ─→ shell, shot        bench ─→ shell        shot ─→ shell, catalog
shell ─→ catalog
catalog ─→ home, samples, demos, checks
home, samples, demos, checks ─→ stage, samples::part, entry
stage, samples::part ─→ entry ─→ app_state ─→ page, look, job
```

`page` holds the names alone and `catalog` the table alone: a table beside `Page` would tie every demo
that links to a page into a cycle, and `Entry` beside `Page` would tie in `app_state`.

**Agreement.** Every type a graph names is declared above or kept; `goto`, `values` and `marked` are
the only channels between a page and what surrounds it, and each is a field of the owner drawn.

## Decisions

- **A copy, `palantir-showcase2`, reworked page by page.** It runs whole from the first day: a page's
  entry is a `fn` of the signature today's pages have, so old pages and new ones stand in one table
  until the last old one goes. The old crate stays as it is, the scene of the benches and the tests,
  until the cutover. Cost: about 8,000 lines exist twice until then, so a change palantir forces on the
  showcase lands in both. The copy takes `src` alone; the old crate's tests, which hold the allocator
  and the oracle, depend on the copy and run its pages too. Refused: a fresh crate that the old one
  borrows from, nothing twice but no whole app until late; a rework in place, which breaks the benches
  and the goldens page by page.
- **Whole apps beside single features.** Flutter calls its Gallery
  [deprecated](https://raw.githubusercontent.com/flutter/gallery/main/README.md) and recommends
  Wonderous first, which
  "[isn't just a demonstration, it's a fully functional app](https://flutter.dev/blog/wonderous-explore-the-world-with-flutter)";
  [shadcn/ui](https://ui.shadcn.com/) opens on composed screens, and
  [Slint's examples](https://github.com/slint-ui/slint/tree/master/examples) hold a gallery beside
  whole apps. Refused: features alone, as today; samples alone, which hide what each part can do.
- **One stage with presets, not a page of tiles.** Bret Victor asks for
  "[direct, interactive control of each parameter](https://worrydream.com/LadderOfAbstraction/)" from
  one concrete example, and warns of widgets that
  "[dump the user in a sandbox and say 'figure it out for yourself'](https://worrydream.com/ExplorableExplanations/)":
  a preset is the way in, a knob the way on. Cost: two variants no longer sit side by side. Where the
  comparison is the point, as image filtering, the stage itself shows both.
- **The code is the stage's own source, its values live.** WinUI Gallery pairs each control with its
  code, where
  "[you can try values live with NumberBox inputs and see the matching XAML and C#](https://devblogs.microsoft.com/ifdef-windows/winui-gallery-3-0-is-here-tableview-charts-inkcanvas-and-more)";
  its snippets are written by hand with
  [substitutions](https://raw.githubusercontent.com/microsoft/WinUI-Gallery/main/WinUIGallery/Controls/ControlExample.xaml.cs).
  Cutting the real function removes the second copy. Refused: snippets by hand, which drift;
  `stringify!`, which loses the layout; a syntax-highlighting crate, for two roles of color.
- **Two levels, and no third.** NN/g finds that designs beyond two disclosure levels
  "[typically have low usability](https://www.nngroup.com/articles/progressive-disclosure/)". A group
  opens in the rail, a page has no tabs of its own.
- **A group opens and closes in place**, as WinUI's NavigationView "[will expand or collapse the
  subtree](https://learn.microsoft.com/en-us/windows/apps/design/controls/navigationview)" of an item.
  Refused: only the open page's group open, where a look into another group leaves the page; every page
  listed, about 1,500 px of rows, which scrolls the striking pages out of sight again. Cost: two clicks
  to a page in a closed group.
- **The switch waits for all four samples**, so the first version shows docks, images, drag and custom
  widgets in use. Refused: Settings and Telemetry first, or alone. Cost: the two crates stand side by
  side longer.
- **Groups are named for what a person does**, as Diátaxis asks of a guide:
  "[from the perspective of the user, not of the machinery](https://diataxis.fr/how-to-guides/)".
  Refused: Widgets, Input, Layout, Paint, Runtime, the framework's own parts.
- **Preferences move into one popover.** What the first display shows
  "[tells users that it's important](https://www.nngroup.com/articles/progressive-disclosure/)".
- **A page is an enum, not an index or a label.** Links between samples and features are the design's
  spine, and a broken one should not compile.
- **What a kind of page has sits in its variant.** `apis` and `seen_in` belong to `Feature`. Refused: the
  same fields on every entry, empty where they mean nothing.
- **Testing runs its `Harness` inside the page's own frame**, on a click. Tried in a scratch crate on the
  public API: a harness built, clicked and dropped inside another's record found its click, in 2 to
  3.5 ms unoptimized. Refused: a thread for it.
- **Generic over the demo, not `dyn`.** The set is closed and each page is a `fn` pointer in the table
  already, so `stage::show::<Shadows>` costs nothing and needs no downcast for its state.
- **The tour opens in the stock accent**, lime on dark and amber on light: what an app gets without a
  setting. Refused: one of the tour's six seeds, a first look no app made from its code would have; a
  new stock accent, which changes every app on the stock theme. Cost: a stage of stock controls stays
  loud.
- **The benches run on the Settings sample, with a new baseline.** It holds still, has a field and two
  hover targets, and is a screen a person opens. Refused: the old screen kept for the benches alone, a
  screen nobody opens; the old and new screens timed side by side once. Cost: frame numbers from before
  the cutover compare with none after it.

## Not proven yet

- **Zero allocation with a listing on the page.** Values go through `fmt!` into the frame's arena, so
  it should hold; the gate decides in batch 4.

# Part 2: Plan

Each batch leaves the gate green and the copy a whole app. Paths are in `palantir-showcase2/` unless the
item names the old crate. Until batch 10 the benches run on the old showcase, which takes no change of
its own but what palantir forces on it. After batch 4 there is something to look at: a good point to
stop and judge the direction before 29 more features follow.

Each batch from 4 on deletes the old page files it replaces, and each helper of `src/scaffold/` with its
last caller.

## 1. Copy the showcase (no change in behavior)

`palantir-showcase2/`, `Cargo.toml`, `.cargo/config.toml`, the old crate's `Cargo.toml`.

- [ ] `Cargo.toml` and `src/` of the old crate, verbatim but for the crate's name; its benches, tests and
  examples stay where they are.
- [ ] The copy left out of the three nowinit lanes beside the old crate; a `shot2` alias.
- [ ] The old crate dev-depends on the copy, with `internals`.

## 2. Sort the copy's files (no change in behavior)

- [ ] `src/appearance.rs`, `src/scaffold/{kit,per_scheme,tokens}.rs` and `bisect` → `src/look/`.
- [ ] `src/scaffold/dialog.rs` → `src/dialog.rs`.
- [ ] `src/shell.rs`, 1,066 lines that hold the page table, the rail, the search, the preferences and the
  shortcuts → `src/shell/{mod,rail,appearance_panel,shortcuts}.rs`, `src/scaffold/rail.rs` with
  them, and the table → `src/catalog.rs`.

## 3. Pages by name

- [ ] `PAGES` and its indices (`Shell::open(usize)`, `page_idx`, `page_labels`, `PAGE_COUNT`) → `Page`,
  `Entry`, `catalog`, `AppState::goto`. Today's pages come in as `PageKind::Old(Flow)`, a variant and a
  rail group that exist until batch 8; `Page` gains a variant with each new page and loses one with
  each old one.
- [ ] `src/shot/mod.rs:39,41,281` and `src/shot/tests.rs:497`: a `Page` through `catalog::find`, not the
  indices 0 and 5.
- [ ] The typed `Ctrl+K`, `Ctrl+Tab`, `Ctrl+wheel`, `Ctrl +`, `Ctrl −` of the old
  crate's `src/shell.rs:191,284,351,539,765` → `Gesture` and `Shortcut`'s `Display`; a test of the
  labels, whose text differs by system.
- [ ] The old crate's `tests/alloc/gates/mod.rs` and `tests/visual/fixtures/page_oracle.rs` also run each
  page of the copy.

## 4. The new shell and two features

- [ ] `look::Quiet` and `Appearance::quiet`; a test that a quiet slider and segment hold 3:1 on the
  surround in both schemes and wear no accent.
- [ ] `shell`: the narrow rail; its groups, with a test each for a click, a jump and a search; search over
  APIs; the appearance popover; the window's minimum size.
- [ ] `stage`, with the demos Sizing and Shadows in place of the old pages.
- [ ] Tests over the features of `Page::ALL`: each listing cuts, and each knob's field is in it; each of
  its `apis` is in its source; each preset records; a changed knob changes its own run of the listing
  and no other. The copied tests that draw every page in both schemes go on over `Page::ALL`,
  and `CENSUS` changes its rows with the pages, in each batch.
- [ ] `Listing` tests on hand-written source: nested braces, a brace in a string, in a `char` and in a
  comment, a lifetime, a missing function, 40 and 41 lines, a float and a count.

## 5. Paint and Light

- [ ] Shapes, Strokes (with dashes), Gradients, Images (with a streamed one), Icons, Materials, Shaders,
  GPU view: each old tile a preset, or dropped with a line in the commit that says why.

## 6. Arrange and Control

- [ ] Containers, Text (with a loaded font and a text probe), Scroll & zoom, Clip & transform.
- [ ] Buttons, Choices, Values, Text field (with a buffered one), Color, Overlays, Tabs, Dock.

## 7. Respond and Extend

- [ ] Motion (with springs), Drag (with a drop target), Focus & keys, Windows, Background work.
- [ ] Custom widget, Theme.
- [ ] Frames; `run` asks the host for `collect_gpu_stats`, without which `gpu_pass_stats` is empty.
- [ ] Testing.
- [ ] Checks, with the cases the tour drops.

## 8. Home, Settings and Telemetry

- [ ] `samples::part` and `Feature::seen_in`; a test that records each sample with its parts showing and
  holds its marks to the features that name it. Each feature's `seen_in` is filled as its sample lands.
- [ ] Settings, holding still at rest, and `src/bench.rs` over it: a field and two hover targets, with
  today's test that they answer on the bench surface. The Controls page, the copy's scene until here,
  goes, and `PageKind::Old`, `Flow` and `src/scaffold/` with it.
- [ ] Telemetry.
- [ ] Home. The trails are paint-only, so the page asks one record at their end through
  `Ui::request_repaint_after` to bring the count up to date. Tests: no frame follows that one, and
  reduced motion paints the trails at their end from the start.

## 9. Develop and Patchbay

- [ ] Develop, its picture made in code as `MadeImage` does.
- [ ] Patchbay.

## 10. Cutover

The old crate's benches, tests and examples, on the copy alone.

- [ ] `benches/palantir.rs`: the copy's `bench::Showcase`.
- [ ] `tests/alloc/gates/{mod,on_gpu,backdrop}.rs`, `tests/visual/fixtures/page_oracle.rs`: the copy's
  `Page::ALL` alone; `Shell::open(0)` as the still tree becomes `Page::Settings`.
- [ ] `tests/visual/fixtures/{gradient,material}.rs`: `internals::PageScene` over `Page` and the popup
  button's id, in the copy; the goldens `showcase_gradients_page` and `showcase_materials_page`
  made again and looked at.
- [ ] `examples/reel/cube.rs`: `CubeRenderer` from the copy.
- [ ] "The showcase's first page" becomes the Settings sample in `AGENTS.md`, `benches/AGENTS.md`,
  `benches/palantir.rs`, `README.md` and `docs/PERF.md`, with a new
  baseline, which `docs/PERF.md` says compares with no earlier run, and a new
  `docs/media/frame_bench.png`; the links to `pages/custom_widget.rs` in `README.md` and `src/lib.rs`.

## 11. Take the name (no change in behavior)

- [ ] The old crate's benches, tests and examples move into the copy verbatim, and the rest of it, which
  nothing calls by then, goes. In one batch, as a package with neither a library nor a binary does not
  build.
- [ ] `palantir-showcase2` becomes `palantir-showcase`: the workspace, the aliases, the nowinit lanes.
- [ ] The lasting decisions above into `AGENTS.md`, and this file deleted.
