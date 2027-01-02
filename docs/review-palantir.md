# Review: owners, calls and layers across palantir

The big shape is right. The crates stand apart, a frame is one line of calls, and no whole stage or
subsystem can go. What costs is smaller and repeats: **one fact kept by two owners, and a step that
keeps them equal by hand.** Most of the layers that can go exist only for that step, and seven of
the nine bugs below come from it or from a boundary only some widgets can cross.

This proposal gives each such fact one owner. That removes about thirty types, one level of the
parts handles, and the bugs.

It is the big picture: what crosses between parts is settled here, and the inside of a part is
designed when its batch starts.

## The bugs

Eight were reproduced by a test. The last, and what a release build shows in the second, are by
reading alone.

| What happens | Cause |
|---|---|
| A hover row is left with the opposite of what the screen shows, and no frame comes. After a relayout, in a cold first frame, and for a widget enabled or disabled under the pointer. A drag misses a new drop target the same way | [Seen and told](#the-pointer-has-one-memory-for-two-listeners) |
| A font or effect loaded in the `update` that skips its record panics in debug; in release old pixels can stay | [The skip](#what-a-frame-was-made-under-is-read-too-early-and-spelled-three-times) |
| An app that takes `UiCommands` out of its `Commands` loses a later action | [The queue](#one-command-queue-is-two-lists) |
| Page Down moves an app's own scroller and the stock `Scroll` around it | [Scroll keys](#two-widget-protocols-are-closed-to-apps) |
| An `EditableLabel` jumps by the theme's margin as its editor opens | [One slot, two readings](#smaller-causes) |
| `MenuBar::show` answers with the last frame's `disabled` | [One slot, two readings](#smaller-causes) |
| An image of another host paints nothing, and its handle says `Ready` | [Smaller causes](#smaller-causes) |
| After a panic an app catches inside `with_state`, the row stays lent and each later frame panics | [Smaller causes](#smaller-causes) |
| A `Remote` can settle before the answer to `open_window` or a loaded font shows (by reading) | [What a window owes](#what-a-window-owes-is-copied-then-patched) |

## Root causes

### What a record routes has two owners

The routes sit in `RecorderParts` and the closures of their rows in `UiParts`. Two clears, two swaps
and four double borrows keep the halves together, and `UiParts` exists for the second half alone.
The split had a reason: the rows named the app's action, which a `Recorder` may not. Since `Ui::map`
they name none.

```
before                                     after
Ui ─ Held ─ UiParts                        Ui ─ Held ─ Recorder ─ RecorderParts
            ├─ Recorder ─ RecorderParts                            └─ owns Routes{list, pointer,
            │             └─ owns Routes                                   handlers, rows}
            └─ owns RowStore
Dispatcher                                 Dispatcher
├─ shown:  Routing{Routes, RowStore}       └─ shown: Routes
└─ before: Routing{Routes, RowStore}
```

Three buffers rotate today, and one of them is always empty. Two are enough: the record writes one,
the screen holds the other, and the swap leaves the record before in the recorder, where the end of
the record reads it. GPUI holds the same two, its `rendered_frame` and `next_frame`
([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)).

### One command queue is two lists

`Commands<A>` holds `UiCommands` beside a list of asks, and a marker in the first stands for the
next entry of the second. An app reaches the first through `DerefMut` and can take it away, markers
and all. Then each answer belongs to the ask before it.

Each ask keeps its own place, the count of commands ahead of it. There is no marker to lose, and the
`unreachable!` and the `expect` that guard it go.

### The pointer has one memory for two listeners

`settle` decides two things by one comparison, against what the last record pass read. Whether the
looks need another frame is rightly asked of that. Whether the rows must hear a change is not: they
were told at dispatch, before every pass.

```
before                                     after
hover_read, pointer_read ─┬─ next frame    read: PointerSeen ── next frame, for looks
                          └─ row edges     told: PointerSeen ── edges, for rows and drags
told{focused, hovered}   ── at dispatch    told_focus
```

Flutter compares against what it last told too, after each frame
([`updateAllDevices`](https://api.flutter.dev/flutter/rendering/MouseTracker/updateAllDevices.html)).

The pointer's edges are also written in types of their own (`PointerStep`, `StepKind`,
`PointerAround`, `ScrollStep`) that mirror the public `Click`, `Drag` and `ScrollInput`, and the
dispatcher translates. The edge holds the public value from the start.

### What a frame was made under is read too early, and spelled three times

A skipped record keeps the old tree, which is right only while the fonts and effects are the ones it
was recorded under. They are read before `App::update`, which may load some. So the schedule asks
again after `update`, and keeps what the record then begins under, not what the frame was planned
under.

The same facts have several spellings. `LoadEpochs` names a font and an effect count, and both
baselines copy its fields. Icons and the device each keep a count that says "record again", which
`ContentEpoch` already says and whose doc refuses a count for each kind.

```
before                                          after
ImageRegistry ── makes ContentEpoch             ImageRegistry ── makes ContentEpoch
GpuPainter    ── shares it                      painters, icons ── share it
IconRegistry  ── owns an epoch of its own       attach_device   ── advances it
SharedDevice  ── owns an epoch of its own
RecordBaseline{7 fields}                        RecordBaseline{loads, theme, content, reductions}
FrameBaseline{font, effect, ..}                 FrameBaseline{loads, ..}
```

`RenderPlan{clear, damage}` is a third copy: the frame that is submitted already holds the clear
color. Only the damage travels.

### What a window owes is copied, then patched

`FrameSchedule` knows whether a window needs another frame. `close` copies the answer into
`RecordedFrame`, and four places correct the copy when something is asked later. The winit host
misses two of those corrections, so its `Remote` reads a stale answer.

```
before                                          after
schedule.asked ─copy→ RecordedFrame.asked       host: run frame → follow loads
                      ↑ presenter, headless,          → WindowFrames::owes() → report, log, pace
                        offscreen, harness patch
```

The winit host opens windows only once its loop is idle, after the frame is logged. Until then the
queue of window commands holds the open, so the log asks the queue too: a window whose open has no
answer yet is not settled.

The remote's log has the same trouble. The runtime opens, updates and removes each window's entry,
and `RanFrame` exists to carry the summary to it. `RemoteEnd` owns the entry and removes it on drop.

### Two widget protocols are closed to apps

These are the two real breaks of isolation. Core finds the one taker of a wheel, but stock `Scroll`s
settle a key among themselves in a private list, so an app's scroller is not seen. And the popup
trigger lists its users (`Popup, Menu, EditMenu, ColorButton, ComboBox`) and branches on one of
them.

```
before                                          after
key → every On::Within route                    Window::scroll_key_target(axis)
    → Viewports::key_owner (stock only)           the innermost around focus that pans and has room
                                                  along it, from the cascade, as for the wheel
enum TriggerOwner{5 widgets}                    struct TriggerKind{calls, yields}, a const beside
                                                  each widget
```

Flutter looks up the same way: the nearest scrollable around a widget, in the axis asked for
([`Scrollable.maybeOf`](https://api.flutter.dev/flutter/widgets/Scrollable/maybeOf.html)).

### Widgets copy state that another owner holds

- **The undo history keeps the whole text again**, to notice an app that replaced it. The field has
  owned its draft for some time, so the one place that replaces the draft clears the history.
- **The dock remembers which tab menu is open**, which the menu's trigger row knows.
- **`EditableLabel` and `DragValue` each remember that their editor is open**, which the text field
  knows. Both repair the difference with the same block.
- **A radio option holds its look twice**, and a window holds each scheme's theme twice.
- **`LookPlan` owns a 360 byte copy of a look**, made when the theme was borrowed from `ui`. It is
  an `Rc` now, so the plan borrows. The text style that every caller passes alike goes too.

### The GPU half spells one thing several ways

- **A pipeline's name.** `PipelineAsk` names all fifteen; the census, the fields of
  `FormatPipelines`, two variant structs, a pair and five accessors name them again. One key indexes
  one array, as Bevy keys a [specialized
  pipeline](https://docs.rs/bevy/latest/bevy/render/render_resource/trait.SpecializedRenderPipeline.html).
- **"This backdrop is still held."** The backend knows; each window keeps a guess that a list of
  evictions corrects through a callback. The window asks when it opens a frame.
- **The live backdrops**, copied from the cascade into the `RenderBuffer` after it is built. They
  are lent from the cascade.

### A record states more than it can be

- **`LoweredPaint` has a material that a chrome can never wear**, held by an assert. The material
  moves to the one case that has it, and a chrome holds the same paint without it.
- **What a material reads is decided once and matched three times.** The decision yields the fill
  and the capture, and two types go.
- **Entry rows lie in one table for all planes**, so each plane carries an offset into it and a
  column of scales it could derive. Every other column of a node lives in its plane; this one moves
  there.
- **What a panel keeps is built twice**, once in the scratch and once in the measure cache, with a
  view type and a pass over all nodes between. Both hold a `KeptPool`.

### Smaller causes

- **One slot, two readings.** The label and its editor each resolve the field's theme by hand, and
  the label forgets the margin. A menu bar reads its response anew by id, which answers from the
  last frame. Both use what the first reading gave.
- **A handle of another host is silent for images alone.** Painters and icons panic, so images do.
- **A lent state row returns only on a normal exit.** What else a record leaves open, the next pass
  clears. The row outlives the pass, so it alone needs a guard that returns it.
- **The system's settings are held and folded twice** on their way to `HostFacts`. Each report
  applies to `HostFacts` itself.
- **An icon set's id is a reused slot and a 16-bit stamp**, so a stale handle can one day draw a
  wrong icon. A number that is never reused fits the same four bytes.

## Target

### Data structures

Only what crosses between parts.

```rust
// palantir-core/src/ui/routing/routes.rs: all one record leaves for the edges to come.
pub struct Routes { list: Vec<Route>, pointer: PointerWake, handlers: HandlerStore, rows: RowStore }

// palantir-core/src/ui/recorder_parts.rs: `routes` is the running record's, and between two the one
// before the one on the screen, until `open_pass` clears it.
pub struct RecorderParts {
    pub window: Window, pub forest: Forest, pub overlays: OverlayStack,
    pub(crate) layout_reads: LayoutReads, pub routes: Routes, pub asks: FrameAsks,
}

// palantir-core/src/ui/mod.rs: `Held` stays private, so no app makes a `Ui` of another action.
pub struct Ui<A> { held: Held, action: PhantomData<fn() -> A> }
pub(crate) struct Held(Recorder);
// palantir-core/src/parts.rs, module `ui`: what `UiParts` did, as functions.
// A `Ui` derefs to its `Recorder`, so nothing reaches for that here.
pub fn open<A>(window: Window) -> Ui<A>;
pub const fn of_frame<A>(frame: Frame<'_, A>) -> &mut Ui<A>;
pub fn record_pass<T: App>(ui: &mut Ui<T::Action>, app: &T, pass: RecordPass);

// palantir-core/src/ui/routing/dispatcher.rs
pub struct Dispatcher<A> { shown: Routes, actions: Vec<A>, commands: UiCommands, .. }
impl<A> Dispatcher<A> {
    pub const fn take(&mut self, recorded: &mut Routes);           // one swap
    pub fn end_record(&mut self, window: &mut Window, overlays: &mut OverlayStack,
                      before: &mut Routes) -> bool;
}

// palantir-core/src/ui/commands.rs: an ask runs once as many commands ran as its place says, or
// none is left.
pub struct Commands<A> { ui: UiCommands, asks: VecDeque<(usize, Ask<A>)>, skip: bool }

// palantir-core/src/input/mod.rs: `read` is set as a pass opens, `told` as an edge is pushed or a
// row told. `told.pos` moves with each event, heard or not, so a new listener hears no old move.
struct PointerSeen { hovered: Option<WidgetId>, drop_target: Option<WidgetId>, pos: Option<Vec2> }
// palantir-core/src/input/mod.rs: whether another frame must show or hand on what the pointer's new
// place changed, by `read` or by `told`.
impl Input { pub fn settle(&mut self, listeners: &dyn Listens) -> bool; }
// palantir-core/src/input/frame_edges.rs: local points are computed as the edge is pushed. `input`
// may not name `WidgetInput`, which is of `ui`, so that one has a `From<PointerInput>`.
pub enum PointerInput {
    Press(PointerButton, Click), Click(PointerButton, Click),
    Release(PointerButton), Drag(PointerButton, Drag), Scroll(ScrollInput),
}

// palantir-core/src/ui/resources/mod.rs: `icons` takes a clone of the images' ContentEpoch.
struct SharedResources {
    images: ImageRegistry, icons: IconRegistry, texture_limit: Cell<TextureLimit>, ..
}
// palantir-core/src/common/load_epochs.rs: moved from `ui::resources`, which `damage` may not name.
pub struct LoadEpochs { pub font: u32, pub effect: u32 }
// palantir-core/src/damage/frame_baseline.rs
pub struct FrameBaseline { clear: RgbaF32, loads: LoadEpochs, collision_overlay: bool }
// palantir-core/src/ui/frame_report.rs: no `asked` and no `plan`.
pub struct RecordedFrame { damage: Option<Damage>, .. }
impl RecordedFrame { pub const fn report(&self, owes: Option<FrameCause>) -> FrameReport; }
// palantir-core/src/window/window_commands.rs: whether an open that `from` asked is unanswered.
impl<A> WindowCommands<A> { pub fn awaits_answer(&self, from: WindowToken) -> bool; }

// palantir-host/src/host/window_frames/schedule/mod.rs
struct RecordBaseline {
    loads: LoadEpochs, theme_epoch: u32, content_epoch: u32, reductions: Reductions,
}
impl FrameSchedule {
    fn still_holds(&self, now: RecordBaseline) -> bool;     // the record on the screen, for a skip
    fn begin_record(&mut self, now: RecordBaseline);        // the one place a baseline is kept
}
// palantir-host/src/host/window_frames/mod.rs: the one answer to "does it need another frame": what
// the schedule was asked, a window it follows, a screenshot on its way.
impl<A> WindowFrames<A> { pub fn owes(&self) -> Option<FrameCause>; }
// palantir-host/src/host/winit/remote/log_entry.rs: dropping it removes the window from the log.
struct LogEntry { log: Arc<FrameLog>, token: WindowToken }
// palantir-host/src/host/host_cpu.rs: the one door for what the system says.
impl HostCpu { fn set_facts(&mut self, facts: HostFacts) -> Option<HostFacts>; }
impl SystemReport { fn apply(self, facts: HostFacts) -> HostFacts; }

// palantir-render/src/gpu/pipeline/pipeline_key.rs
pub enum PipelineKey { Quad(QuadDraw), Mesh, Image(ShapeForm), Curve, Raster(RasterForm) }
pub struct FormatPipelines { format: TextureFormat, cells: [ClipVariant; PipelineKey::COUNT] }
// palantir-render/src/gpu/wgpu_backend/mod.rs
impl WgpuBackend { pub fn holds_backdrop(&self, owner: RenderOwnerId, key: BackdropKey) -> bool; }

// PUBLIC, palantir-core
impl Window { pub fn scroll_key_target(&self, axis: Axis) -> Option<WidgetId>; }
pub struct LookPlan<'a> {
    look: &'a WidgetLook, defaults: &'a SlotDefaults, key: AnimationKey, press: PressEdge,
}
```

### Ownership graph

```
main
└─ WinitHost → WinitRuntime
   ├─ owns HostCore
   │  ├─ HostCpu{Frontend, HostFacts}
   │  │  └─ shared Rc UiResources → text, images{ContentEpoch}, icons, effects, clipboard
   │  └─ HostDevice → WgpuBackend → pipelines[PipelineKey], atlases, backdrops (the truth of "held")
   ├─ owns Vec<NativeWindow>
   │  ├─ RemoteEnd → LogEntry ── shared Arc FrameLog ══ other threads
   │  └─ WindowFrames<A>
   │     ├─ Ui<A> → Recorder → Window{Input{read, told}, settings with the themes}
   │     │                   → Routes (being recorded)
   │     ├─ Dispatcher<A> → Routes (on the screen)
   │     ├─ UpdateRounds<A> → Commands<A>
   │     ├─ FrameSchedule → asked, RecordBaseline
   │     └─ Engines, Presenter → BackdropCaptures
   └─ channel → palantir-worker ══ (bound 1024)
```

### Call graph

```
WindowFrames::record(spec, app)
├─ open_frame → FrameSchedule::plan(baseline) -> FramePlan
├─ UpdateRounds::run → Dispatcher::dispatch → App::update
│  └─ carry_out: a command, or the ask whose place has come
├─ a skip stands where FrameSchedule::still_holds(baseline read now)
├─ else record_frame
│  ├─ FrameSchedule::begin_record(baseline read now)
│  ├─ ui::record_pass → open_pass clears `routes` → App::record     ×1..3
│  ├─ Engines::arrange
│  ├─ Dispatcher::take(&mut recorder.routes)
│  ├─ Input::settle: edges against `told`, next frame against `read`
│  └─ Dispatcher::end_record(window, overlays, &mut recorder.routes): focus, hover, ends
└─ close_frame -> RecordedFrame{damage, ..}

each host after a frame
├─ follow loads; answer opens where the host can at once        both ask the schedule
├─ WindowFrames::owes() -> Option<FrameCause> → report | pace
└─ winit: owes(), or Driven where WindowCommands::awaits_answer(token) → LogEntry::record

Presenter::open    → BackdropCaptures keeps each key where WgpuBackend::holds_backdrop
Presenter::submit  → WgpuBackend::submit{buffer, clear, live backdrops lent by the cascade}   [GPU]
```

### Boundaries

The crates and the module order stay, held by `internals::module_order` and `internals::boundary`.

| Boundary | What holds it |
|---|---|
| Popup trigger against its widgets | No widget is named in `popup/`; each passes a `TriggerKind` |
| Scroll keys against stock `Scroll` | The cascade answers; a test scrolls an app's own scroller |
| A `Ui`'s action against an app | `Held` stays crate-private |
| The remote log against the runtime | Only `RemoteEnd` holds a `LogEntry` |

### Shared ownership that stays

Every `Rc` and `Arc` was judged, and each has holders whose lifetimes really overlap.

- **`UiResources`**: each window and the app's `Assets`; a `Recorder` has no lifetime to borrow by.
- **`TextShaper`, `ImageHandle`, `IconSet`, `GpuPainter`, loaded themes**: the app keeps them.
- **`ContentEpoch`**: an app edits a painter while no host runs.
- **`WgpuImageStore`**: the registry writes between frames, before there is a device.
- **Every `Arc`**: it crosses a thread, a wgpu callback or the system.

### Guards

| Guard that goes | What holds it now |
|---|---|
| `unreachable!` and `expect` on `Command::Ask` | No marker exists |
| Assert "a chrome wears no material" | The type has no field for one |
| `EditState::seen` compared at each edit | `follow_cur`, the one writer, clears the history |
| `Menu::close_now` in the dock | The trigger row closes a popup not recorded |
| The eviction list of `Backdrops` | A result that went is not in the table the window asks |

Two stay. The assert in `compute_paint_only` checks `still_holds`. A backdrop that finds its result
gone still shows the clear, as another window can evict after the question.

## Decisions

- **The rows join `Routes`; the pair type `Routing` goes.** Handlers already live there, and a
  route's taker indexes both. Refused: `Routing` as a field of the recorder, which keeps a type only
  to hold two others.
- **`UiParts` becomes functions, not a unit type.** A handle whose fields only its own crate reads
  has no parts type, as the root `AGENTS.md` says.
- **A hover told at the end of a record counts as the record's own move.** The frame it asks for
  stays in the run that ends a hover loop. Refused: counting it as an outside cause, as a focus told
  there is, which starts that run again each time and lets such a loop draw forever.
- **Key scrolling holds its target for a frame, as the wheel does.** Of two Page Downs in one frame,
  the second does not move on to the outer scroll.
- **Showing a widget still pans stock scrolls alone.** `Viewports` stays for that, as it moves their
  state. An app's scroller between two of them waits for an app that has one.
- **A panic an app catches may cost its record, never the state.** Refused: a guard on each scope a
  record opens, for what the next pass clears anyway.
- **An icon set's release counts at the drain, not at the drop.** The drain runs inside the submit,
  after the window closed its frame, so it makes no other window draw.
- **A value the app puts in place of the draft ends the undo history at once.** The old text shown
  again later does not bring it back. Refused: a second copy of the text, compared at each edit,
  which was right while the buffer was the app's own.
- **Four handle types stay four.** An image is freed alone, icon sets in batches, an effect never,
  and a painter is edited. One generic handle would need a flag for each.
- **The encoder and the composer stay two.** Merging them removes only the payload types, which
  tests, benches and a second consumer use.
- **The traits stay, but for two.** Of 72 in shipped code, `InstanceDisplay` restates wgpu's own and
  `EventToAction` names one closure of one place. `PassState` was a candidate: its fake shows
  *which* object a pass binds, and a count of calls would not.
- **The composer keeps its copy of the texture limit.** One call writes both, and lending it would
  thread it through the whole build.
- **`text_edit` keeps its files.** Model, operations, session, handler and record are five real
  jobs.
- **`window_frames` may name the `winit` feature.** Only the sentence in the host's `AGENTS.md` is
  wrong. A feature for a fourth host waits for one.

### Changes to the public API

- **Each scroller asks who takes a scroll key**, by `Window::scroll_key_target`. Refused: core
  handing the key to its one target, which brings the key tables of each axis into core for one kind
  of widget.
- **A `LookPlan` borrows its look, and `wear` reads the text style from the `Ui`.** A look taken
  straight from `ui.theme()` can't be worn then, as the plan would hold the `Ui`: a widget holds its
  theme part first, as the stock ones do. If the button bench gets slower, the plan keeps its copy
  and only the text parameter goes.
- **Painting another host's image panics**, in every build, as a painter's and an icon's do.
  Refused: a placeholder, by which one of three like handles differs.
- **`On::CommitEdit` waits for an app that needs it.** It would let a field say that it holds an
  edit, where core now guesses by the focus and the topmost overlay. Only an app's field under two
  blocking overlays meets the gap.

## Plan

Each batch leaves the gate green. A batch whose inside is still open starts by designing it.

### 1. Plain bugs

`editable_label/mod.rs`, `menu_bar/mod.rs`, `ui/recorder.rs`, `shape/record_store/mod.rs`

- [ ] `show_label` takes `slot.defaults.margin`. A row with a themed margin joins
  `the_label_and_its_editor_take_one_rect`.
- [ ] `MenuBar::show` returns the response it took first, its `focused` refreshed. Test: `disabled`
  in the frame it changes, both ways.
- [ ] `with_state` gives the row back as it drops, so on a caught panic too. Test: the next frame
  reads the row and records.
- [ ] PUBLIC: an image of another host panics where it is recorded, for paints and effect images.

### 2. One record, one value

`ui/routing/`, `ui/ui_parts.rs`, `ui/recorder_parts.rs`, `ui/commands.rs`, `window_frames/`

- [ ] Move the rows into `Routes`; drop `UiParts`, `Routing`, `Dispatcher::{before, lend}`. Check
  `a_widget_that_leaves_ends_what_it_began` and `hot_struct_sizes_are_pinned`.
- [ ] Give each ask its place; drop `Command::Ask`. Test: the queue taken apart by an app.
- [ ] Return `EventBatch` in place of `Made`; write `EventToAction`'s bound where it is used.
- [ ] One `Route::awaits_press` for `hears_press` and `takes_press`, which must agree.
- [ ] Update `ui/AGENTS.md` ("What a record routed") and the module lists of the order test.

### 3. What the pointer was seen and told

`input/`, `ui/routing/dispatcher.rs`

- [ ] Design `settle`, `read` and `told`. Outcome: a row hears each change once, by the next frame.
- [ ] `end_record` tells the hover, and `settle` asks the frame for it, so the loop guard holds.
  Tests: a row that moves itself from under the pointer ends at the guard; a relayout, a cold first
  frame, a widget enabled and disabled under the pointer, a drag over a moved target.
- [ ] Edges hold `PointerInput`; drop `PointerStep`, `StepKind`, `PointerAround`, `ScrollStep`.
- [ ] One frame boundary: `clear_edges` resets the queue's flags, and `settle` cuts through
  `cut_gesture`. `an_evicted_capture_and_a_held_press_never_share_a_frame` guards it.

### 4. What a frame was made under, and what it owes

`ui/resources/`, `icons/`, `damage/`, `window_frames/`, `harness/`, `offscreen/`, `winit/`

- [ ] `still_holds` and `begin_record`, each from a baseline read after `update`; `content_moved`
  keeps comparing with the count the frame opened at. Tests: a font and an effect loaded in an
  `update` that skips.
- [ ] Move `LoadEpochs` to `common/`, on its own.
- [ ] `LoadEpochs` whole in both baselines; icons and the device advance `ContentEpoch`; drop
  `SharedDevice`.
- [ ] `owes()` in place of `RecordedFrame.asked` and its four patches. The winit host follows loads
  at the end of each frame, before it logs, as `about_to_wait` does not run while Windows drags a
  window. Test: a `Remote` click that opens a window settles after the answer, in the runtime's own
  order.
- [ ] `LogEntry` in `RemoteEnd`; drop `RanFrame`.
- [ ] `RecordedFrame.damage` in place of `RenderPlan`. Wide and mechanical, 22 files: a commit of
  its own.
- [ ] `HostCpu::set_facts` as the one door; drop `SystemPreferences` and `Followed`.

### 5. Protocols open to apps

`scroll/`, `popup/`, `cascade/`, `ui/window/`

- [ ] Design `scroll_key_target`: it asks for a widget that pans, as a canvas may take the wheel and
  no keys, and the two may sit on different nodes of one widget.
- [ ] PUBLIC: add it; drop `Viewports::key_owner` and `moves_along`. Test: an app's scroller inside
  a `Scroll`; keep both tests of nested scrolls in `panning.rs`.
- [ ] `TriggerKind` in place of `TriggerOwner`. `text_edit/tests/context_menu.rs` guards it.

### 6. State with one owner, in the widgets

`text_edit/`, `editable_label/`, `drag_value/`, `dock/`, `radio_group/`

- [ ] Design the session: closed, asked or open, held by the field. An ask that is never recorded
  lapses.
- [ ] Drop `EditState::seen` and its checks. Its two tests move to the field.
- [ ] `EditableLabel` and `DragValue` read the session; drop `EditableLabelState` and both repairs.
- [ ] `Menu::for_id` for each tab with a menu, closed at the price of two lookups, its chip's
  handler opening it; drop `TabMenu`, `TabMenuTarget`, `Menu::close_now`. Check the menu's layer and
  `cargo gate-test tab_menu`.
- [ ] `RadioOption` holds one `ToggleRow`; drop `OptionWidget` and `SegmentPlace`.

### 7. Looks and themes

`theme/look/`, `ui/window/`, the widget themes, `color_picker/`

- [ ] PUBLIC: `LookPlan<'a>`; drop the `text` of each `plan` and `WidgetLook::to_animated`. Measure
  a page of many buttons first and after: `wear` is inlined for a measured 3.9 % of a frame.
- [ ] A window's themes live in its settings alone; drop `HeldTheme::given` and `held_settings`.
- [ ] Color widgets pass the app's `Option` style on, so the theme's own slot is not checked again.

### 8. The GPU half

`render/gpu/`, `render/renderer/backdrop_captures/`, `host_device.rs`

- [ ] Design `PipelineKey` and its set. `the_worker_builds_what_most_apps_draw_first` holds the
  order.
- [ ] One array of pipelines; drop `QuadVariants`, `RasterVariants`, `RasterDraws`,
  `RasterPipelinePair` and the five accessors.
- [ ] `holds_backdrop` in place of the eviction list and its callback; lend the live backdrops.
- [ ] `WgpuBackend::new` makes the texture binding and attaches the image store, not the host.
- [ ] `RasterPass` takes its label and capacity from each tenant; drop `RasterTenant`.
- [ ] `wgpu::wgt::WgpuHasDisplayHandle` in place of `InstanceDisplay`.
- [ ] Sketch one atlas handle for pages and scratch textures. Build it only if the entry gets
  simpler.

### 9. The record and its damage

`shape/`, `damage/`, `scene/tree/`, `encoder/`

- [ ] Design `LoweredPaint` without a material, and `ChromeRow` over it. It is pinned at 64 bytes,
  which holds only if the focus ring's flag moves to the tree.
- [ ] `record_fill` resolves a material once; drop `MaterialRead` and `WornMaterial`. A gradient
  that is all transparent takes no atlas row, as the doc says.
- [ ] `RawDamage` holds the rects with their places in paint order; nine paired calls become one.
- [ ] Drop the `has_nan` of what only a debug assert reads, 25 of 31; the release checks are
  stricter.

### 10. Layout and cascade

`cascade/`, `layout/`, `widgets/layouts/`

- [ ] Entry rows in `PlaneCascade`; drop `entries_base` and `shape_scales`.
- [ ] `KeptPool` in the measure snapshot; drop `NodeRuns` and the backward pass. Measure the cached
  and the resizing layout benches with a grid, as a restore may scan more.
- [ ] `usize` in `HugItem` and `FillItem`, and one `AxisShare` for stack and grid.
- [ ] `CascadeKey::reuse` returns `Option<Refresh>`; drop `CascadeReuse`.

### 11. Small ends

- [ ] Icon set ids that are never reused, stored as `[u16; 2]` so no row grows. They stay numbered
  across the process, as now, so another host's set still panics.
- [ ] `ShapedText` in place of `ResolvedShape`, its twin.
- [ ] A frame count of the host's own for image streaming, which now runs on the shaper's clock.
- [ ] Stale docs: `paint_sink/mod.rs` (one encoder instance), `icon_draw_row.rs` (a group's
  scissor), `cascade_key.rs` (a root's layer), and "none names a host" in the host's `AGENTS.md`.
