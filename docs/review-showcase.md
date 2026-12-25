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
  opens the samples. Star trails turn behind it, drawn by a WGSL effect, and stop; the line under them
  then says how many frames were drawn and that none have been since.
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

### Look

- **The stock theme and fonts**, as the tour shows what an app gets for free.
- **The accent marks two things**: the value changed last with its place in the code, and Home's one
  main action. The inspector's sliders and segments are neutral; a stock widget *on* the stage keeps
  its stock look.
- **A rail of 232 px, not 312.** Groups are closed to their name and page count, and the open page's
  group is open, so every group shows at a window height of 900 px.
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

Types kept as they are: `Appearance`, `PerScheme`, `Kit`, `Kits`, `Swatches`, `Tokens`, `Job`,
`MadeImage`, `CubeRenderer`, `Script`.

```rust
// src/page.rs
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page { Home, Settings, Develop, Telemetry, Patchbay, Sizing, /* each feature */ Checks }
impl Page {
    pub const ALL: [Self; 37];
}

// src/entry.rs
#[derive(Clone, Copy, Debug)]
pub(crate) enum PageKind { Home, Sample, Feature(Group), Checks }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Group { Arrange, Control, Paint, Light, Respond, Extend }

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) kind: PageKind,
    pub(crate) label: &'static str,
    pub(crate) blurb: &'static str,
    /// Checked API names, from `api!`.
    pub(crate) apis: &'static [&'static str],
    /// Samples this feature is a part of.
    pub(crate) seen_in: &'static [Page],
    pub(crate) source: Source,
    pub(crate) show: fn(&mut Ui, &mut AppState, Kit),
}

/// A file of the crate, from `source!("src/demos/paint/shadows.rs")`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source { pub(crate) path: &'static str, pub(crate) text: &'static str }
```

- `Page` names a page. A link to a page that does not exist fails to compile, where today a label is
  compared at run time.
- `Source` holds a path and that file's text; `source!` builds both from one literal through
  `include_str!`, so a wrong path fails to compile.

```rust
// src/catalog.rs
pub(crate) fn entry(page: Page) -> &'static Entry;
pub(crate) fn find(label: &str) -> Option<Page>;
pub(crate) fn matching(query: &str) -> impl Iterator<Item = Page>;
```

- The one table from a page to its content, an exhaustive `match`, so a page with no entry fails to
  compile.

```rust
// src/stage/mod.rs
pub(crate) trait Demo: Default + 'static {
    const ENTRY: &'static Entry;
    /// The first is what the page opens on.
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

- `StageState` starts at the first preset, so the opening state is written once. `Marked` holds one of
  the two: changing a knob clears the preset's mark, and picking a preset clears the knob's.

```rust
// src/stage/inspector.rs
pub(crate) struct Inspector<'a> {
    ui: &'a mut Ui,
    k: Kit,
    quiet: &'a Quiet,
    values: &'a mut Vec<Shown>,
    marked: &'a mut Marked,
}
impl Inspector<'_> {
    pub(crate) fn group(&mut self, title: &'static str);
    pub(crate) fn number(&mut self, field: &'static str, value: &mut f32, knob: Number);
    pub(crate) fn choice<T: Copy + PartialEq>(
        &mut self, field: &'static str, value: &mut T, options: &'static [Choice<T>]);
    pub(crate) fn flag(&mut self, field: &'static str, value: &mut bool);
    pub(crate) fn color(&mut self, field: &'static str, value: &mut RgbaF32);
}

#[derive(Clone, Debug)]
pub(crate) struct Number {
    pub(crate) range: RangeInclusive<f32>,
    pub(crate) step: f32,
    pub(crate) decimals: usize,
    pub(crate) unit: &'static str,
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
struct Shown { field: &'static str, value: ShownValue }
#[derive(Clone, Copy, Debug)]
enum ShownValue { Number { value: f32, decimals: usize }, Code(&'static str), Flag(bool), Color(RgbaF32) }
```

- `Inspector` draws a knob and notes its value for the code in one call, so the two cannot differ.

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
    fn show(&self, ui: &mut Ui, k: Kit, values: &[Shown], marked: Option<&str>);
    fn text(&self, values: &[Shown]) -> String;
}
```

- `Listing` is cut and lexed once, when the page first opens. A `Field` run is `self.name` in the
  source; it shows the knob's value, or itself where no knob sets it. `text` serves the copy button.

```rust
// src/look/quiet.rs
#[derive(Debug)]
pub struct Quiet { pub slider: SliderTheme, pub segmented: SegmentedTheme }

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
pub struct Shell { page: Page, app: AppState, kits: Kits, search: Search, preferences_set: bool }
impl Shell { pub fn open(page: Page) -> Self; }

// src/shell/search.rs
#[derive(Debug, Default)]
struct Search { query: String, reveal: bool }

// src/shot/mod.rs: the shot tool names no page table of its own
pub trait Tour: App + Sized {
    fn labels() -> impl Iterator<Item = &'static str>;
    fn open(label: Option<&str>) -> Option<Self>;
}
```

- `Appearance` owns a `PerScheme<Quiet>`, built with its themes, once an edit.
- `Shell` applies `goto` after the page is recorded, so a page never changes under itself.

### Ownership

```
WinitHost
└─ owns Shell
   ├─ owns Page (the open one)
   ├─ owns Search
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
└─ owns one state per sample opened (Settings, Develop, Telemetry, Patchbay)

Inspector<'_>: borrows Ui, Quiet of Appearance, and StageState's values and mark, for one record
```

Every shared owner in the crate, with its verdict:

- **`Rc<RefCell<Cube>>`** (`src/pages/gpu_view.rs`): kept. `GpuView::new` takes the renderer this way,
  as the framework calls it after the app's record returned.
- **`Arc<AtomicU16>`** (`src/job.rs`): kept. The worker and the frame overlap, neither outlives the
  other for certain, and the frame wants the latest count alone. Refused: a channel, which queues
  counts nobody reads.

### Calls

```
Shell::record(&mut self, WindowToken, &mut Ui)
├─ Appearance::apply(&self, &mut Ui)                      builds themes once an edit
├─ rail::show(&mut Ui, &mut Shell parts, Kit)
│  ├─ catalog::matching(&str) -> impl Iterator<Item = Page>
│  └─ appearance_panel::show(&mut Ui, &mut Appearance, Kit)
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
└─ AppState::take_goto(&mut self) -> Option<Page>

run() -> ExitCode
├─ Mode::of::<Shell>(args) -> Result<Mode, RunError>
├─ WinitHost::run                                          [I/O: window, GPU]
└─ shot::shots::<Shell>(&Path, Folders) -> Result<(), RunError>   [I/O: files, GPU]
```

The knobs are recorded before the stage, in explicit grid cells, so a change shows in the frame that
made it and no page needs `request_relayout`.

### Modules

```
src/
├─ lib.rs, main.rs, error.rs, app_state.rs, job.rs, made_image.rs, cube_renderer.rs
├─ page.rs            Page
├─ entry.rs           Entry, PageKind, Group, Source, api!, source!
├─ catalog.rs         entry, find, matching
├─ look/              appearance, kit, per_scheme, tokens, quiet
├─ stage/             mod (Demo, Preset, StageState, show), inspector, listing
├─ demos/<group>/     one file per feature: its Demo and its ENTRY
├─ samples/           settings, develop, telemetry, patchbay, part
├─ home/              mod, trails.wgsl
├─ checks.rs
├─ shell/             mod (Shell), rail, search, appearance_panel, shortcuts
├─ shot/              as today, over Tour
└─ bench.rs
```

```
lib ─→ shell, shot        bench ─→ shell
shell ─→ shot (Tour), catalog
catalog ─→ home, samples, demos, checks
home, samples, demos, checks ─→ stage, samples::part, entry
stage, samples::part ─→ entry ─→ app_state ─→ page, look, job
```

`page` holds the names alone and `catalog` the table alone: a table beside `Page` would tie every demo
that links to a page into a cycle, and `Entry` beside `Page` would tie in `app_state`.

**Agreement.** Every type a graph names is declared above or kept; `goto`, `values` and `marked` are
the only channels between a page and what surrounds it, and each is a field of the owner drawn.

## Decisions

- **A new crate, `palantir-showcase2`, beside the old one, renamed at the end.** It takes what survives
  (look, job, images, cube, shot tool) from the old crate as a dependency, so nothing exists twice, and
  the benches, goldens and gates keep running on the old screens until the cutover. Refused: a copy of
  the crate, 8,000 lines whose structure is what has to go; a second tree in one crate, which gives one
  package two shells and two `Kit`s to tell apart; a rewrite in place, which breaks the benches and
  the goldens page by page.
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
- **Groups are named for what a person does**, as Diátaxis asks of a guide:
  "[from the perspective of the user, not of the machinery](https://diataxis.fr/how-to-guides/)".
  Refused: Widgets, Input, Layout, Paint, Runtime, the framework's own parts.
- **Preferences move into one popover.** What the first display shows
  "[tells users that it's important](https://www.nngroup.com/articles/progressive-disclosure/)".
- **A page is an enum, not an index or a label.** Links between samples and features are the design's
  spine, and a broken one should not compile.
- **Generic over the demo, not `dyn`.** The set is closed and each page is a `fn` pointer in the table
  already, so `stage::show::<Shadows>` costs nothing and needs no downcast for its state.
- **The benches name the Settings sample, not "the first page".** It holds still, has a field and two
  hover targets, and is a screen a person opens. Cost: frame numbers start a new baseline at the
  cutover.

## Not proven yet

- **A `Harness` inside a running app's frame**, for Testing. It is public and runs with no GPU; that
  one can run while another `Ui` records has not been tried. If it cannot, the page runs it on a thread
  and shows the result through the waker, as Background work does.
- **Zero allocation with a listing on the page.** Values go through `fmt!` into the frame's arena, so
  it should hold; the gate decides in batch 3.

## Open

| Question | Options | Pick |
|---|---|---|
| Where the work happens | a new crate over the old one's survivors; a copy; in place | the new crate |
| The tour's default accent | the stock lime and amber; a calmer one of the tour's own | stock: it is what an app gets |
| How many samples before the cutover | Settings and Telemetry, then the rest; all four | all four, as two leave Dock and Custom widget with no app to point at |
| The frame bench's screen | the Settings sample, a new baseline; the old screen kept for the bench alone | the sample |

# Part 2: Plan

Each batch leaves the gate green. Until batch 9 the old showcase stays what the benches and tests
run. After batch 3 there is something to look at: a good point to stop and judge the direction
before 29 more pages follow it.

## 1. Move the look into its own module (old crate, no change in behavior)

- [ ] `src/appearance.rs`, `src/scaffold/{kit,per_scheme,tokens}.rs`, and `bisect` of
  `src/scaffold/mod.rs` → `src/look/`, `pub`.
- [ ] `src/job.rs`, `src/made_image.rs`, `src/shot/`, `src/error.rs`: `pub`, for the new crate alone.

## 2. Free the shot tool from the page table (old crate)

- [ ] `src/shot/mod.rs:39,41,281`: `UnknownPage`, `Mode::of` and `play` reach `Shell` by name →
  generic over `Tour`, which `Shell` implements.
- [ ] `src/shot/tests.rs`: a page by label, not by the indices 0 and 5.

## 3. The new crate, its shell and two features

`palantir-showcase2/`, `Cargo.toml`, `.cargo/config.toml`.

- [ ] The crate, with the old one its dependency; left out of the three nowinit lanes; a `shot2` alias.
- [ ] `page`, `entry`, `catalog`, `app_state`, `look::Quiet`, `stage`, and `shell` with rail, search and the
  appearance popover.
- [ ] Shortcut labels from `Shortcut`'s `Display`, in place of the typed `Ctrl+K`, `Ctrl+Tab`,
  `Ctrl+wheel`, `Ctrl +`, `Ctrl −` of `src/shell.rs:191,284,351,539,765,929`; a wheel's modifier and a
  held key take the same platform name.
- [ ] Demos Shadows and Sizing.
- [ ] Tests, table-driven over `Page::ALL`: each page settles and draws in both schemes; each feature's
  listing cuts, and each knob's field is in it; each `apis` name is in its page's source; each preset
  records; a changed knob changes its run of the listing and no other.
- [ ] `Listing` tests by hand-written source: nested braces, a brace in a string and in a comment, a
  lifetime beside a `char`, a missing function, 40 and 41 lines.
- [ ] The zero-allocation gate over the new pages, in the new crate's `tests/alloc`.

## 4. Paint and Light

- [ ] Shapes, Strokes (with dashes), Gradients, Images (with a streamed one), Icons, Materials, Shaders,
  GPU view: each old tile a preset, or dropped with a line in the commit that says why.

## 5. Arrange and Control

- [ ] Containers, Text (with a loaded font and a text probe), Scroll & zoom, Clip & transform.
- [ ] Buttons, Choices, Values, Text field (with a buffered one), Color, Overlays, Tabs, Dock.

## 6. Respond and Extend

- [ ] Motion (with springs), Drag (with a drop target), Focus & keys, Windows, Background work.
- [ ] Custom widget, Theme, Frames.
- [ ] Testing, after a trial of a `Harness` inside a frame.
- [ ] Checks, with the cases the tour drops.

## 7. Home, Settings and Telemetry

- [ ] `samples::part` and `Entry::seen_in`; a test that records each sample with its parts showing and
  holds its marks to the features that name it.
- [ ] Settings, holding still at rest, with a field and two hover targets for the `Scene`.
- [ ] Telemetry.
- [ ] Home; a test that its frames stop once the trails do, and that reduced motion draws none of them.

## 8. Develop and Patchbay

- [ ] Develop, its picture made in code as `MadeImage` does.
- [ ] Patchbay.

## 9. Cutover

- [ ] `benches/palantir.rs`, `src/bench.rs`: the `Scene` is `Page::Settings`.
- [ ] `tests/alloc/gates/{mod,on_gpu,backdrop}.rs`, `tests/visual/fixtures/page_oracle.rs`: over
  `Page::ALL`; `Shell::open(0)` as the still tree becomes `Page::Settings`.
- [ ] `tests/visual/fixtures/{gradient,material}.rs`: `PageScene` over `Page`; the goldens
  `showcase_gradients_page` and `showcase_materials_page` made again and looked at.
- [ ] `src/shot/tests.rs`: `CENSUS` over the new pages.
- [ ] `examples/reel/cube.rs`: from the new crate.
- [ ] The old `src/pages`, `src/scaffold` and `src/shell.rs` deleted.
- [ ] "The showcase's first page" becomes the Settings sample in `AGENTS.md`, `benches/AGENTS.md`,
  `README.md` and `docs/PERF.md`, with a new baseline and a new `docs/media/frame_bench.png`; the links
  to `pages/custom_widget.rs` in `README.md` and `src/lib.rs`.
- [ ] The lasting decisions above into `AGENTS.md`, and this file deleted.

## 10. Take the name (no change in behavior)

- [ ] The survivors, the benches, the tests and the reel move into the new crate verbatim; the old crate
  goes; `palantir-showcase2` becomes `palantir-showcase`, in the workspace and the aliases.
