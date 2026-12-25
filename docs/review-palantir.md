# Review: palantir

The whole crate, its derive crate and its showcase, at `2fdecce5a`; the one commit since adds a document. A defect
marked **seen** was reproduced at that commit by a throwaway test in a copy, and the value beside it is what the test
printed. An unmarked one comes from reading and a trace, and its test is written first and must fail before the fix. An
expected value is derived by hand: a test that disagrees on its first run means the value is derived again, not pasted.

A path that starts at a module (`widgets/…`, `gpu/…`) is under `src/`; `ps/` is `palantir-showcase/`. A name such as
`DMG-1` is an item of the plan and has one entry there. **PUBLIC** marks a change to the public API or its documented
behavior; the owner approved each.

- [Part 1: Proposal](#part-1-proposal): the causes, the target, the decisions
- [Part 2: Plan](#part-2-plan): 19 batches

# Part 1: Proposal

The crate's shape is right and stays. No import runs against the stated module order, no counted pointers form a cycle,
and one frame path serves every host. What is wrong are single facts read where they do not hold, and most of it sits
where a fact has two readers that ask it at different moments.

## Root causes

Ordered by what they cost a person using an app.

1. **A row's place stands for its identity.** The glass on screen is found by its row index, and rows are ordered by
   positions that tie, so a pane shows what lay under another one. (DMG-1, DMG-2, DMG-3; DMG-4 is why no test saw it)
2. **A pass routes keys by the focus it started with, and some readers ask the live one.** The key that clicks a button
   also types into the field it focuses; two strikes count as one; Home joins keys typed before it. (WGC-7, WGC-1,
   INP-1, TED-1, SCN-1, OVL-1, OVL-4)
3. **A gesture or a draft keeps what it latched after the thing it measured has moved**: the pointer's place, the scale,
   the value, the focus. (VAL-1, DFA-1, INP-2, TED-2, TED-3, DCK-1, OVL-2, OVL-3, SCR-2)
4. **A shape is worked out by a detour that divides by nothing at its limit.** A fully rounded triangle vanishes, a
   thick border folds back at a sharp corner, some dark blues open in the picker as gray. (CMP-1, PIP-1, PRA-5, PRA-3,
   SML-5)
5. **An end is told before it is one.** The system hears "quit" while the app still saves; a failed host drops the app
   under open windows; a swapchain is gone and the frame says nothing changed; a settle ends before the last result.
   (PLT-1, PLT-2, OWN-1, DEV-1, HST-2)
6. **What a platform forgets is sent only on a change, and a frame is asked for only where one platform reaches.**
   (WIN-1, WIN-2)
7. **A fact has two copies.** The harness's list of open windows and the app's; the first frame's scheme and its fade; a
   row ticked in one pass and snapped in the other. (HST-1, UIF-1, SML-1, API-1, DUP-2 to DUP-5)
8. **Layout hands a child a size that is not its share**: the row's width where the row has room, the slot where the
   axis scrolls, the offer where one child is longer. (LAY-1, LAY-2, LAY-3)
9. **A tolerance in px is applied to what is not px, and none where a px rounds.** (SHP-1, SCN-2, PRB-1; SCR-1)
10. **A step is anchored where `f64` cannot count.** (VAL-3, VAL-6, VAL-7, VAL-9)
11. **Presence is read from "was it read", and room from one shelf.** Text on screen loses its shape, measured text
   keeps one nobody draws, an atlas grows while most of it is idle, a memory warning frees a part. (TXT-1, TXT-2, ATL-1,
   BRS-1, BRS-3)
12. **Work of a burst falls on one frame.** (HOT-1 to HOT-5, COM-1)

What is left is local: a wrong value at one site, a comment that states what the code no longer does, a test or a bench
that does not reach what its name says.

## Data structures

Each type the target adds or changes, by the root cause it removes. Types named without a declaration stay.

### Backdrops

```rust
// damage/row_matcher.rs
pub(super) struct ChangedLeg {
    pub(super) span: Span,
    pub(super) order_inverted: bool,
    /// Some matched row has another index in its node than last frame.
    pub(super) rows_shifted: bool,
}
// damage/backdrop_walk.rs: BackdropWalk; `walked` is an ArrayVec<[u32; CAP]>, the rect index of each backdrop walked,
// in paint order
pub(super) fn drop_held(&mut self, owner: WidgetId);      // no capture of the owner's is held this frame
// primitives/identity/backdrop_keys.rs: the keys sort by owner, so an owner's are one range
impl BackdropKeys { pub(crate) fn drop_owner(&mut self, owner: WidgetId); }
```

*A capture is held under a key only while the key names the same row*: a shift drops the owner's keys, the cost being
one capture more on that frame.

### Triangles

```rust
// shape/geometry/triangle_geometry/mod.rs; `GrownTriangle` goes
pub(crate) struct PlacedTriangle {
    corners: [Vec2; 3],        // the sharp ones
    radius: f32,
    inradius: f32,
}
impl PlacedTriangle {
    /// `radius` is held to 0..=inradius. Corners on one line have no inradius and are the caller's to drop, as
    /// `TriangleGeometry::place` does: `debug_assert!(inradius > 0.0)`.
    pub(crate) fn new(corners: [Vec2; 3], radius: f32) -> Self;
    pub(crate) const fn corners(&self) -> [Vec2; 3];
    pub(crate) const fn radius(&self) -> f32;
    pub(crate) const fn inradius(&self) -> f32;
    pub(crate) fn translated(self, by: Vec2) -> Self;                // kept
    pub(crate) fn bbox(&self) -> Rect;                               // the incenter comes from the side lengths
}
```

*`radius <= inradius`* is held by the one constructor. `inradius` is stored, as the composer reads it for each triangle
of each frame and it costs three square roots. The polygon the template wants is the one it was given, so
nothing is inset and grown back.

### Keys and focus

```rust
// input/mod.rs, over Focus::read, which `Focus::begin_pass` sets
impl Input {
    /// Whether `id` holds the focus now and held it as this pass opened: only then are the pass's keys its own.
    pub(crate) fn holds_keys(&self, id: WidgetId) -> bool;
}
// input/input_queue/mod.rs
/// What a press is to the scope that takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyRole { Types, Commands }               // Commands: later presses wait a frame
impl InputQueue { pub(super) fn note_key(&mut self, press: KeyPress, role: KeyRole); }
// input/mod.rs: Input gains
pointer_read: Option<Vec2>,       // where the pointer was as the last pass opened, set beside `hover_read`

// cascade/rows/focus_row.rs, from tab_stop_row.rs: a row for each focusable node
pub(crate) struct FocusRow {
    pub(crate) plane: Plane,
    pub(crate) root: WidgetId,
    pub(crate) id: WidgetId,
    pub(crate) idx: i16,
    /// Tab lands here, and does not only start here.
    pub(crate) stop: bool,
}
// cascade/mod.rs: `Cascade::tab_stops` becomes
focus_rows: Vec<FocusRow>,
fn has_tab_stop(&self) -> bool;                             // some row has `stop`: whether Tab wakes a frame
// input/scopes.rs
impl Scopes {
    /// A claim after a close in one frame stands: takes `owner` out of `closing`, and the path is resolved again.
    pub(super) fn reclaim(&mut self, owner: WidgetId);
    /// The innermost scope of the focus path that takes Space takes no text, so a Space there acts.
    pub(super) fn space_acts(&self) -> bool;
}
```

### Gestures and drafts

```rust
// widgets/press_point.rs: new, beside `press_start.rs`, which stays; a state row of the widget while its press lasts
/// Where the press last pointed, as `Response::press_fraction` answers.
#[derive(Clone, Copy, Debug)]
struct PressPoint(Vec2);
/// This frame's fraction, kept while the button is held; the kept one where the pointer has no position. The release
/// drops it, and a disabled widget has none.
pub(crate) fn pointed(ui: &mut Ui, response: &Response, band: f32) -> Option<Vec2>;

// widgets/scroll/scroll_state.rs
struct DragAnchor {
    axis: Axis,
    start: f32,
    /// The drag's travel `start` was read at.
    from: f32,
    scale: Option<f32>,          // another than the frame's: the anchor starts again
}
const HELD_ZOOM: RangeInclusive<f32> = 1e-9..=1e9;
impl ScrollState {
    /// Where `scale` is another than the anchor's: starts again from the clamped offset and the drag's travel now.
    fn apply_thumb_drag(&mut self, axis: Axis, drag: Drag, travel: Option<ThumbTravel>, scale: Option<f32>);
}
// widgets/scroll/mod.rs
impl ScrollGeometry { fn holds(&self, pointer: Vec2) -> bool; }   // inside the outer box; false before a layout

// widgets/text_edit/mod.rs, in place of `draft_edited: bool`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DraftHold {
    #[default]
    Following,
    Edited,
    /// Handed over: follows as soon as the value moves.
    Committed,
}
// widgets/text_edit/editor.rs: one fn for two sides
enum Toward { Previous, Next }
fn move_grapheme(&mut self, toward: Toward, by: CaretMove);
fn move_word(&mut self, toward: Toward, by: CaretMove);
// widgets/text_edit/input_pass.rs: KeyOutcome gains, run in the press loop as `Probe` is, which has the layout
Sideways { arrow: Toward, by: CaretUnit, motion: CaretMove },   // as in a line that runs right; `is_rtl` turns it
enum CaretUnit { Grapheme, Word }
// text/probe/mod.rs
impl TextProbe<'_> { pub(crate) fn is_rtl(&self, pos: TextPos) -> bool; }     // of the hard line at `pos`

// widgets/dock/dock_view.rs, `scan`: one question in place of `in_overlay` and `undecided`
let away = match ui.focus() {
    Some(focus) => !ui.cascade().contains(focus) || overlay(focus) != overlay(dock),
    None => ui.focus_returns_into(dock),
};
// ui/mod.rs, over input/focus.rs
impl Ui { pub(crate) fn focus_returns_into(&self, ancestor: WidgetId) -> bool; }
impl Focus { pub(super) fn returns_into(&self, ancestor: WidgetId, cascade: &Cascade) -> bool; }
// widgets/tabs/tab_carry.rs; `strip` is the one the carried chip was picked from, `None` once it is gone
impl TabCarry { pub(crate) fn cancel(&mut self, ui: &mut Ui, strip: Option<WidgetId>); }
// widgets/tabs/tab_strip.rs: ChipDrag::Dock gains, for the strip whose chip the dock carries
carrying: bool,
// widgets/menu_bar/mod.rs: MenuBarRow gains
focused: Option<WidgetId>,        // the title that held the focus as the last `show` ended
```

### Numbers

```rust
// widgets/bound_num/mod.rs
impl StoreRule {
    /// Where the steps count from: `min`, 0 where an `f64` cannot hold a step from it, the first whole number
    /// inside for a whole target.
    fn grid_anchor(self, step: f64, whole: bool) -> f64;
}
impl BoundNum<'_> {
    /// `from` moved by `offset`, snapped and clamped by `rule` to a value the target holds exactly.
    fn moved(&self, from: Num, offset: f64, rule: StoreRule) -> Num;
    /// The one write, from `restore`: whether the target changed. Drags, travels, typed text and a restore end here;
    /// a travel skips it where `moved` lies against the offset's sign.
    fn store(&mut self, value: Num) -> bool;
}
fn decimal_digits(step: f64) -> Option<usize>;          // `None`: too small to round to

// primitives/color/okhsv/mod.rs: `max_saturation` picks the blue face for every `b < 0`, and `from_color` solves the
// slice of the hue it returns. primitives/color/oklab.rs loses `cbrt`.
```

### Overflow and exact hashes

```rust
// scene/scrollbars_def.rs
/// Content past its view by no more than this fits: a Hug viewport comes back through its padding, and a zoom to fit
/// through its division, a rounding step short.
const FIT_TOLERANCE: f32 = 1.0 / 64.0;
fn overflow_past(content: f32, zoom: f32, view: f32) -> f32;             // 0 where it fits
```

*One fn says what overflows*, for the bars, the thumb's travel and the natural pan band. Values that are not px hash
through `float_hash::hash_eq`; `Sizing` derives one exact `Hash`, and `Gradient::hash_visual` goes.

### Layout

```rust
// layout/placed_child.rs
pub(super) struct PlacedChild<'a> {
    pub(super) layout: &'a LayoutCore,
    pub(super) bounds: &'a BoundsExtras,
    pub(super) measured: Placed,
    /// The axes whose parent scrolls, on which nothing gives way.
    pub(super) rigid: BVec2,
}
impl PlacedChild<'_> {
    /// In place of the free fn `give_way_floor`: zero for a scroll node on an axis neither rigid nor `Fixed`, else the
    /// extent it measured there where it is a scroll node, and `measured.floor` for any other.
    fn give_way_floor(&self, axis: Axis) -> f32;
}
```

### Motion

```rust
// animation/pass_stamp.rs, in place of `widgets/scroll/viewports.rs`'s own `PassStamp`, 16 bytes for the same fact
/// A record pass of a render frame: the frame in the high bits, the pass in the low two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PassStamp(u64);
impl PassStamp {
    pub(crate) const fn new(render_frame_idx: u64, pass_idx: u8) -> Self;
    pub(crate) const fn render_frame_idx(self) -> u64;
}
// ui/mod.rs: the one maker outside tests, for `AnimationClock`, the sweep and `Viewports::note`
impl Ui { pub(crate) const fn pass_stamp(&self) -> PassStamp; }
// animation/animation_map_typed.rs; `AnimationRow::ticked_at` is a `PassStamp`: 8 bytes, as before
pub(crate) struct AnimationClock { pub(crate) dt: f32, pub(crate) stamp: PassStamp }
impl<T: Animatable> TypedStore<PassStamp> for AnimationMapTyped<T> {}     // was `u64`
// ui/memory.rs; `GpuViews` takes the stamp's frame
impl Memory { pub(super) fn sweep(&mut self, removed: &WidgetIdSet, last: PassStamp); }
// ui/mod.rs; `changed_in` is the frame the change was made in
const fn theme_motion(&self, changed_in: u64) -> Motion;

// ui/frame_runtime/mod.rs
const MAX_CARRIED_FRAMES: u8 = 8;
/// Frames in a row that asked for the next with nothing else driving them.
#[derive(Debug, Default)]
struct CarriedRun { frames: u8 }
enum Carry { No, Yes, LoopFound }
impl CarriedRun { fn step(&mut self, asked: bool, comes_anyway: bool) -> Carry; }
```

*A row outlives the frame only if the pass that was shown ticked it.* `pass_idx` is a number because `RecordPass` lives
in `ui`, to the right of `animation`.

### Memory

```rust
// text/cosmic/cache_entry.rs: `rendered` becomes
pub(super) painted: bool,                    // false as filed; set by ShapedBufferCache::paint alone, and never cleared
// in place of `promote`: moves the deadline alone, spread by the key; what a hit does
impl CacheEntry { pub(super) const fn touch(&mut self, key: TextShapeKey, frame: u64); }
// gpu/raster/text_backend/encode/cache/mod.rs
/// `Resumed`: replayed where the row's last use is before the frame before this one, a gap in which its shaped buffer
/// may have been filed anew.
pub(super) enum Replay { Missed, Replayed, Resumed }
// text/glyphs/mod.rs
impl TextGlyphs<'_> { pub(crate) fn keep(&mut self, key: TextShapeKey); }     // paints it, if it is resident

// gpu/atlas/page_list/mod.rs
enum ShelfUse { Empty, Evictable { items: u32 }, Kept }
/// Adjacent shelves that make room together.
struct ShelfRun { page: usize, rows: Range<u16>, items: u32 }
// gpu/resource/shelf_packer/mod.rs
impl ShelfPacker { pub(super) const fn top(&self) -> u16; }      // rows claimed

// gpu/backdrop, gpu/resource
impl Backdrops { pub(crate) fn purge(&mut self); }               // calls BackdropBlur::purge
impl BackdropBlur { pub(super) fn purge(&mut self); }
// as new: the window's peak goes too, or its end would make the texture again for a need that is past
impl<T, E: Extent> DecayingTexture<T, E> { pub(crate) fn purge(&mut self); }
impl StagingTarget { pub(crate) fn purge(&mut self); }
// gpu/raster/raster_pass.rs: in place of `Starvation`
/// The pool's display frame of the last starved raster; one is reported where it is past the frame after this.
starved_at: Option<u64>,
// common/block_arena/mod.rs
#[cfg(debug_assertions)]
free: BitSet,                                 // a bit a granule, grown with `free_links` and emptied by `clear`
```

### Hosts

```rust
// host/winit/mod.rs
enum HostPhase<T: 'static> {
    Bootstrap(Bootstrap<T>),
    Running(Box<WinitRuntime<T>>),
    /// The loop ends with `result`; `runtime` drops after it, its windows closed already.
    Ended { result: Result<(), WinitHostError>, runtime: Option<Box<WinitRuntime<T>>> },
}
// host/winit/platform/session_query.rs, from windows.rs: OnQuery gains
leaving: Cell<bool>,                       // the app agreed to the last query
fn wait_out(&self);                        // until the watch's owner drops it, `timeout` at most, where `leaving`;
                                           // called for a `WM_ENDSESSION` whose wParam is TRUE alone
// host/winit/platform/session_end.rs
/// `Answer`: held already, so nobody is asked again.
enum Step { None, Ask, Answer, Release(OwnedObjectPath) }
struct SessionEnd { last: SessionState, held: Option<OwnedObjectPath> }      // starts at `Running`, nothing held
impl SessionEnd { fn on_state(&mut self, state: SessionState) -> Step; }
/// `owed` takes the monitor whose query the app agreed to; the caller answers it once `follow` was dropped.
pub(super) async fn follow(connection: &Connection, on_quit: &impl Fn(QuitReply),
                           owed: &Cell<Option<OwnedObjectPath>>) -> zbus::Result<()>;
pub(super) async fn answer(connection: &Connection, monitor: &OwnedObjectPath) -> zbus::Result<()>;
// host/winit/platform/linux.rs
struct SystemWatch {
    stop: Arc<Stop>,
    /// Nothing is sent: it disconnects as the watch's thread ends, which an owed answer goes out before.
    ended: Receiver<Infallible>,
}
const OWED_ANSWER_TIMEOUT: Duration = Duration::from_secs(1);     // the drop raises `stop`, then waits on `ended`
// host/winit/system_report.rs
#[derive(Debug)]
pub(crate) enum WatchEvent { Settings(SystemReport), LowMemory, QuitAsked(QuitReply) }
// host/winit/user_event.rs: in place of `System`, `MemoryPressure` and `CloseRequested`, which the watch alone sends
Watch(WatchEvent),
// each platform/*.rs
impl SystemWatch { fn follow(send: impl Fn(WatchEvent) + Clone + Send + Sync + 'static) -> Self; }
// host/winit/user_event.rs: `LoseTask` goes
LoseDevice(WindowToken, Asked<()>),
// gpu/surface/window_surface.rs, in place of `Prepared`
/// Whether the swapchain still holds what the last frame presented.
#[must_use]
pub(crate) enum TargetContents { Held, Gone }
// host/winit/window/applied_levels.rs, host/winit/window/mod.rs
impl AppliedLevels { pub(super) fn ime_area(&self) -> Option<Rect>; }        // physical px, `None` while IME is off
impl Window {
    pub(super) fn on_ime_enabled(&self);                                      // sends the area again, if there is one
    fn place_ime(&self, area: Rect);                                          // the one caller of set_ime_cursor_area
}
// host/winit/platform/macos.rs, and in linux, windows and other `None`, where Alt composes nothing
/// The character of the key press AppKit hands out now, `physical`, under Shift alone. `None` where the event at hand is
/// another, as for one winit queued, or the key has none, as a dead key: `key_down` then takes winit's.
pub(super) fn key_under_shift(physical: &PhysicalKey) -> Option<Key>;
// host/winit/runtime.rs: `WindowSet::wake`, whose deadline `about_to_wait` alone reads
impl<T> WinitRuntime<T> { pub(super) fn wake_due(&self, now: Instant); }
// host/harness/mod.rs
struct WindowLog {
    commands: Vec<WindowCommand>,
    /// The harness's own window was closed and not opened since; kept from call to call, as `commands` is not.
    own_closed: bool,
}
// ui/mod.rs
impl Ui { pub fn request_close(&mut self, token: WindowToken); }              // deferred and ordered as `close_window`
// window/window_commands.rs: WindowCommand gains
/// Ask the window, which closes unless its app keeps it open.
RequestClose(WindowToken),
// window/window_commands.rs: one a token; none beside a close of the token, which stands
impl WindowCommands { pub(crate) fn request_close(&mut self, token: WindowToken); }
// host/winit/window/mod.rs: Window gains
close_asked: bool,                            // set as the commands drain, taken by the close frame it causes
// host/winit/runtime.rs
fn next(&mut self, event_loop: &ActiveEventLoop, now: Instant) -> Result<LoopNext, WinitHostError>;
// Harness gains, from the last frame's report, beside `earliest_repaint_at`
repaint_at: Option<Duration>,
```

*The app and the harness read one list of windows*, the `WindowDirectory`. *The two ends of a run have one order*:
windows close, the log clears, the app drops.

### The planner of the blur, the picker's session, the clipboard

```rust
// gpu/backdrop/backdrop_blur/blur_layout.rs, with LaidJob, JobLayout, BlurNeeds, LevelsExtent
/// What a batch's first pass reads: a capture of the backbuffer, or the target itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LevelZeroFrom { Capture, Target }        // new, in place of `target.is_some()`
#[derive(Debug)]
pub(super) struct BlurLayout { laid: Vec<LaidJob>, scratch: ShelfPacker, traffic: PassTraffic }
impl BlurLayout {
    pub(super) fn within(ceiling: u32, traffic: PassTraffic) -> Self;
    pub(super) fn lay_out(&mut self, jobs: &[BlurJob], batches: impl Iterator<Item = Range<usize>>,
                          zero: LevelZeroFrom) -> BlurNeeds;
    pub(super) fn jobs(&self) -> &[LaidJob];
}
// JobLayout::first_slot stays: the running sum of each job's `levels + 2` parameter slots, a tent a level and the two
// axes of the residual, which `BackdropBlur::write_params` asserts as it pushes them
// widgets/color_picker/picker_state.rs
impl PickerState {
    /// Seeds from `bound`, or resumes a gesture `bound` was put back under, which `Writes::resumed` says.
    pub(super) fn begin(&mut self, bound: &mut RgbaF32, model: ColorModel) -> Writes;
    /// Folds the frame's writes into `bound`; whether the frame commits.
    pub(super) fn finish(&mut self, bound: &mut RgbaF32, writes: Writes) -> bool;
}
// clipboard/clipboard_state.rs
/// What the system clipboard showed when it refused a copy.
#[derive(Debug, PartialEq, Eq)]
enum PrimaryShown { Text(String), Image(ContentHash), Nothing }
pub(super) struct Held { pub(super) content: OwnedContent, primary_then: Option<PrimaryShown> }
```

*`BlurLayout` sees no device*, so its rules are tested with plain numbers.

### Seams of the widgets

```rust
// widget_core/widget/mod.rs
impl Widget {
    /// How often `shortcut` was pressed this frame, repeats included, as granted to this widget's scope.
    /// Read by `AxisKeys::read` for its steps and pages, whose count of `coarse` and of plain presses add up.
    pub(crate) fn presses_of(&mut self, ui: &mut Ui, shortcut: impl Into<Shortcut>) -> u32;
    /// The live presses, for a widget that draws them over a part it paints; `record` then draws none.
    pub(crate) fn take_presses(&mut self) -> Option<WornPresses>;
}
#[must_use]
pub(crate) struct WornPresses(WidgetId);                       // names the `PressList` row, which stays where it is
impl WornPresses { pub(crate) fn draw(self, ui: &mut Ui, corners: Corners); }       // the body of `draw_presses`
// primitives/input/interaction/response.rs: Response gains
by_key: bool,                                                  // private; set by `activate`, read by `press_fraction`
// widgets/toggle_row/mod.rs: ToggleBox gains
pub(crate) disabled: bool,
// ps/src/shot/script.rs
/// Letters, digits, spaces, `-` and `_`, at least one.
struct ShotName(String);
impl ShotName { fn checked(text: &str) -> Option<Self>; }
```

### Public surface

All approved by the owner. New: `Ui::request_close(WindowToken)` with `WindowCommand::RequestClose`,
`EditableLabel::text_align(impl Into<Align>)`, `TextStyleOverrides::{bold, italic}`, `HarnessBuilder::cold()`,
`SwitchTheme::knob_unchecked_disabled: RgbaF32`, `PartialEq` on `WindowCommand`, `WindowConfig` and `InputEvent`,
`Clone` on `WindowCommand`. Gone: `DragValueTheme::placeholder`. The rest is behavior made to match its doc, or a doc
made to match the behavior.

## Ownership graph

One thread owns every frame, and no lock is taken in it. `(new)` marks what the target adds, `(changed)` a type declared
above. A line without a mark is as it stands.

```text
main thread
WinitHost<T>
├─ owns EventLoop<UserEvent<T>>
└─ owns HostDriver<T>                            each `about_to_wait` ends in one LoopNext, a value
   ├─ handle HostHandle<T>
   │  ├─ channel EventLoopProxy → main thread    winit's queue; Repaint held to one a window by WakeLatch
   │  └─ shared Arc<FrameLog { Mutex, Condvar }>
   └─ owns HostPhase<T> = Bootstrap | Running(Box<WinitRuntime<T>>) |
      │                       Ended { result, runtime: Option<Box<WinitRuntime<T>>> } (changed)
      └─ WinitRuntime<T>
         ├─ owns T, the app
         ├─ owns SurfaceManager ─ shared Arc<dyn InstanceDisplay>; owns the wgpu instance and adapter
         ├─ owns HostCore
         │  ├─ owns HostCpu
         │  │  ├─ shared UiResources = Rc<SharedResources>         the other holders: each window's Ui
         │  │  │  ├─ owns TextShaper ─ shared Rc<{ RefCell<ShaperInner>, Cell epoch }>
         │  │  │  │  └─ CosmicMeasure
         │  │  │  │     ├─ owns FontSystem, GlyphRaster; shared FamilyKeys
         │  │  │  │     └─ owns ShapedBufferCache { entries (changed), held, ShapeStore, wheel, pool }
         │  │  │  ├─ owns ImageRegistry ─ shared Rc<RegistryInner> ─ shared Rc<dyn ImageStore>
         │  │  │  ├─ owns IconRegistry ─ shared Rc<RefCell<Inner>>
         │  │  │  ├─ owns EffectRegistry { RefCell<Effects>, Cell }, SharedDevice { 2 Cells }
         │  │  │  ├─ owns AppSettings { 8 Cells }, WindowDirectory { RefCell<Vec<WindowToken>> }
         │  │  │  └─ owns Clipboard ─ shared Rc<RefCell<ClipboardState>>
         │  │  ├─ owns Frontend { Encoder, Composer, RenderBuffer }
         │  │  └─ owns RenderOwners
         │  └─ owns HostDevice
         │     ├─ owns BackendSpec ─ shared Rc<WgpuImageStore>
         │     └─ owns WgpuBackend                               rebuilt whole after a device loss
         │        ├─ owns Gpu { device, queue } ─ shared DeviceHealth(Arc<AtomicBool>)
         │        ├─ owns Atlases { AtlasPool, AtlasTextures, AtlasGroup }
         │        ├─ owns CutoutPlacements, Backdrops ─ owns BackdropBlur ─ owns BlurLayout (new)
         │        │                                              handle AtlasHandle → AtlasPool
         │        ├─ owns TextBackend, IconBackend { RasterPass }
         │        ├─ owns UploadStaging, DisplayFrames, FramePasses, pipelines, WgpuEffectStore, GpuViewTargets
         │        └─ shared Rc<WgpuImageStore { RefCell<Option<AttachedStore>> }>
         ├─ owns RecoveryBackoff, WindowCommands, LoadEpochs
         ├─ owns WindowSet(Vec<Window>)
         │  └─ Window
         │     ├─ shared Arc<WinitWindow>                        the wgpu surface is the other holder
         │     ├─ owns WindowSurface, FramePace, PresentSchedule, Visibility, SystemFacts, AppliedLevels
         │     ├─ owns Translator, RealtimeClock, RemoteEnd
         │     └─ owns WindowFrames
         │        ├─ owns Ui
         │        │  ├─ owns Forest { a Tree a plane, RecordStore ─ shared FamilyKeys, SeenIds }
         │        │  ├─ owns WindowTheme { ThemePair, ThemeTransition } ─ shared Rc<Theme>
         │        │  ├─ owns Memory { StateMap, AnimationMap, GpuViews ─ shared GpuPaintRef }
         │        │  │  └─ StateMap rows: TextEditState { DraftHold (new) }, PickerState, ScrollState { DragAnchor
         │        │  │     (changed) }, PressPoint (new), MenuBarRow (changed), TooltipState, DragValueState
         │        │  ├─ owns Input { Arranged { Layout, Cascade }, Pointer { [Capture; 3] }, Keyboard, Ime,
         │        │  │              Focus, Scopes (changed), Policies, Watches,
         │        │  │              InputQueue (at most 1024 events) }
         │        │  ├─ owns FrameRuntime { asked, followed: Option<FrameCause>, 2 CarriedRun (new),
         │        │  │                  Wakes, RecordBaseline }
         │        │  ├─ owns LayoutReads, OverlayStack, HostSeam ─ shared Waker(Arc<dyn Fn>)
         │        │  └─ shared UiResources
         │        ├─ owns LayoutEngine { LayoutScratch, MeasureCache, TextSystem ─ shared TextShaper }
         │        │         handle TextShapeKey → ShapedBufferCache::held, given up by the row that took it
         │        ├─ owns CascadeEngine, DamageEngine { BackdropWalk, RootOrder, InvertedOverlaps }
         │        ├─ owns BackdropCaptures, DamageBase, OverlayMarks, TargetKey
         │        └─ owns RenderStream { Backbuffer, 2 canvases, CutoutPlan, GpuTimings }
         └─ owns SystemFollow ─ owns SystemWatch ─ the platform threads below

OffscreenHost { HeadlessWindow, HostDevice, HostTime }
Harness { HeadlessWindow, HarnessPaint: Cpu | Gpu { OwnedTarget, HostDevice }, held presses, time, WindowLog (changed) }
└─ HeadlessWindow { HostCpu, WindowFrames, shared Arc<WakeSignal>, WindowCommands, SystemPreferences }

held by the app
└─ ImageHandle ─ shared Rc<ImageToken>; IconSet ─ shared Rc<IconSetToken>; Clipboard; TextShaper;
   Rc<Theme>; Rc<RefCell<dyn GpuPaint>>; Waker; HostHandle; Remote

for one call, borrowed and dropped
└─ BuildCtx, PaintJob, FramePainter, LayoutPass, IntrinsicPass, PlaneWalk, ComposeSession, Widget, Editor,
   InputPass, HarnessSession, the RefusalScope inside `Gpu::refusal_of`

threads
├─ palantir-fonts    owns FontScan; hands its FontSystem back through join, before the first record
├─ palantir-system   Linux: shared Arc<Stop>; the drop waits 1 s at most for an owed answer (new).
│                    Windows: shared Arc<Handoff<u32>>, joined in drop,
│                    channel QueryEvent → itself, from the query window, each reply and the watch
├─ palantir-power    macOS: shared Retained<PowerSaverObserver>, joined in drop
└─ app threads       hold HostHandle, Remote, Waker; each reaches the main thread through EventLoopProxy alone,
                     and an answer comes back over sync_channel(1), with a time limit
```

The target adds no counted pointer, cell shared by two owners, lock or thread.

### Every shared case in shipped code

"Stands" means that no single owner can exist, for the reason given. There is no `Weak`, `RwLock` or `OnceCell` in
shipped code, no cycle of counted pointers, and no lock held across a wake.

#### One thread

| Case | Where | Holders | Verdict and reason |
|---|---|---|---|
| `Rc<SharedResources>` | ui/resources/mod.rs:31 | `HostCpu`, each window's `Ui` | Stands: `Ui` has no lifetime, and lending would put one on every widget signature |
| 8 `Cell`s of `AppSettings` | ui/resources/app_settings.rs:21-37 | inside the above | Stands: any window writes them; `Copy` values, so no borrow to clash |
| 2 `Cell`s of `SharedDevice` | ui/resources/shared_device.rs:10-11 | same | Stands |
| `RefCell<Vec<WindowToken>>` | window/window_directory/mod.rs:14 | same | Stands: each window adds and removes itself; a borrow lasts one call |
| `RefCell<Effects>`, `Cell` epoch | effect/effect_registry.rs:34, :37 | same; lent to the backend by reference | Stands. The app's `reach` runs under a shared borrow, but it is a plain `fn(&U)` with no `Ui`, so it has no route back |
| `Rc<dyn ImageStore>` | image_registry/mod.rs:36; gpu/wgpu_backend/mod.rs:139; host/host_device.rs:38; host/host_core/mod.rs:38 | registry, backend, its spec | Stands: a handle dropped in app code frees its texture, and the spec's share outlives a lost device |
| `RefCell<Option<AttachedStore>>` | gpu/resource/wgpu_image_store.rs:35 | the store | Stands: long borrows span only the render runs, where no app code runs |
| `Rc<RegistryInner>`, `Cell` epoch | image_registry/mod.rs:29, :38 | registry clones, each `ImageToken` | Stands |
| `Rc<ImageToken>` | image_registry/image_handle.rs:18 | app clones | Stands: the last drop frees the texture |
| `Rc<Cell<u32>>` generation | image_registry/image_handle.rs:27; gpu/resource/wgpu_image_store.rs:74 | token, its running stream | Stands: each counts on its own events |
| `Rc<IconSetToken>` | icons/icon_set.rs:21 | app clones | Stands: the last drop releases the slot |
| `Rc<RefCell<Inner>>` icons | icons/icon_registry/mod.rs:17, :75 | registry clones, each token | Stands: a token drops in app code |
| `Rc<IconTable>` | icons/icon_registry/mod.rs:16, :50 | token, slot | Stands by choice: the slot could own it alone, at the price of a registry borrow held while an icon rasterizes |
| `Rc<Shared>` with `RefCell<ShaperInner>`, `Cell` epoch | text/shaper.rs:27-35 | resources, each window's `TextSystem`, text backend, app, a second host | Stands: a public clone. Lease panics: OWN-4 |
| `Rc<RefCell<Table>>` family keys | text/family_keys.rs:31 | measurer, each `RecordStore` | Stands: a recorder mints keys outside the shaper's borrow |
| `Rc<Theme>` | ui/theme_pair.rs:11-12; ui/theme_transition.rs:19, :28-30 | pair, transition, app, a widget during its `show` | Stands: read while `&mut Ui` records, and too large to copy |
| `Rc<RefCell<dyn GpuPaint>>` | gpu/gpu_paint/gpu_paint_ref.rs:11; widgets/gpu_view/mod.rs:65 | app, the view's row | Stands: borrowed after `record` returned |
| `Rc<RefCell<ClipboardState>>` | clipboard/mod.rs:20 | resources, app handles | Stands: a borrow lasts one call |
| `Vec<Option<T>>` rows lent by `with_state` | ui/state/mod.rs | `StateMap` | Not shared: moved out for the body and put back. Re-entry on one `(id, S)` panics with a message that says why, and is documented |
| `TestOnly<Cell<u32>>`, two | renderer/frontend/composer/occlusion_pruner.rs:39, rect_grid/mod.rs:45 | counters | Zero-sized outside tests |
| showcase `Rc<RefCell<Cube>>` | ps/src/pages/gpu_view.rs:81 | state row, `GpuView` | Stands: the shape `GpuView` asks for |

#### Across threads

| Case | Where | Holders | Verdict and reason |
|---|---|---|---|
| `Arc<dyn Fn() + Send + Sync>` | window/waker.rs:14 | host seam, app workers | Stands |
| `Arc<AtomicBool>` `WakeLatch` | host/winit/wake_latch.rs:11 | waker, event in flight | Stands: lowered in every phase, so it cannot stick |
| `Arc<WakeSignal>` | host/wake_signal.rs:13; host/headless_window.rs:40 | headless window, its wakers | Stands |
| `Arc<FrameLog>` | host/winit/frame_log.rs:15; host/winit/handle.rs:23 | handles, remotes, runtime | Stands; cleared before the app drops, also on failure: OWN-1 |
| winit's event queue | host/winit/handle.rs:28 | every handle | Unbounded, and winit offers no bound. Repaints are held to one a window; the rest come at the app's rate |
| `sync_channel(1)`, `Arc<AtomicBool>` given up | host/winit/remote/mod.rs:223-224; host/winit/user_event.rs:98-102 | one ask | Stands: every wait is bounded |
| `sync_channel(1)` first report | host/winit/system_follow.rs:85 | watch, host start | Stands: `try_send`, a wait of at most 100 ms |
| `Mutex<DesktopSettings>`, `Retained` app and observer | host/winit/platform/desktop_watch.rs:35-36, :105 | watch, AppKit | Stand: the lock orders the reports, and a report only sends |
| `Mutex<()>`, `Retained<PowerSaverObserver>` | host/winit/platform/macos.rs:161, :215 | watch, notification center, its thread | Stand: joined on drop |
| raw dispatch source, leaked `Box<OnWarning>` context | host/winit/platform/macos.rs:273, :327-346, :355 | memory watch, libdispatch | Stands: the cancel handler frees the context after the last event |
| `Retained<QuitObserver>` | host/winit/platform/quit_requests.rs:40 | `QuitRequests` | One owner |
| Apple event suspension id | host/winit/platform/quit_requests.rs:118-122 | one reply | One owner: `QuitReply` answers once, in its drop at the latest |
| `Arc<Stop>` | host/winit/platform/linux.rs:106; platform/stop.rs:12 | watch, its thread | Stands: wakes outside the lock |
| `mpsc` of `Infallible` (new) | host/winit/platform/linux.rs | watch, its thread | Holds nothing: it disconnects as the thread ends, and the drop waits for that 1 s at most |
| `Arc<Handoff<u32>>` | host/winit/platform/windows.rs:211; platform/handoff.rs:12 | watch, its thread | Stands |
| `mpsc` of `QueryEvent`, `Cell<u32>` | host/winit/platform/windows.rs:214, :280, :489-493 | watch, window procedure, replies | Stands: unbounded by type, one event an ask in fact; the wait ends on an answer, a stop or 5 s |
| raw `GWLP_USERDATA` | host/winit/platform/windows.rs:339-343, :590 | the hidden window | Stands: the value outlives the window on one stack |
| `Arc<Mutex<Asked>>` | host/winit/platform/session_end.rs:131 | reply, waiting future | Stands: wakes outside the lock |
| `Arc<AtomicBool>` `DeviceHealth` | gpu/device/device_health.rs:11 | each `Gpu`, wgpu's callbacks | Stands |
| `Arc<AtomicU32>` `MapState` | gpu/resource/map_state.rs:23 | buffer, map callback | Stands: tagged by generation |
| `Arc<AtomicBool>` done | gpu/frame/gpu_timings/query_tracer/mod.rs:95 | slot, callback | Stands: a slot is reused only once done |
| `Arc<AtomicU64>` done | gpu/frame/gpu_timings/wall_clock_tracer.rs:21 | slot, callback | Stands; `internals` only |
| `Arc<dyn InstanceDisplay>` | gpu/surface/surface_manager/mod.rs:48 | manager, wgpu instance | Stands: a recovery reopens on it |
| `Arc<WinitWindow>` | host/winit/window/mod.rs:90, :112; host/winit/native.rs:52 | `Window`, wgpu surface | Stands: `retire` asserts the last share |
| `Arc` font bytes | text/font_scope.rs:43; text/cosmic/mod.rs:250 | fontdb | The shape fontdb asks |
| `Arc<ThreadWaker>` | common/executor.rs:14, :27 | `block_on`, its futures | The shape `std::task::Wake` asks |
| showcase `Arc<AtomicU16>` | ps/src/job.rs:15 | worker, page | Stands |

#### Statics

`IdCounter` atomics in primitives/identity/texture_id.rs:23 and primitives/text/text_epoch.rs:15 mint ids unique in the
process. `LazyLock<StockEffects>` in effect/stock/mod.rs:25 is immutable once built. `CLAIMED` in common/tracy.rs:74 is
Tracy's one-frame-mark rule, under its feature. `_dispatch_source_type_memorypressure` in
host/winit/platform/macos.rs:289 is an extern. The showcase's are immutable tables. No `RwLock` or `OnceLock`. `Weak`
and `thread_local` occur in test code alone, `OnceCell` in the benches alone (bench/backends.rs:20).

#### Dynamic dispatch

| Case | Where | Verdict and reason |
|---|---|---|
| `Box<dyn TypedStore<F>>` | common/typed_stores.rs:22 | Stands: the app's state types are an open set |
| `ErasedReach` | effect/effect_registry.rs:115 | Stands: erases the app's uniform type |
| `MainTask`, `QueryTask`, `ReadTask` | host/winit/user_event.rs:21, :81, :84 | Stand: caller closures through one queue |
| `LoseTask` | host/winit/user_event.rs:87 | **Replaced** by `LoseDevice(WindowToken, Asked<()>)`: OWN-2 |
| `Remote::blocked` | host/winit/remote/mod.rs:49 | Stands: a caller's closure, kept off the public type |
| `AppFactory` | host/winit/mod.rs:110 | Stands: called once |
| `QuitReply` | host/winit/quit_answer.rs:17 | Stands: one shape a platform, called once |
| Objective-C ivars' closures, `OnWarning`, `OnQuery::on_quit` | host/winit/platform | Stand: read through a class or a raw pointer that cannot be generic |
| `&dyn` parameters: render steps, `Gpu::wait_until`, `ErrorChain` | gpu, common | Stand: borrowed for one call |

## Call graph

Each entry point the target touches, through the target's functions. `◄` marks a call that is new or changed. `[I/O]`
marks device or system work.

```text
A key press                                                                   input/mod.rs
Input::on_input(InputEvent, ..) -> InputDelta
├─ InputQueue::admits(&event): Home and End move the focus too ◄
└─ on_key_down
   ├─ Scopes::space_acts() -> bool ◄
   └─ InputQueue::note_key(&mut self, KeyPress, KeyRole) ◄

One frame                                                                     ui/window_frames/mod.rs
WindowFrames::frame(FrameStamp, &mut impl App) -> RecordedFrame
├─ record_pass (pass_idx)
│  ├─ Focus::begin_pass → Focus::read
│  ├─ App::record(token, &mut Ui)
│  │  ├─ TextEdit::show → Input::holds_keys(id) -> bool ◄
│  │  │  └─ InputPass::run → TextProbe::is_rtl(pos) -> bool ◄ → Editor::move_grapheme(Toward, CaretMove) ◄
│  │  ├─ Slider | ValueArea → press_point::pointed(ui, &Response, band) -> Option<Vec2> ◄
│  │  │  └─ BoundNum::commit_drag | commit_travel → BoundNum::moved(from, offset, StoreRule) -> Num ◄
│  │  ├─ Scroll::show → ScrollState::apply_thumb_drag(.., arranged_scale) ◄
│  │  │  └─ ScrollbarsDef::shows | thumb | bounds → overflow_past(content, zoom, view) -> f32 ◄
│  │  ├─ OverlayScope::claim → Scopes::reclaim(owner) ◄
│  │  ├─ DockView::scan → Ui::focus_returns_into(dock) -> bool ◄
│  │  ├─ ColorPicker → PickerState::begin(bound, model) -> Writes ◄ … finish(bound, Writes) -> bool ◄
│  │  └─ Ui::animate → AnimationMap::animate(.., AnimationClock { dt, PassStamp }) ◄
│  └─ Ui::set_scheme_theme(..) → theme_motion(changed_in) -> Motion ◄
├─ LayoutEngine::run → PlacedChild::arrange, with `rigid` on the axes a scroll pans ◄
├─ CascadeEngine::run → a FocusRow for each focusable node ◄
├─ FrameRuntime::carry_relayout | carry_hover → CarriedRun::step(asked, comes_anyway) -> Carry ◄
├─ Memory::sweep → AnimationMap::sweep(last PassStamp) ◄, StateMap: the smaller side ◄
├─ Input::settle(&mut self) -> bool, also where the pointer was restated under a reader ◄
└─ DamageEngine::compute
   └─ PlaneWalk → RowMatcher -> ChangedLeg { rows_shifted } → BackdropWalk::drop_held(owner) ◄

Encode, compose, submit                                                       renderer/, gpu/
Composer → TemplateShape::triangle(&PlacedTriangle) -> TemplateShape ◄
WgpuBackend::submit                                                           [I/O: GPU]
├─ TextEncoder::encode_batch → EncodedCache::emit_cached(..) -> Replay ◄
│  └─ Resumed → TextGlyphs::keep(TextShapeKey) → ShapedBufferCache::paint ◄
├─ RasterPass → AtlasPool::allocate -> Result<AtlasHandle, AtlasError> → PageList::evict_shelf → ShelfRun ◄
└─ Backdrops → BackdropBlur::prepare(.., Option<&TargetSource>) → BlurLayout::lay_out(..) -> BlurNeeds ◄
WgpuBackend::purge_atlases → AtlasPool::purge, Backdrops::purge → BackdropBlur::purge ◄

The windowed host                                                             host/winit/
HostDriver::window_event | user_event
├─ WinitRuntime::draw(slot, FrameTurn) -> Result<(), WinitHostError>
│  └─ Window::frame → WindowSurface::prepare(&Gpu) -> TargetContents ◄        [I/O: GPU]
│     └─ Gone → WindowFrames::invalidate_target_contents ◄
├─ Err → HostDriver::fail(WinitHostError): close_all_windows, HostPhase::Ended { result, runtime } ◄
└─ WinitRuntime::wake_due(&self, Instant) ◄                                   [I/O: a redraw ask a window due]
WinitRuntime::next(..) -> Result<LoopNext, WinitHostError> ◄
├─ drain_window_requests: WindowCommand::RequestClose → Window::close_asked ◄
└─ each window asked → draw(slot, FrameTurn::Close) → LoopNext::Again, whose turn applies what those frames asked ◄
Translator, on a key press → platform::key_under_shift(&PhysicalKey) -> Option<Key> ◄ → input::key_down      [I/O]
Window::on_ime_enabled(&self) ◄ → AppliedLevels::ime_area() -> Option<Rect> → Window::place_ime(Rect) ◄   [I/O]
WinitHost::run(self) -> Result<(), WinitHostError>
└─ run_app → FrameLog::clear → take `result` → drop the runtime: T first, SystemFollow last ◄

The end of the session                                                        host/winit/platform/
SystemWatch::follow(send: impl Fn(WatchEvent)) ◄ → UserEvent::Watch(WatchEvent) ◄ → HostDriver::user_event
├─ Windows: WM_QUERYENDSESSION → OnQuery::agrees() -> bool; WM_ENDSESSION → OnQuery::wait_out() ◄      [I/O]
└─ Linux: StateChanged → SessionEnd::on_state(SessionState) -> Step ◄
   └─ Ask → the app's answer; Quits: `QueryEndResponse` when the watch drops ◄                         [I/O: bus]

A harness                                                                     host/harness/
Harness::frame(..) → WindowLog::file(&WindowDirectory, WindowCommand) ◄
HarnessSession::space_press → Harness::run_frame while repaint_at <= next_run ◄
```

Entry points that keep their calls: open and close a window, a screenshot, a recovery, `run_on_main`, `Remote`.

## Module layout

| file | holds | batch |
|---|---|---|
| `cascade/rows/focus_row.rs` | `FocusRow`, from `tab_stop_row.rs` | 3 |
| `widgets/press_point.rs` | `PressPoint`, `pointed` | 5 |
| `animation/pass_stamp.rs` | `PassStamp`, for the animations and `Viewports` | 12 |
| `host/winit/platform/session_query.rs` | `OnQuery`, `QueryEvent`, `QUERY_TIMEOUT`, from `windows.rs` | 3 |
| `host/winit/platform/low_memory.rs` | `LowMemory`, `OwnedHandle`, `Woke`, from `windows.rs` | 3 |
| `gpu/backdrop/backdrop_blur/blur_layout.rs` | `BlurLayout`, `LaidJob`, `JobLayout`, `BlurNeeds`, `LevelsExtent` | 16 |
| `widgets/color_picker/picker_state.rs` | `PickerState`, `Writes` | 16 |

Gone: `GrownTriangle`, `Starvation`, `Prepared`, `LoseTask`, `ShelfAt`, `oklab::cbrt`, `give_way_floor` as a free fn,
the `PassStamp` of `widgets/scroll/viewports.rs`, `UserEvent::{System, MemoryPressure, CloseRequested}`,
`window_commands::test_internals::Seen`.

No module's rank moves, and no edge joins two top-level modules that had none: `animation` takes a pass as a number, as
`ui` stands to its right, and `BlurLayout` uses `gpu::resource` alone. `internals/module_order.rs` holds the order.
Every cycle below the top level sits inside one concept, a parent and its children, and stays.

## Decisions

### Taken

- **A capture is dropped where its row's index moved.** Refused: a key by content, as two panes alike on one canvas
  share it; the widget's own id, as one canvas draws many.
- **A triangle keeps its corners and its radius apart**, as the template rounds a sharp polygon. Refused: an early
  return where the radius reaches the inradius, which leaves the loss of precision just under it (**seen**: 0.006 px at
  9.999).
- **A field takes the keys of a pass only if it held the focus when the pass opened**, the rule `Scopes` states for
  every other key. Refused: clearing the presses when the focus moves, which takes them from the scopes that come after.
- **Letters behind a Space that activates wait a frame**, where the scope that takes Space takes no text. Refused: every
  Space, which costs a typist a frame a word.
- **Tab goes on from where the focus stands**, a stop or not, as HTML's [sequential focus navigation starting
  point](https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation-starting-point) does.
- **Escape hides a tooltip and is taken from nobody.** WCAG asks for a way out "without moving pointer hover or keyboard
  focus" ([1.4.13](https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html)). Refused: a scope for
  the tooltip, which would keep the key from the dialog under it.
- **A press keeps its last point in a row of its own.** Refused: one row with `PressStart<T>`, whose type parameter the
  point does not have, so a reader could not name the row; `Response::pointer_local` that answers off the
  surface, which changes a public doc and every other reader.
- **A number is written in one place**, after a fn that says what it would be. Refused: a store for each kind of number
  and one more for a restore, five routes to one write.
- **An arrow never moves a value the wrong way**, as HTML returns where a step would
  ([steps](https://html.spec.whatwg.org/multipage/input.html#dom-input-stepup)).
- **Content past its view by 1/64 px or less fits.** An f32 step is 0.0078 at 100,000 px, and what a person can scroll
  is a px. Refused: the crate's 1e-4, which an f32 step passes at 8192 px.
- **An animation row is stamped with its pass**, by the stamp the scrolls already need, so one type says what a pass is.
  Refused: removing the row at a snap, a second route to what the sweep does; a stamp for each of the two.
- **`Fixed` and `Hug` keep what they measured on an axis their parent scrolls**, as the content's extent is that
  measure.
- **A wrap stack packs against its longest child where that passes the offer**, so measure and arrange see one length.
- **The session's end waits for the app.** Windows may end the process once every app has answered `WM_ENDSESSION`, "any
  time after" ([docs](https://learn.microsoft.com/windows/win32/shutdown/wm-endsession)), and asks an app to answer the
  query at once and clean up in that message
  ([docs](https://learn.microsoft.com/windows/win32/shutdown/wm-queryendsession)). The portal's GTK backend waits a
  second for each answer ([inhibit.c](https://github.com/flatpak/xdg-desktop-portal-gtk/blob/main/src/inhibit.c)), and
  then systemd may stop the app within 60 ms ([bug 2090663](https://bugzilla.mozilla.org/show_bug.cgi?id=2090663)).
  Refused: answering the Windows query itself after the teardown, against that page.
- **A redraw is asked for at the end of each event**, as Windows runs a loop of its own inside one. winit joins repeated
  asks. Refused: a timer of the host's own, for one deadline with no event before it.
- **The IME's area is sent again on `Ime::Enabled`**, as winit's doc of that event asks.
- **An atlas makes room from adjacent shelves, fewest items first.** In a model of the packer under a zoom, the peak
  fell from 12 and 16 MiB to 8, with no page opened past the budget. Refused: compaction, which moves live items in one
  frame.
- **A memory warning frees every texture a next frame can make again**, the blur's too.
- **One event of the watch goes through the loop whole.** Refused: a variant of `UserEvent` for each case, a second list
  of the same three to keep in step.
- **The blur's plan counts its parameter slots**, a sum over plans that needs no device. Refused: a second vector beside
  the jobs, written by the device part, which must keep the same order.
- **`libm`'s cube root is the only one.** It gives the same bits as the one written here for every `f32` that is a
  number (**seen**), in two thirds of the time. Refused: two routes to one result.
- **The third face of the Okhsv gamut lies where `b > 0`**, which the fit's own conditions leave to rounding at blue's
  hue. Refused: a tolerance on either condition, which moves the edge for colors that are right.
- **The blur's plan is a type with no device in it.** Refused: a split of the passes as well, which share the textures
  and the parameters.
- **A buffered field follows its value again once the value moves after Enter** (TED-3). A refused commit stays on
  screen until then, a blur or Escape. Refused: following at the commit, as a controlled input does, which flashes the
  old value for a frame in an app that applies a commit a frame later; the draft held until the blur, which writes over
  a value changed from elsewhere (**seen**: "z" became "xya").
- **Left and Right go by the direction of the line** (TED-4), as cosmic-text's own editor does (`Motion::Left` in its
  `buffer.rs`) and Qt's default logical style, which has a visual one beside it
  ([`cursorMoveStyle`](https://doc.qt.io/qt-6/qlineedit.html#cursorMoveStyle-prop)). Price: inside a line of both
  directions the caret may step against the arrow. Refused: the glyphs as drawn, for which the caret keeps a side at
  each change of direction and a selection can jump.
- **`Fixed` is exact on a scroll node too** (LAY-2), as the crate's sizing doc says of it: "an exact extent, allowed to
  exceed the parent". A field that may shrink is `Fill` with a maximum. Refused: a scroll node that gives way whatever
  its sizing, as a flex item does in CSS, which gives `Fixed` two meanings.
- **Home and End check the first and last radio option** (VAL-10), as an arrow checks the one it lands on, and as they
  move every other arrow group of the crate. The APG's [radio group](https://www.w3.org/WAI/ARIA/apg/patterns/radio/)
  names neither. Refused: the focus alone, as
  [Radix](https://github.com/radix-ui/primitives/blob/main/packages/react/radio-group/src/radio-group.tsx) moves it,
  two kinds of key in one group; both keys left to the page, which takes a public key class for the arrows alone.
- **Every repeat of an axis key counts, also those that share a frame** (WGC-4), so a held key goes at the system's rate
  on a slow frame too, as egui sums its presses
  ([`slider_core.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/widgets/slider_core.rs)). Price: after a
  stall a value jumps by the repeats that queued. Refused: one step a frame, which also loses the second of two taps.
- **A widget with no click sense takes no activation key** (WGC-3), so the key and the pointer agree and an enclosing
  scope reads the key; it may stay a Tab stop. Refused: a doc that says the key clicks where the pointer does not.
- **A swatch draws its press effect over its color, a toggle over its whole row** (WGC-2), the row being what a click
  hits, as Compose shows an indication "when modified element is pressed"
  ([`Toggleable.kt`](https://github.com/androidx/androidx/blob/androidx-main/compose/foundation/foundation/src/commonMain/kotlin/androidx/compose/foundation/selection/Toggleable.kt)).
  Refused: the toggle's box, as Material Web's checkbox has its ripple, where a press on the label has no point in it;
  no effect on either, which a theme cannot change.
- **An animated section opens toward the height it had when it closed** (SCR-4), and drops at the end where its body
  shrank meanwhile; the stock theme does not animate it. Refused, until animated sections matter: a share of the height
  taken by layout, as Flutter's
  [`Expansible`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/expansible.dart)
  does, which is exact and puts a factor into the layout tree.
- **An Option chord reads the key under the Shift that is held** (WIN-3), so `Alt+Shift+?` is one chord on every
  system. AppKit gives it: `charactersIgnoringModifiers` is the characters "as if no modifier key (except for Shift)
  applies" ([docs](https://developer.apple.com/documentation/appkit/nsevent/charactersignoringmodifiers)), which winit
  reads itself under Cmd and Control. Refused: winit's `key_without_modifiers`, which leaves Shift out as well, with the
  limit stated in the docs: one chord with two meanings.
- **`Ui::request_close(token)` closes a window as its title bar does** (SHW-2): the app may keep it open, and a Quit
  chord asks each window. egui has the pair as `Close` and `CancelClose`
  ([`ViewportCommand`](https://docs.rs/egui/latest/egui/viewport/enum.ViewportCommand.html)). Refused: a
  `request_quit`, which serves no "Close window" command; nothing, with which each app merges the two routes by hand and
  one that forgets loses work.
- **No `Ui::with_singleton_or_insert_with` until an app needs it** (SHW-5): six rows of the showcase would use it, and
  an app can name an id or hold an `Option`.
- **Every PUBLIC item of the plan goes ahead**, by the owner's word: each is a doc made true, behavior made to match its
  doc, a panic where a sibling panics, or an addition under [Public surface](#public-surface).

### Looked at and refused

- **One bound for ten shape kinds in `compute_paint_rect`** (STR-2). The nesting repeats, but the match stays as long,
  the text arm stays outside, and the fn takes 9.3% of a scrolling frame. No wrong result is known.
- **A slot as the one owner of an icon table** (OWN-3): a pointer fewer, for a registry borrow held while an icon
  rasterizes.
- **A picker that turns gray on a switch to HSV**: a pure blue gives a hue of 240 and full saturation (**seen**).
- **The memory watch of macOS in a file of its own**: it is short and has one caller.

### Right as it is, protect from a wrong fix

- `compute_paint_rect` passes text through unclipped, and the pad comes before the clip (STR-5 corrects the comment).
- The blue face of the Okhsv gamut jumps between two adjacent hues, 0.7334778 and 0.73347783: the gamut does.
- `Capture::travel_to` leaves a latched drag's origin alone; the reader starts again (DFA-1).
- The shape's inradius counts its arcs; the values 30 and 22 of ENC-1 hold (**seen**).
- `OverlayScope` claims before its body, so a close inside the body stands (OVL-4 depends on it).
- A shaped buffer that is only measured has no claim to stay: a drag keeps it alive by its own hits.

# Part 2: Plan

The most harmful first, each batch after the ones it needs. A batch leaves the gate green, and its tests are written
first and must fail on the old code. Whoever addresses an item deletes it. A type whose size
`internals/hot_struct_sizes.rs` pins changes there in the same batch. A **PUBLIC** item also runs `cargo surface`; one
that changes pixels runs `cargo visual`. When a batch lands, each of its decisions moves to the `AGENTS.md` or the doc
comment of the system it governs.

| batch | needs |
|---|---|
| 1 Backdrops under a change | nothing |
| 2 Triangles and the shape template | nothing |
| 3 Moves, no behavior change | nothing |
| 4 Keys, focus and what a key may join | 3 |
| 5 Number stores and value gestures | nothing |
| 6 Editors | 4 |
| 7 Scroll | nothing |
| 8 Overlays | 4 |
| 9 Dock and tabs | 4 |
| 10 Layout | nothing |
| 11 Values that are not px, hashed exactly | nothing |
| 12 Motion | nothing |
| 13 Text, the atlases and the blur's memory | nothing |
| 14 Hosts, windows and the device | 3 |
| 15 Looks, icons, clipboard and the public surface | 5, 6 |
| 16 Structure and the cost of a burst | 5, 6, 12, 13 |
| 17 Tests and benches | 2, 13 |
| 18 Showcase | 14 |
| 19 On another system, or measured first | 14 |

## Batch 1: Backdrops under a change

Files: `damage/{engine, row_matcher, backdrop_walk}.rs`, `renderer/backdrop_captures/mod.rs`,
`cascade/blur_plan/mod.rs`, `primitives/identity/backdrop_keys.rs`, `internals/{oracle, oracle_scene}.rs`,
`damage/tests/backdrops.rs`, `renderer/backdrop_captures/tests.rs`.

- [ ] **DMG-4** `internals/oracle.rs:62` (`check_damage`), `internals/oracle_scene.rs:424`: written first. The damage
  oracle compares paint rows, and a capture kept past its truth changes no row, so DMG-1 and DMG-2 pass it. Target: for
  each backdrop, the ordered list of `(truth, visible rect)` of the rows that paint before it and touch its footprint;
  one whose list differs from the last frame's, matched by key *and* by its own row's truth, or that has no such match,
  must be in `dirty_backdrops()` or the frame `Full`; a dirty backdrop below it that touches its footprint counts as a
  difference. `oracle_scene` gains a knob that puts two glass shapes and a plain row after a child on one node, and
  inserts a leading row. Test: it fails on the scenes of DMG-1 and DMG-2 before their fixes; every existing `Rig` test
  passes, as the check is one-sided.
- [ ] **DMG-1** `damage/backdrop_walk.rs:215`, `damage/row_matcher.rs:287`, `renderer/backdrop_captures/mod.rs:155`: a
  `BackdropKey` is a row index, so a backdrop whose row shifts onto another's key counts as held and is painted from the
  other's capture. Target: `ChangedLeg::rows_shifted`, true for any pair with `prev_row != cur_row`: the exact ones
  `claim_exact` finds and the moves `emit_moves_and_adds` finds by hash, which `matched_pos` does not hold; false on the
  fast path of equal rows. `on_paints_changed` calls `BackdropWalk::drop_held(owner)` on it, which does nothing while
  the walk is off and else calls `BackdropKeys::drop_owner`. Correct both module docs, which say it cannot happen
  (`backdrop_walk.rs:12`, `backdrop_captures/mod.rs:21`). Test, in `damage/tests/backdrops.rs`: one canvas, σ 4, 200 x
  200, frame A `[glass (40,40,40,40), square (50,50,10,10), glass (30,30,60,60)]` twice, then frame B `[(0,0,4,4),
  (6,0,4,4), glass (40,40,40,40)]`: `(owner, 2)` is dirty and its rect is damage (**seen**: no backdrop dirty). `[SMALL,
  BIG]` to `[far, SMALL, BIG]`: 1 and 2 both dirty (**seen**: 2 alone). With `HarnessDepth::Compose`, the backdrop row
  of frame B is not `Held`.
- [ ] **DMG-2** `damage/backdrop_walk.rs:212`: the walk filters the backdrops below the current one by `mark.pos < pos`,
  but positions tie after a child (`cascade/plane_cascade.rs:149`), so a stale one does not stale the one over it.
  Target: `walked` holds rect indices alone and needs no position, as the walk is in paint order already; the raw marks
  keep theirs. Drop "read at their own positions" from the doc. Test: a square (25,25,5,5) recolored under a canvas
  `[child, G1 (40,40,40,40), G2 (70,70,30,30)]`, σ 4: both dirty (**seen**: G1 alone). `[child, G1]` with the next
  sibling canvas `[G2]`: both dirty (**seen**: G1 alone).
- [ ] **DMG-3** `cascade/blur_plan/mod.rs:166` (`BlurPlan::region`): the footprint of a backdrop past the right or
  bottom edge is empty after the clamp, and snapping to the lattice makes it one texel wide where the surface is no
  multiple of the lattice. Nine such panes make every partial frame `Overflow`. Target: `None` first where
  `footprint.is_paint_empty()`. Test: `BlurPlan::new(10.0).region(URect::new(401, 20, 0, 80), UVec2::new(401, 300))` is
  `None`; `decide` on 401 x 300 with nine σ 10 backdrops at x 500 settles as `Fits`, every ticket `None`.
- [ ] **BRS-4** `renderer/backdrop_captures/mod.rs:62` (`Held::serves`), `cascade/blur_plan/mod.rs:24, 146`: the docs
  promise the same values "bit for bit", but the copy takes the footprint and `serves` compares regions snapped out to
  the lattice. Up to a lattice cell of the reach may be uncopied, and those px weigh under 1e-8. Target: say so.

## Batch 2: Triangles and the shape template

Files: `shape/geometry/triangle_geometry/mod.rs`, `renderer/frontend/composer/{template_shape, occlusion_pruner}.rs`,
`primitives/wgsl/shape_template.wgsl`, `gpu/pipeline/shape_template/tests.rs`, `renderer/render_buffer/{shape_header,
quad_draw_row, paint_tier, image_draw_row}.rs`, `renderer/frontend/{payload/draw_closed_payload/closed_image,
paint_sink/mod, encoder/plane_ctx}.rs`, `ps/tests/visual/fixtures/shapes.rs`. CMP-1 and PIP-1 change pixels: run
`cargo visual`.

- [ ] **CMP-1** `renderer/frontend/composer/template_shape.rs:185` (`GrownTriangle::of`): a triangle whose radius
  reaches its inradius draws nothing. The radius is clamped to the inradius, the three inset centers fall on one point,
  and growing the polygon back divides 0 by 0. The doc of `Shape::triangle`'s `radius` promises the incircle. Target:
  `PlacedTriangle` keeps the sharp corners and is built checked; `GrownTriangle` goes; `TemplateShape::triangle` maps
  the corners to physical px, orders them clockwise and scales the inradius. `bbox()` keeps today's value: the bounds of
  the corners moved toward the incenter by `radius / inradius`, grown by `radius`. The 16 test sites that build the
  struct by hand (`encoder/tests/fit.rs`, `composer/tests/{backdrops, scaling}.rs`, `closed_fill/tests.rs`,
  `shape_form.rs`, `closed_geometry.rs`, `shape/tests/mod.rs`) give the inset centers, so each is derived again as sharp
  corners for the constructor. Test: (0,0), (30,0), (0,40) at radius 25, scale 1: rect (0,0,20,20), points
  (0,0), (30,0), (0,40), (0,40), radii 10, 10, 10, 0, inradius 10 (**seen**: points and inradius NaN); the same at
  radius 10; at 9.999 the points are within 1e-3 of the corners (**seen**: 0.006 off). In `template_sweep`, a triangle
  past its inradius, and its incenter pixel painted (**seen**: 0 from radius 10 on, 255 at 9).
- [ ] **PIP-1** `primitives/wgsl/shape_template.wgsl:102` (`palantir_arc_meets`): the band folds back at a sharp corner
  between two arcs that each pass half a side, so a thick translucent border blends up to three times. The test for "arc
  `i` runs past the edge at `j`" takes `j`'s deep point at `depth` from the side, though the arc of `j`'s other neighbor
  has moved it in. Target: with `o = (i + 2) % 4`, `R = r_o - depth`, `past = r_o + depth - distance(o, j)` and
  `sagitta = R - sqrt(max(R² - past², 0))` where `r_o > depth && past > 0`, else 0, compare
  `r + depth + sagitta > distance(i, j)`. `palantir_corner_deep` is right as it stands. Test, visual: 80 x 56 with
  corners (56, 0, 56, 0) and a border of 20 in white at alpha 0.25 over black: pixel (70, 7) reads as the one-quad form
  does (**seen**: 200 for 137, and 62 pixels apart). Add (56, 40) with corners (40, 0, 40, 0) to `past_half()` and a row
  of border 14 to the thick-border test, on a canvas of 6 x 5 cells. Unit, in `shape_template/tests.rs`: for that box at
  depth 14.5 `palantir_corner_deep` of corner 1 is (36.84, 14.70), as is `palantir_inner_point` of corner 0 at its last
  step.
- [ ] **ENC-1** `renderer/render_buffer/shape_header.rs:155`: the rows of `box_inradius`'s table that an arc decides are
  both 56 x 56, so swapped sides or a skipped corner pass. Target: rows 68 x 64 with a radius of 50 at each corner in
  turn, and 64 x 68 at the top left: 30, as 18 + 14 - 50 + √(2 · 32 · 36) = 30; 52 x 48 with (40, 0, 24, 0) and its
  mirror: 22, as (40 + 24 - 20) / 2 (**seen**: these values hold). In `a_quad_holds_its_shape_by_its_key`, 68 x 64 with
  a radius of 50 holds at inradius 30 and not at 32.
- [ ] **CMP-2** `renderer/frontend/composer/occlusion_pruner.rs:83`: "Shadows blur past the stored rect; never drop" is
  false, as `TemplateShape::drop_shadow` stores the rect with its halo. Target: test a shadow as any other quad. Test:
  source (20,20,60,60), σ 4, stored (4,4,92,92): under an opaque (0,0,100,100) 1 quad is left, under (10,10,80,80) 2;
  the oracle in `draw_order.rs` passes.
- [ ] **ENC-2** `renderer/render_buffer/paint_tier.rs:39`: the compile-time check of `PaintTier::ALL` compares with
  `<=`, so a tier listed twice passes. Target: assert `ALL[i] as usize == i` for each `i`.
- [ ] **ENC-5** `renderer/frontend/encoder/plane_ctx.rs:700` (`paint_ring`): a constant transparent fill goes through
  the gradient resolver. Target: `BrushSource::Solid(RgbaF16::TRANSPARENT)`, and `&self`.
- [ ] **ENC-3, ENC-4** docs. `closed_image.rs:18` and `image_draw_row.rs:23, 33` say only `Cover` crops the UV: "the
  part of the texture it shows, or its repeats where tiled", and name `CLAMP_TO_UV` in both `flags` docs. The noop
  policy of `paint_sink/mod.rs` says callers do not pre-check: add that the encoder skips a shape its animation has
  faded out, as an optimization of tier 2's kind.

## Batch 3: Moves, no behavior change

Names, paths, imports and visibility alone; moved code stays verbatim.

- [ ] `cascade/rows/tab_stop_row.rs` to `focus_row.rs`, `TabStopRow` to `FocusRow`: batch 4 gives a row to every
  focusable node.
- [ ] **STR-6** `host/winit/platform/windows.rs:487, 615`: `OnQuery`, `QueryEvent` and `QUERY_TIMEOUT` to
  `platform/session_query.rs`, `LowMemory`, `OwnedHandle` and `Woke` to `platform/low_memory.rs`, with their tests, as
  the two other systems have them in files of their own.
- [ ] **DUP-6** `LOOK_SLOT` (`widget_core/widget/mod.rs:109`), `timing_features` (`gpu/bench_gpu.rs:53`), `slide_origin`
  and `TYPE_STEP` (`ps/examples/reel/`), `DEFAULT_OUT` (`ps/src/shot/mod.rs:24`) are used in one file: they lose
  `pub(crate)`.

## Batch 4: Keys, focus and what a key may join

Files: `input/{mod, focus, input_queue/mod}.rs`, `input/tests/tab.rs`, `cascade/{mod, engine}.rs`,
`cascade/rows/focus_row.rs`, `widget_core/widget/mod.rs`, `ui/window_frames/mod.rs`, `driver/play.rs`,
`widgets/{editable_label, drag_value, text_edit}`.

- [ ] **INP-1** `input/input_queue/mod.rs:83` (`moves_focus`): Home and End move the focus of an arrow group as the
  frame starts, and the queue lets them join keys typed before them, so Space then Home in one frame activates the first
  row instead of the focused one. Target: add both to `moves_focus` and its doc. Test: the arrow case of `tab.rs:685` as
  a table over two buttons in an `Axis::Y` group: `a`, Space, ArrowDown gives clicks `[1, 0]`; `b`, Home `[0, 1]`
  (**seen**: `[1, 0]`); `a`, End `[1, 0]` (**seen**: `[0, 1]`). In `input_queue/tests.rs` the Home row becomes
  `[true, false]`, End beside it, and "moves no focus" takes PageDown.
- [ ] **WGC-7** `widgets/text_edit/mod.rs:417, 508` (`takes_keys = ui.focus() == Some(id)`): a pass routes keys by the
  focus it started with (`Scopes`), but a field reads the live focus and then the raw presses. A button whose click
  focuses a field recorded after it hands the field the key that clicked it: Enter submits the field at once, or puts a
  line break in a multi-line one, and Space types a space. A field recorded before the button is right. Target:
  `Input::holds_keys(id)`, true where `id` holds the focus now and held it as the pass opened (`Focus::read`), in place
  of both reads, and of the one at `widgets/drag_value/mod.rs:303`, where a chip that an app key focuses opens its
  editor with that key's character. Test: an app that focuses a drag value recorded after it as `5` is pressed: the
  value stays a chip; a button that focuses a field holding "x", the field after it and before it, single-line and
  multi-line, by Space and by Enter: the text stays "x" and nothing is committed (**seen**, field after: " x", a commit,
  "\nx"). With this change tried on a copy, all of these hold and the crate's unit tests pass.
- [ ] **WGC-1**, with WGC-7. `input/input_queue/mod.rs` (`note_key`), `input/mod.rs:863` (`on_key_down`): a Space that
  activates counts as typed text, so two strikes in one frame are one click, and letters behind it are read by the old
  focus. Target: where `Scopes::space_acts()`, the press is noted as `KeyRole::Commands` and later presses wait a frame;
  a text field takes both, so typing words costs no frame. Test: a focused checkbox at `false`, Space twice before a
  frame, then the owed frames: `false` after two changes (**seen**: `true` after one). A button whose click focuses an
  empty field, Space then "abc" before a frame: "abc". Queue level: under a scope that takes `SPACE` alone two Spaces
  admit `[true, false]`, under a text field `[true, true]`.
- [ ] **TED-1, VAL-4** the openers and submits of an editor read a repeat as a press. A held Enter commits an
  `EditableLabel`, opens it again on the next repeat, and so on. Target: the openers (`editable_label/mod.rs:189`,
  `drag_value/mod.rs:329`) ask `Ui::class_struck_as(id, KeyClass::Enter)`, and `text_edit/input_pass.rs:171` takes a
  repeated Enter in a single-line field and does nothing. **PUBLIC** (behavior). Test: a label edited, Enter down, three
  repeats a frame each: closed on every frame and one commit (**seen**: closed, open, closed, open; two commits). A
  `DragValue` opened by Enter stays open under repeats (**seen**: open, closed, open, closed).
- [ ] **SCN-1** `cascade/mod.rs:296` (`next_tab_stop`), `cascade/engine.rs:131`: Tab from a focused control that is no
  Tab stop goes to the first stop of the window, as only stops have a row. An unchecked radio option left by a press
  that slid off is one. Target: a `FocusRow` for each focusable node, with `stop`, in `Cascade::focus_rows`; the search
  for the current one reads all rows, the step only those with `stop`; `input/mod.rs:878` asks `has_tab_stop`, so Tab
  over focusable nodes with no stop wakes no frame. **PUBLIC** (behavior of `Configure::tab_stop`; one sentence in its
  doc: Tab goes on from where the control stands). Test: in `tab_walks_the_stops_of_its_domain_in_order`, from `no-stop`
  Tab gives `d` and Shift+Tab `c`; `a`, `b`, `aside` (no stop), `c`: Tab from `aside` gives `c` (**seen**: `a`).
- [ ] **INP-2** `ui/window_frames/mod.rs:543`, `input/mod.rs:960` (`settle`): a scale change restates the pointer's
  position after the record read it, and no frame is asked, so a drag ghost stays off the pointer until it moves.
  Target: `Input::pointer_read`, the position the pass read, set where `hover_read` is (`input/mod.rs:152`); `settle`
  also answers true where it differs and a `PointerWake::MOVE` watch stands or a button is held. Test: a block painted
  at `ui.pointer_pos()`, pointer at (100,100), scale 1 to 1.25: a repaint is asked, the next record reads (80,80), the
  one after asks for none (**seen**: none asked). With no reader and no press the scale's frame asks for none.
- [ ] **INP-3** `driver/play.rs:95`: a remote double click notes its press time before the window has stamped the
  presses, so the next click within the interval can count as the third. Target: the four edges, `stage.frame()`, then
  `note_press` whether or not the frame failed, as `Click` does. Test: `driver/tests.rs:808` expects `[.., Press,
  Release, Press, Release, Frame, Noted, Settle]`.

## Batch 5: Number stores and value gestures

Files: `widgets/{bound_num, slider, drag_value, value_area, color_picker, radio_group}`, `widgets/press_point.rs`,
`widgets/tests/deferred_commit.rs`, `primitives/color/{okhsv/mod, oklab}.rs`.

- [ ] **VAL-1** `widgets/slider/mod.rs:109`, `widgets/value_area.rs:146`: let go off the
  surface, a slider, a color field or a strip writes nothing that frame, so a caller that adopts on the commit loses the
  edit. Target: `PressPoint` keeps where the press last pointed; `press_point::pointed` answers it while the button is
  held or released with no position, and drops it at the release. Test: a `PointerLeft` row after the last
  drag in `deferred_commit.rs`, for the slider, the field and the strip: the frame after it still reports a change and
  no commit, and the release commits once, at 0.8, (0.75, 0.75) and 0.75. Slider 0..=1 of 118 px, press at 59, drag to
  79, leave, release: 0.7 and one commit (**seen**: 0 and none; without the leave 0.7 and one).
- [ ] **PRA-5** `primitives/color/okhsv/mod.rs` (`max_saturation`): the gamut face is picked by two tests that meet at
  blue's hue. There rounding can fail both, and the third face, the yellow side, answers. 49 of the 16.7 million sRGB
  colors, nearly all pure dark blues, then read as near gray: the picker opened on `#0000a0` shows a saturation of 0.13,
  and the first move of an axis writes a gray. Target: the third face lies between red's hue and green's, where `b > 0`,
  so the second test becomes `b < 0.0 || 1.814_441 * a - 1.194_452_8 * b > 1.0`; and `from_color` solves the slice of
  the hue it returns, `slice(hue)`, as the way back does. Test: every `(0, 0, b)` and `(142, 162, 202)` come back within
  1 step, but for `(0,0,46)` and `(0,0,118)` at the edge of the cube, which are within 20 (**seen**: 48 and 1 colors off
  by more than 1, `#00001c` as (35,38,43); with the target tried on a copy, those two alone, of all 16.7 million).
- [ ] **PRA-2** `primitives/color/oklab.rs:80`: `oklab::cbrt` is written by hand for one answer on every platform, which
  `libm`'s own `cbrtf` gives (**seen**: the same bits for every `f32` that is a number, in two thirds of the time).
  Target: delete it and its test; callers use `Libm::libm_cbrt`.
- [ ] **VAL-3, VAL-8** `widgets/bound_num/mod.rs:120, 136, 157`: a step grid is anchored at `min` however large or
  fractional it is. `DragValue` on an `i64` over its whole domain by 1 stores 0 for 5 + 1 (**seen**), and an integer
  over 0.5..=10 by 1 never steps down from 2. Target: `is_i64` admits `i64::MIN`; an anchor no `f64` step is told apart
  from, `anchor.abs() >= step * WHOLE_ONLY`, anchors nothing and 0 serves; for an integer target the anchor is the first
  whole number inside. `steps_to` takes the anchor. **PUBLIC**, doc of `DragValue::step` and `Slider::step`: "from zero
  while `min` is unbounded, or too large for an `f64` to hold a step from it". Test:
  `StoreRule::new(-2^63, 2^63, 0).step(Some(1.0))`: 5 by 1 is 6, and 2^53 + 1 by 1 is 2^53 + 2;
  `grid(f64::MIN, f64::MAX, 0.5).snapped(5.1)` is 5.0. Over 0.5..=10 by 1: from 2 Up 3 and Down 1; from 1 Down leaves 1
  and commits nothing.
- [ ] **VAL-6** `widgets/bound_num/mod.rs:267` (`commit_travel`): an arrow toward a bound past the last grid point moves
  the value back. Target: split `commit_drag` into `moved(&self, from, offset, rule) -> Num` and `store`, which is
  `restore` renamed: `moved` answers what the target holds, so `store_int`, `store_f32`, `store_f64` and `store_whole`
  fold into its rounding, and typed text goes the same way. The travel stores nothing where the result lies against its
  sign, as HTML's `stepUp` returns ([steps](https://html.spec.whatwg.org/multipage/input.html#dom-input-stepup)). Test:
  255 over 0..=255 by 10: Up leaves 255 (**seen**: 250), Down gives 250. 10 over 0..=10 by 4: Up 10, Down 8.
- [ ] **VAL-7** `widgets/bound_num/mod.rs:301` (`arrow_step`): with no step a float slider moves by a hundredth of its
  range, which may be no whole number of the units it stores, so Right then Left drifts. Target:
  `unit * (free / unit).round().max(1.0)`, for the page too. Test: `arrow_step(None, 0.015, 2)` on an `f64` is 0.02;
  0..=1.5 at 0.5: Right 0.52, Left 0.5.
- [ ] **VAL-5** `widgets/drag_value/mod.rs:336`, `slider/mod.rs:113`, `value_area.rs`: an arrow under a held press
  commits a value that the gesture takes back in the same frame. Target: read the keys, to stay subscribed, and drop the
  travel while the left button is down; `AreaValue::travel` splits its read from its write. Test: a drag value at 10,
  scrubbed 20 px and held, Up: no commit, 30; release: one commit, 30. A slider held at 0.5, Right: no commit, 0.5.
- [ ] **VAL-2** `widgets/color_picker/mod.rs:142, 533, 794`: the model switch reads the panel's axes and not the bound
  color. For an sRGB color both agree; for a channel past 1 they do not. Target: `Settled::coords_in(&self, model) ->
  ColorCoords`, its own axes in their model and else `ColorCoords::from_color(self.color, model, hue)`, in place of
  `with_model` in `settled_coords` and as the panel opens; the switch files `Writes::model: Option<ColorModel>`, and the
  axes are read from the color the frame ends on. Test: (2, 0.5, 0) switched to HSV has the hue of
  `ColorCoords::from_color(color, Hsv, _)`, 32.60° (**seen**: 32.23°).
- [ ] **VAL-9** three small ones. `bound_num/mod.rs:484`: a step under 1e-15 rounds to 0; `decimal_digits` answers
  `Option<usize>`, and `None` leaves the sum as it is. `slider/mod.rs:109`: a click that moves a slider off NaN to 0
  does not commit; compare `stored()` with `Num::same_bits`. `color_picker/mod.rs:679`: `max_chars(7)` cuts a pasted
  `" #ff8800"` before it is trimmed; drop the cap. Test each: 0..=1e-18 by 1e-19 steps; NaN, press at the left end, one
  commit of 0; the paste and Enter give (255, 136, 0). Move the doc at `color_picker/mod.rs:287` to `alpha_moved`.

## Batch 6: Editors

Files: `widgets/text_edit/{mod, input_pass, editor, edit_state, text_geometry}.rs`, `widgets/editable_label/mod.rs`,
`widgets/drag_value/mod.rs`, `text/probe/mod.rs`.

- [ ] **TED-2** `widgets/editable_label/mod.rs:258`, `text_edit/mod.rs:386` (`buffered_pass`), `drag_value/mod.rs:485`:
  the frame that ends an edit still paints the draft and asks for no other, so a refused text stays on screen after a
  press on bare surface. Target: `ui.request_repaint()` where the editor closed, and in `buffered_pass` where the focus
  went and the draft differs from the value. Test: a buffered field over "a" that adopts nothing: click, type "x", press
  bare surface: a repaint is asked and the next frame holds "a" (**seen**: none asked, "ax" shown). An `EditableLabel`
  and a `DragValue` in the same table.
- [ ] **TED-3** `widgets/text_edit/mod.rs:380`: after Enter hands an edit over, a buffered field that keeps the focus
  goes on showing its draft against a new value, and the next edit writes the old text back. Target: `DraftHold` in
  place of `draft_edited`: `Committed` follows as soon as the value moves. **PUBLIC**, behavior and doc of
  `TextEdit::buffered`. Test, in the table of buffered fields: "a", type x, Enter,
  value "xa", value "z": the draft is "z" (**seen**: "xa"); type y, Enter: "zy" (**seen**: "xya"); a refused commit
  keeps "xa".
- [ ] **TED-4** `widgets/text_edit/input_pass.rs:265`, `editor.rs:494`: Left and Right step by bytes, so in Hebrew or
  Arabic they go the wrong way. Target: `TextProbe::is_rtl(pos)`, the direction of the hard line, and
  `Editor::move_grapheme(Toward, CaretMove)` and `move_word(Toward, CaretMove)` in place of four methods. **PUBLIC** in
  behavior. Test, over four U+05E9 of two bytes each: from byte 0 Left gives 2
  (**seen**: 0) and Right 0; from 4 Right gives 2; a selection 2..6, Left gives 6. The Latin rows stand.
- [ ] **TED-5** `widgets/editable_label/mod.rs:207`: a label longer than its box is as wide as its text, and its editor
  is not; a text with a line break stands two lines high and its editor one. Target: `TextWrap::Ellipsis` on the label,
  over `unicode::sanitize_single_line` of the text where it holds a break. **PUBLIC** in behavior. Test, in
  `the_label_and_its_editor_take_one_rect`: 43 characters under Fill in a row of 120 px, 120 wide for both (**seen**:
  365 and 120); "a\nb", one height for both (**seen**: 49 and 30).
- [ ] **TED-6** `widgets/text_edit/edit_state.rs:14`, `editor.rs:222`: `drag_anchor` holds a byte nothing reads. Target:
  `drag_to` selects from it. Test: press at 5, `select_all`, drag to 7: the selection starts at 5 (today 0).

## Batch 7: Scroll

Files: `scene/scrollbars_def.rs`, `widgets/scroll/{mod, scroll_state, viewports, bars}.rs`, `widgets/expander/mod.rs`.

- [ ] **SCR-1** `scene/scrollbars_def.rs:88, 186` (`overflow`, `shows`): content that fits exactly counts as overflowing
  by a rounding step, as the view went through its padding or a zoom to fit through its division. A full-length bar
  shows, and the scroll takes a wheel it cannot use from the page around it. Target: one
  `overflow_past(content, zoom, view)`, 0 up to `FIT_TOLERANCE` of 1/64 px, read by `shows`, by the thumb's `max_offset`
  and by `PanBand::Natural`'s far end; `ZoomRubberBand` keeps the raw overflow. The tolerance says why it is there: an
  f32 step is 0.0078 at 100,000 px. Test: content of 3000 at zoom 200/3000 in a view of 200 has no thumb (**seen**: two
  bars, 192 long); at 0.067, where it is 201, it has one with a travel of 1. A Hug vertical scroll with padding 8 over
  content 60.2 high, in a page that scrolls: no thumb, and the wheel goes to the page (**seen**: a bar of 60 in a track
  of 60.2, and `SCROLL_Y` sensed).
- [ ] **SCR-2** `widgets/scroll/mod.rs:499`: `Scroll::zoom_by` from a button or a chord pivots about the pointer
  wherever it is, so a click on a toolbar throws the view away. Target: the pointer's place only where
  `ScrollGeometry::holds` it, else the center. **PUBLIC**, doc of `ZoomPivot::Pointer`: "the pointer, or the viewport's
  center where the pointer is outside the widget". Test: a 200 px zoomable scroll, pointer at (300, 100),
  `zoom_by(2.0)`: the offset is (94, 94) (**seen**: (300, 100)); pointer at (50, 50): (50, 50).
- [ ] **SCR-3** `widgets/scroll/scroll_state.rs:159` (`set_zoom`): `Scroll::set_zoom(ui, id, f32::MAX)` panics in the
  next `show` with "an offset must be finite" (**seen**). Target: a zoom held between frames is clamped to `HELD_ZOOM`,
  1e-9 to 1e9, as an offset is by `HELD_MAX`; one line in the doc of `Scroll::set_zoom`. Test: from zoom 0.5 at offset
  0: zoom 10, offset 0. From zoom 1 at (100, 0) over 400 px square content in 200: zoom 10, offset (1000, 0).
- [ ] **DFA-1** `widgets/scroll/scroll_state.rs:43` (`DragAnchor`): a scale change under a held thumb throws the scroll,
  as the travel is restated in px and then multiplied to content. Target: `DragAnchor { axis, start, from, scale }`
  starts again where the scale moved, as `Scrub::follow` does; `apply_thumb_drag` takes `ui.arranged_scale()`. Test:
  content of 800 in 200, offset 400, thumb pressed at 125 and dragged to 130: 420; the scale becomes 2 and two frames
  run: 420 (**seen**: 0); 7.6 px more: 490.
- [ ] **SCR-4** `widgets/expander/mod.rs:181`: with a transition a section opens to the height it had when it closed,
  then jumps to the one it has where the body shrank meanwhile. Target: the comment at the floor of `body_panel` says
  what the floor costs. No change in behavior.

## Batch 8: Overlays

Files: `widgets/{tooltip, menu_bar, combo_box}`, `widget_core/overlay_scope.rs`, `input/{mod, scopes, focus}.rs`.

- [ ] **OVL-1** `widgets/tooltip/mod.rs:243` (`dismissed`): Escape hides a tooltip only over the last scope of the
  window, as the read is granted to the trigger's own scope, which does not take Escape. Target: Escape is read as a
  fact of the plane: `ui.watch_shortcut(Key::Escape)`, then `ui.keyboard_events(KeyboardWake::NONE)`. It takes the key
  from nobody, and an overlay above still keeps its own. This is WCAG 1.4.13's way out, "without moving pointer hover or
  keyboard focus" ([Understanding](https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus.html)). Test:
  two buttons with tooltips; for no focus, focus on either, and a panel with an `input_scope`, and for each hovered
  button: hidden the frame after Escape (**seen**: still shown over the first button in all, and over both in the panel
  with a scope).
- [ ] **OVL-3** `widgets/tooltip/mod.rs:155`: a drag that leaves its trigger and comes back shows the bubble over the
  value it drags. Target: `Dismissed` while any button is held on the trigger, beside the edge, and from any state.
  Test: a slider with a tooltip and no delay: hover shows it; press, drag, off, and back with the button down: hidden
  (**seen**: shown when back); released: hidden until the pointer leaves and returns. A hover and a press in one frame,
  then 600 ms: hidden.
- [ ] **OVL-2** `widgets/menu_bar/mod.rs:255, 394`: a title that still holds the focus is read as focus that moved
  there, so `MenuBar::open` opens another menu. Target: `MenuBarRow::focused`, the title that held the focus as the last
  `show` ended; only a change opens a menu. Test: click File, Escape, two frames, `open("View")`: View is open
  (**seen**: File); File open, `open("Help")`, which the bar does not show: none is open (**seen**: File).
- [ ] **OVL-4** `widget_core/overlay_scope.rs:180`, `input/scopes.rs` (`close`): an overlay that closes and reopens in
  one frame has no scope the next frame, so the next Escape does nothing and an app chord fires under it. Target:
  `Scopes::reclaim(owner)`, called where `OverlayScope::claim` stamps the barrier: it takes the owner out of `closing`
  and clears `resolved_for`.
  Test: the menu of `a_menu_reopened_by_its_own_row_stands` opened and reopened by keyboard, then Escape: closed
  (**seen**: open until the second Escape).
- [ ] **OVL-5** `input/mod.rs` (`on_pointer_pressed`): a right press leaves the focus ring up, so a context menu opened
  by the pointer after a Tab takes the focus into its first row, against `Menu::show`'s doc. Target: any press hides the
  ring, only the left one moves the focus. Test: Tab to a button, right-click a context trigger, two frames: the menu is
  open, the focus is on the button and its ring is down; Down focuses the first row.
- [ ] **OVL-6** `widgets/combo_box/mod.rs:211`: the list is at least as wide as its trigger, also past the window.
  Target: that floor is at most the surface's width. Test: the row `(2.0, 400.0)` in
  `a_clipped_triggers_list_takes_its_whole_width`: 300 · 2 = 600, held to 400.

## Batch 9: Dock and tabs

Files: `widgets/dock/{dock_view, dock_path, dock_state, tests}.rs`, `widgets/tabs/{tab_carry, tab_strip}.rs`,
`input/focus.rs`, `ui/mod.rs`.

- [ ] **DCK-1** `widgets/dock/dock_view.rs:311` (`DockView::scan`): an operation picked from an overlay, as a command
  palette, loses the group it focused: focus on a widget not recorded yet, or none while the overlay will give it back,
  counts as focus that left the dock. Target: `away` as declared in the proposal, in place of `in_overlay` and
  `undecided`; `Ui::focus_returns_into(ancestor)`, over `Focus::returns`. Test, in
  `an_operation_that_focuses_a_group_takes_keyboard_focus_along`: the overlay shown and its item focused with no frame
  between, the right tab activated, the overlay closed: the right group and its pane hold the focus (**seen**: the
  left). The same with a press on a part of the popup that takes no focus.
- [ ] **DCK-2** `widgets/tabs/tab_carry.rs:33`: the Escape that gives up a tab drag also closes the dialog around the
  strip (**seen**). Target: while a chip is carried the strip's scope takes `ESCAPE`, and `TabCarry::cancel` reads it as
  the strip's own (`Ui::shortcut_pressed_as`), then plainly, for an app that moved the focus in mid-drag. A dock finds
  the strip by the carried tab's group and tells it by `ChipDrag::Dock { caret, carrying }`, as its own carry is empty.
  Test: a `Modal` around a draggable `TabbedView`: drag 60 px, Escape: the drag ends and `close` is `None`; a second
  Escape closes the dialog.
- [ ] **DCK-3** `widgets/dock/dock_view.rs:495`: no test drags a lone tab at the depth cap, so the preview could lose
  `can_split_with` unseen. Test: in `a_lone_tab_turns_its_split_at_the_cap`, on a harness of 400 x 400 with a cap of 1,
  drag viewer(1)'s chip to 4 px above the bottom edge of main's content: one split on Y, main's tabs first.
- [ ] **DCK-4** docs: `dock_path.rs:10, 49`, the capacity is "the most `with_max_depth` allows" and the assert drops its
  second half; `dock_state.rs:263`, the variant is `DockDrop::Join`. **PUBLIC**, doc only.

## Batch 10: Layout

Files: `layout/drivers/{stack/mod, wrapstack/mod}.rs`, `layout/placed_child.rs`, `layout/tests/random_trees.rs`,
`layout/drivers/stack/tests/sharing.rs`, `layout/drivers/scroll/tests.rs`, `layout/drivers/wrapstack/tests/`.

- [ ] **LAY-5** `layout/tests/random_trees.rs:63, 118, 255`: written first. The random trees bound widths from above
  only, so a label cut in a row with room passes. Target: the generator also makes collapsed children, align and
  justify, `wrap_vstack`, row spans and Fixed tracks with a lower `min`; two more assertions: a row offered at least its
  max-content gives each Hug child its max-content, and a wrap stack's cross size is its arranged lines and gaps. Both
  fail before the fixes below; the whole test stays under 1 s.
- [ ] **LAY-1** `layout/drivers/stack/mod.rs:188`: a row that fits offers each child the row's width, and a sibling
  pulled out by a negative margin makes one child's want larger than that, so a label with a badge over its end is cut
  in every window. Target: offer the share where squeezed and `share.max(main_avail)` where not, on X alone; the child's
  own stable bound is held to the row's offer, `stable_main.max(offer::held_at(axis.main(d.stable_from), main_avail))`,
  not dropped. Test, in `a_child_pulled_out_past_its_size_gives_its_row_room`: a Hug grid cell with a row of 16 glyphs
  of 8 px, cut with an ellipsis, and a 16 px badge at a left margin of -20: the label is 128 wide, the badge at 108, the
  row 124 (**seen**: 124, 104, 124).
- [ ] **LAY-2** `layout/placed_child.rs:76, 131` (`give_way_floor`): a bare scroll node, as `TextEdit` is, gives way to
  its slot also on an axis its parent scrolls, where content keeps what it measured. Target: `PlacedChild` gains
  `rigid: BVec2`, set by `rigid_on`, and the floor of zero holds only on an axis neither rigid nor `Fixed`. **PUBLIC**
  in behavior: a `Fixed` text field or scroll overflows as a leaf does. Test: a Hug scroll over
  300 x 200 content inside a `Scroll::both` of 100 x 100: 300 x 200 (**seen**: 100 x 100, over a content extent of 300 x
  200); a `Fixed` `TextEdit` of 300 px in a column of 100: 300 (**seen**: 100); a `Fill` one with a maximum of 300: 100.
- [ ] **LAY-3** `layout/drivers/wrapstack/mod.rs:152, 199`: a wrap stack that one child makes longer than its offer
  packs its lines again at arrange, against the longer box, so earlier lines join and leave a blank strip. Target: pack
  against `main_avail.max(longest child)`, held to the node's own `Fixed` or `max_size`; correct the doc that says both
  passes agree. Test: a `wrap_vstack` in a box of 60 x 20 over 10 x 14, 10 x 10 and a text that wraps to 48 high: its
  right edge is its last column's (**seen**: 52 and 42).

## Batch 11: Values that are not px, hashed exactly

Files: `shape/{record/mod, record_store/mod}.rs`, `shape/geometry/arc_geometry/mod.rs`, `scene/scrollbars_def.rs`,
`primitives/layout/{track/mod, sizing}.rs`, `primitives/geometry/fit/mod.rs`.

- [ ] **SHP-1** `shape/record/mod.rs:304`, `shape/geometry/arc_geometry/mod.rs:46`, `shape/record_store/mod.rs:482`: a
  tile's offset and scale, an arc's angles and a gradient's geometry hash under the px tolerance of 1e-4, so a small
  change leaves the old picture. Target: `hash_eq` for each; `Gradient::hash_visual` goes, as nothing else calls it.
  Test, in `an_authored_point_hashes_exactly`: tile offsets of 2e-5 and 9e-5 hash apart, as do scales of 5e-5 and 9e-5
  and arcs that start at 2e-5 and 9e-5; 0.0 and -0.0 alike.
- [ ] **SCN-2** `scene/scrollbars_def.rs:243`: the same for a scrollbar's zoom. Target: `float_hash::eq_bits`. Test, in
  `hash_visual_moves_with_each_drawn_field`: zooms of 5e-5 and 8e-5 hash apart.
- [ ] **PRB-1** `primitives/layout/track/mod.rs:134`, `sizing.rs:117`: the same for a grid's Fill weights, so columns
  whose small weights swap keep the old widths. Target: `Track::hash_bits` writes the sizing with `hash_eq` and the
  clamps with the tolerance; `Sizing` drops its `FloatHash` for one exact `Hash`, as `SizeSpec` has. Test: 400 px with
  weights 2e-5 and 6e-5, then swapped: 100 and 300, then 300 and 100 (**seen**: 100 and 300 twice).
- [ ] **PRA-3** `primitives/geometry/fit/mod.rs:81`: `Fit::Cover` multiplies one axis's coordinates by the other's
  ratio, which can overflow. Target: the larger ratio counts only where it keeps the extent finite. Test:
  `Rect::new(10.0, 0.0, 10.0, 1e-36)` covering 100 x 100: scale 10, offset (-100, 50) (**seen**: scale 1e38, offset
  -inf).
- [ ] **SHP-3** `shape/record_store/mod.rs:199` (`record_fill`): a box of no size in its own rect loses the spread
  shadow that the same box in its owner's rect casts. Target: drop it only where the shadow is a noop, inset or without
  positive spread. **PUBLIC**, doc of `Ui::add_shape`: "a rect of no size that casts no shadow". Test: a rect
  (10,10,0,20) with a drop shadow of spread 4 is recorded, bounds (6,6,8,28); with spread 0 it is not.
- [ ] **SHP-4** `renderer/frontend/composer/polyline_scratch.rs` (`keep`), `compose_session.rs:779`: a polyline whose
  points coincide paints nothing, where a line of no length paints its cap. Target: `PlacedStroke::dot` for one kept
  point under a round or square cap. Test: two points at (20, 20), width 8: a quad (16,16,8,8) with corners 4 under
  round, 0 under square; none under butt.
- [ ] **SHP-2** `shape/mod.rs:177`: the doc says an unusable font shapes nothing, and it panics. Target: "A size or line
  height too small to draw shapes nothing", and `# Panics` for one that is no length. **PUBLIC**, doc only.

## Batch 12: Motion

Files: `animation/{mod, animation_map_typed, pass_stamp, spring}.rs`, `ui/{mod, memory, window_theme/mod,
frame_runtime/mod, window_frames/mod}.rs`, `widgets/scroll/{mod, viewports}.rs`.

- [ ] **SML-1** `animation/mod.rs:49`, `animation/animation_map_typed.rs:90, 176`: rows are stamped with the frame, so a
  row the first pass ticked outlives the snap of the second, and the next frame jumps back and slides. Target:
  `PassStamp`, and the sweep keeps the rows of the pass that recorded last; `Viewports` takes the same stamp from
  `Ui::pass_stamp()` and its own type goes. Test, map level: 500 under `FAST` at rest;
  frame 2 ticks 500 `FAST`, then 0 `SNAP`; after the sweep the map is empty and frame 3 answers 0, settled (**seen**:
  one row, and 500, not settled).
- [ ] **UIF-1** `ui/mod.rs:276, 355` (`theme_motion`): a scheme picked in the first frame, or answered by the system
  right after it, fades for 300 ms, though the comment says it lands, as it is adopted a frame later than it was made.
  Target: `theme_motion(changed_in: u64)` animates where `changed_in > 1`; `set_scheme_theme` passes the frame's index
  and `advance_theme` the one before. Test, in `theme_transition.rs`: picked in frame 1, or set by the system between
  frames 1 and 2, frame 2 shows the light theme and asks for nothing (**seen**: the dark one, and a frame asked); picked
  in frame 2, frame 3 blends.
- [ ] **SML-5** `animation/spring.rs:166`: a very stiff, very damped spring that `is_valid` takes never moves, as its
  slow root is a difference that cancels. Target: the root as `decay_rate` writes it. Test: `Spring { stiffness: 1e17,
  damping: 1e17 }.step(&1.0, &0.0, 0.1).offset` is e^-0.1 = 0.9048374 within 1e-6 (today 1).
- [ ] **DUP-2** `ui/frame_runtime/mod.rs:240, 266`: `carry_relayout` and `carry_hover` are one guard written twice.
  Target: `CarriedRun::step` with one `MAX_CARRIED_FRAMES`. The loop tests of `ui/tests/frames/passes.rs` hold it.
- [ ] **UIF-2** `ui/mod.rs:1454`: `Ui::render_frame_idx` counts every frame the window ran, not those that reached the
  screen. **PUBLIC**, doc only.

## Batch 13: Text, the atlases and the blur's memory

Files: `gpu/atlas/page_list/mod.rs`, `gpu/backdrop/{backdrops/mod, backdrop_blur/mod}.rs`,
`gpu/resource/{shelf_packer/mod, decaying_texture, staging_target, dynamic_buffer, frame_group, wgpu_image_store}.rs`,
`gpu/raster/{raster_pass, text_backend/encode/{encoder, cache/mod}}.rs`, `gpu/wgpu_backend/mod.rs`,
`gpu/surface/capture.rs`, `text/{cosmic/{mod, bitmap_raster, cache_entry, shaped_buffer_cache}, glyphs/mod}.rs`,
`common/block_arena/mod.rs`.

- [ ] **ATL-1** `gpu/atlas/page_list/mod.rs:502` (`evict_shelf`): an item no shelf is high enough for finds no room
  between idle shelves, so the page list opens a page past its budget, or refuses with most of its rows idle. Target: of
  each page's runs of adjacent shelves that are evictable or empty and together high enough, the last one with the
  unclaimed rows below it, take the one that evicts the fewest items, ties to the first page and row;
  `ShelfUse::Evictable` carries its count, `ShelfPacker::top()` gives the rows claimed. The eviction loop takes the
  items whose origin lies in `ShelfRun::rows`, and the packer joins the emptied shelves as it does today. It replaces
  `ShelfAt` and both of today's rules. Test: 32² pages at no budget with 32 items of 32 x 4, items 7, 15, 23, 31 drawn
  at frame 10, then a 32 x 8: placed at (0, 0) of page 0, evicting items 0 and 1 (**seen**: `Full`); one page at its
  budget the same: 1024 bytes (**seen**: 2048, a second page). In the seeded model run a `Full` is asserted to be true.
  `a_tall_item_frees_bottom_shelves_until_rows_hold_it` now evicts items 0 to 7.
- [ ] **BRS-1** `gpu/wgpu_backend/mod.rs` (`purge_atlases`): a memory warning frees the glass's result and none of the
  textures the blur made it from, up to about 80 MB for one full-window glass at 3840 x 2160. Target: `Backdrops::purge`
  in place of `drop_groups`, whose body it keeps, calling `BackdropBlur::purge`, which empties `captures` and runs
  `DecayingTexture::purge` on the levels and the scratch and `StagingTarget::purge`,
  which `cutout_tables/mod.rs:96` calls too; add it to the bullet of `gpu/AGENTS.md`. Test, in
  `offscreen/tests/purge.rs`: the "backdrop blur" bytes are over 0 before the purge and 0 after (**seen**: 786,432 both
  times), and the next frame paints as with no purge.
- [ ] **BRS-2** `gpu/backdrop/backdrop_blur/mod.rs:431, 595`: the blur keeps a clone of the last window's backbuffer,
  also after that window closed. Target: the field goes, and `prepare`, `copy_capture` and `encode` take
  `Option<&TargetSource>` from the stream. The compiler holds it.
- [ ] **TXT-1, TXT-2** `text/cosmic/shaped_buffer_cache.rs:248, 266, 308`, `cache_entry.rs:38`, `encode/encoder.rs:70`:
  `rendered` means "read", so a run that paints from its encoded template is not protected and one that was only
  measured is. A visible label can lose its shape and be shaped again in one frame, and a cut label keeps the shape of
  its whole text. Target: `CacheEntry::touch` moves the deadline alone and is what a hit does; `painted` is set by
  `ShapedBufferCache::paint`, left by `supersede`, and read by `release` and `tick_frame` as `rendered` is;
  `EncodedCache::emit_cached` returns `Replay`, and on `Resumed` the encoder calls `TextGlyphs::keep(key)`. Test: "A"
  painted, "B" for frames 1 to 9, "A" again, then 332 idle frames: A's buffer is held (**seen**: gone by frame 15). A
  cut label painted, then 332 idle frames: one buffer (**seen**: two).
- [ ] **DUP-1** `text/cosmic/bitmap_raster.rs:77`: a scaled color glyph's size is cut to whole px where its bearings
  round, so an emoji is squeezed by up to 1 px a side and a tiny one draws nothing. Target:
  `((n as f32 * scale).round() as u32).max(1)` for both sides. Test: a strike of 136 x 128 at ppem 109 drawn at 16 is 20
  x 19; 109 x 109 at 16 is 16 x 16; 3 x 3 of ppem 20 at 5 is 1 x 1. An emoji golden may move: run `cargo visual`.
- [ ] **BRS-3** `gpu/raster/raster_pass.rs:160` (`Starvation`): with two windows "atlas is full" is logged each frame,
  as any window's clean submit ends the episode. Target: `starved_at: Option<u64>`, the pool's display frame of the last
  starved raster, in place of the state enum and `end_frame`. Test: notes at frames 1, 1, 2, 4 log at the first and the
  last.
- [ ] **BRS-5** `encode/cache/mod.rs:198` (`EncodedCache::clear`): it releases row by row what `BlockArena::clear` drops
  at once. Target: `clear` on the map, the arena, the texts and the expiry wheel. Test, offscreen: a text in a family
  that loads after the first frame reads back as on a host that loaded it before.
- [ ] **COM-1** `common/block_arena/mod.rs:107`: the double-release check walks the free list, so a debug build that
  drops 10,000 widgets in a frame stalls (**seen**: 78 ms). Target: a `free: BitSet` under `debug_assertions`, in place
  of `is_free`. Test: a block released, taken again and released again does not panic; a second release does.
- [ ] **ATL-3** `gpu/wgpu_backend/mod.rs:683`, `gpu/surface/capture.rs:161`: two submits go past `send`, so
  `unsubmitted_bytes` counts writes that have gone. Target: `copy_backbuffer_to_surface` ends in `self.send(encoder)`,
  and a capture calls `image_store.note_submitted()`. Test, if a skip that presents is reachable offscreen: a 64 x 32
  write, a skip, 0 bytes unsubmitted.
- [ ] **TXT-3** `text/glyphs/mod.rs:50`: `TextGlyphs::line` and `measure` swallow a font size that is no length, where
  `Shape::text` and `Ui::probe_text` panic. Target: `font.validate()` in both, `domain::factor(raster_factor)` in
  `line`, `#[track_caller]`. **PUBLIC** (behavior and docs). Test: NaN, infinity and -1 as size, line height and factor
  each panic; size 0 clears `out` and measures zero.
- [ ] **ATL-2, ATL-4, BRS-6, DFB-3** docs and one test. `wgpu_image_store.rs`: the first band of a new translucent image
  costs a clear; say so at `STAGED_BYTES`. `dynamic_buffer.rs:8` drops its list of callers, `frame_group.rs:23` says
  "grew or shrank". `backdrop/tests/neighbors.rs:227` becomes `a_result_past_half_a_page_leaves_the_rest_held` and
  asserts the scratch texture; beside it, glasses that together outgrow the first 256² page keep the first one's pixels.
  The text tests name `insert_unplaced`, `starts` and `gpu::pipeline::raster_pipeline`. `shaped_buffer_cache.rs:5` names
  `paint` and `release`.

## Batch 14: Hosts, windows and the device

Files: `host/harness/{mod, harness_session, harness_builder}.rs`, `host/winit/{mod, runtime, user_event}.rs`,
`host/winit/window/{mod, applied_levels, system_facts}.rs`, `host/winit/remote/{mod, remote_end}.rs`,
`host/winit/{system_follow, system_report}.rs`,
`host/winit/platform/{linux, macos, windows, other, session_query, session_end}.rs`,
`host/winit/input/{mod, translator/mod, translator/tests}.rs`, `host/{headless_window, offscreen/mod}.rs`, `ui/mod.rs`,
`window/{window_commands, window_directory/mod}.rs`, `gpu/surface/window_surface.rs`, `diagnostics/gpu_pass_stats.rs`,
`gpu/wgpu_backend/frame_painter.rs`, `ui/app.rs`, `ps/src/job.rs`. PLT and WIN items need a run by hand, see batch 19.

- [ ] **HST-1** `host/harness/mod.rs:143, 946`: a harness keeps its own list of open windows beside the one
  `Ui::is_window_open` reads, so an app's toggle opens twice and its close is lost. Target: one list. `WindowLog` drops
  `open`; `file` reads the `WindowDirectory`, adds on a kept open and removes on a kept close, for every token but the
  harness's own, whose open is kept only while `own_closed`. The directory is the harness's own, so what it added goes
  with it. **PUBLIC** (what `Ui::is_window_open` answers in a harness), and the docs of `open_window` and
  `WindowDirectory`. Test: a record that toggles window 3, three frames: `[Open 3]`, `[Close 3]`, `[Open 3]`, and
  `is_window_open(3)` false, true, false (**seen**: `[Open 3]`, then nothing twice, and false each time).
  `ui/tests/frames/window_output.rs:56` pins the old answer.
- [ ] **SHW-2** `ui/mod.rs:669` (`Ui::close_window`): an app's own Quit chord has no way to ask, so it closes over
  unsaved work. Target: `Ui::request_close(token)`, which files `WindowCommand::RequestClose`. The winit host notes the
  ask on the window as it drains the commands, and once all are applied runs each such window's `FrameTurn::Close`; what
  those frames file is applied in the next turn of the loop, so an app that asks again each time holds no turn. An error
  of `draw` goes to `fail`. A `Harness` files the command, and one for its own window also does what
  `Harness::request_close` does and raises the window's wake, so a settle runs the frame; an `OffscreenHost` records it.
  `leave_none` counts no request as a close. **PUBLIC** (a method and a variant). Test, in the table of
  `window_commands.rs`: request twice, one; request then close, the close; close then request, the close; request 7 and
  open 8, both in order. In a harness: Ctrl+Q asks, the next frame reads `close_requested`, with `keep_open` no close is
  filed and without it one.
- [ ] **PLT-1** `host/winit/platform/windows.rs:588`: a sign-out may end the process while the app that agreed is still
  tearing down, as its answer goes out when the windows were asked and nothing holds `WM_ENDSESSION`. An export the
  app's `Drop` waits for is lost. Target: `OnQuery` notes that the app is `leaving` and `wait_out` holds `WM_ENDSESSION`
  until the watch's owner drops it, 5 s at most. **PUBLIC**, doc of `WinitHost::run`: work that must land goes in the
  app's `Drop` or its close frame, not after `run`. Test: with a limit of 60 s, after an agreed query a thread sends the
  stop when a channel tells it to, and `wait_out` returns only then; a later `agrees()` is still true. After a refused
  query it returns at once, and a `WM_ENDSESSION` whose wParam is FALSE, as when another app refused, holds nothing.
  With a limit of 20 ms and no stop, after 20 ms.
- [ ] **PLT-2** `host/winit/platform/session_end.rs:93`: the same on Linux, where the answer to the portal lets the
  session end. Target: on `Quits` the answer is owed, and goes out as the watch's owner drops it. The connection opens
  outside the work the stop drops, so it is still there: the thread races the work against the stop, then sends what is
  owed, then ends, and the drop waits for that end, 1 s at most, as the portal does. With nothing owed the thread ends
  at once. The decisions move into `SessionEnd::on_state`, which needs no bus. Test, a
  table: `Running` first `None`; `QueryEnd` `Ask`; again `None`; with a request held `QueryEnd` after `Ending` gives
  `Answer`, `Running` `Release(path)`, then `None`; `QueryEnd` `Ask`; `Ending` `None`.
- [ ] **WIN-1** `host/winit/mod.rs:342`: on Windows nothing asks for a frame while a title bar is held or a window is
  dragged, as winit runs no `about_to_wait` inside the system's own loop, so animations and progress stand still.
  Target: `WinitRuntime::wake_due(now)` at the end of `window_event` and `user_event`. Its doc states the limit: a
  deadline with no event before it still waits. No unit test can show it.
- [ ] **WIN-2** `host/winit/window/applied_levels.rs:68`, `host/winit/window/mod.rs:434`: on Wayland the input method
  loses the caret's place each time the window gets the keyboard, as the platform forgets it and only a change is sent.
  Target: `AppliedLevels::ime_area()`, sent again on `Ime::Enabled` through `Window::place_ime`. Test, in
  `applied_levels_report_only_changes`: the scaled area after it is set, `None` after it is cleared.
- [ ] **WIN-3** `host/winit/input/mod.rs:226`: on macOS an Option+Shift chord on a symbol key reads the key without
  Shift, so Alt+Shift+`?` never fires. Target: `platform::key_under_shift`, from `NSApplication::currentEvent`, whose
  key code must be the press's, and `charactersIgnoringModifiers`. The translator asks it where Option composes and
  Shift is held and gives the answer, or else winit's, as `KeyDownFacts::unmodified`; `key_down` stays without a system
  call. **PUBLIC** (behavior on macOS). Test: `key_down` under Alt and Shift with `unmodified` `?` gives `?`. By hand on
  macOS: Option+Shift+`/` fires `Alt+Shift+?` and types what Option composed, see batch 19.
- [ ] **OWN-1** `host/winit/mod.rs:235` (`fail`): when the device fails for good the app drops with its windows still
  open and still in the frame log, so an app that joins a worker inside a `Remote` wait hangs for 30 s. Target: one
  order for both ends of a run. `HostPhase::Ended { result, runtime }`: `fail` closes all windows and keeps the runtime;
  `run` clears the log, takes the result and then drops it. Test: an app whose `Drop` reads `handle.last_frame(token)`
  sees none.
- [ ] **OWN-2** `host/winit/user_event.rs:46, 87`: `LoseTask` boxes a closure with one maker. Target:
  `UserEvent::LoseDevice(WindowToken, Asked<()>)`; `RemoteEnd::run_lose_device(&mut self, &Gpu, Asked<()>)`.
- [ ] **STR-4** `host/winit/platform/{linux, macos, windows, other}.rs`, `system_follow.rs:54`, `runtime.rs:88`: a watch
  takes four closures that all send to one queue. Target: `SystemWatch::follow(send)` over one `WatchEvent`, which
  `UserEvent::Watch` carries whole in place of the three variants the watch alone sends. Test: in
  `a_start_waits_for_the_first_report` the watch sends `LowMemory` first, and the start still waits for the desktop's
  report.
- [ ] **DEV-1** `gpu/surface/window_surface.rs:141`, `host/winit/window/mod.rs:291`: a swapchain refused on a frame that
  paints nothing leaves the window with none until some later frame. Target: `prepare` answers `TargetContents`, `Gone`
  for a rebuilt, a refused and an absent surface, and the window then paints whole. Test: extend the ignored
  `a_surface_configured_on_a_lost_device`: `Gone`, `Held`, after `release()` `Gone`, on a lost device `Gone`.
- [ ] **HST-2** `ui/app.rs:45` (`App::is_busy`), `ps/src/job.rs:36`: a settle can end on a frame that lacks the work's
  last result, as an app may turn idle before it wakes the window. **PUBLIC**, doc only: "true until a frame has taken
  the work's result in, not until the work ends". The showcase's `Job` keeps the count its last record showed and is
  busy until it shows the last. Test: a `Job` at 40 of 40, last shown at 39, is busy, and idle after a record.
- [ ] **HST-3** `host/harness/harness_session.rs:181` (`space_press`): between two clicks of a play the harness jumps
  its clock past a timer a window would have run, so a test clicks what a person could not. Target: while the last
  frame's `repaint_at` is at most `next_run`, run a frame there, no sooner than one `frame_dt` after the last, then move
  the clock. The step bounds the loop by the interval over `frame_dt`, 31 frames in the defaults, so it needs no limit
  of its own and an endless animation fails no play. Test: A's click asks a
  frame 200 ms later that shows a panel over B; `play([A, B])` counts 0 clicks on B and 1 on the panel (by reading: 1
  and 0).
- [ ] **HST-4** `host/harness/mod.rs:355` (`set_time`): under a reduced frame rate the clock cannot be set back. Target:
  a time before now drops `earliest_repaint_at`. Test, at 60 Hz reduced: a frame at 10 s, `set_time(5 s)`, a frame:
  `now()` is 5 s.
- [ ] **DEV-2** `gpu/wgpu_backend/frame_painter.rs:100`: `last_main_pass_cpu` also counts the captures and blurs between
  the segments. Target: sum the time of each `run_main_segment`; both `Option`s go. **PUBLIC**, the doc becomes true.
- [ ] **WIN-4** `host/winit/input/translator/tests.rs:272, 313`: two touch tests end on a feed they do not check.
  Target: `[PointerMoved(4, 4), PointerPressed { Left, Touch }]` after the first and the same at (25, 25) after the
  second.
- [ ] **DEV-3** `gpu/bench_gpu.rs:162`: the doc of `PassTimer::time` lost its first line: "The device time of what
  `record` encodes, submitted alone and waited for."

## Batch 15: Looks, icons, clipboard and the public surface

Files: `theme/{drag_value, text_edit, switch, float_material, error, text_style_overrides, tests/floors}.rs`,
`effect/effect_registry.rs`, `primitives/paint/{material/mod, image/mod}.rs`, `icons/{svg_facts, icon_table}.rs`,
`clipboard/{clipboard_state, system_backend}.rs`, `widgets/{combo_box, tabs/tab_strip, editable_label, color_swatch,
toggle_row, axis_keys, radio_group}`, `widget_core/widget/mod.rs`, `window/{window_commands, window_config}.rs`,
`primitives/{geometry/mesh, layout/track, input/interaction, brush/gradient/stops}`, `README.md`. Nearly every item is
**PUBLIC**; run `cargo surface`. THM-1 and THM-2 change pixels: run `cargo visual`.

- [ ] **THM-1** `theme/drag_value.rs:63`: selected text in a drag value's editor has a contrast of 4.09:1 in the dark
  theme, under the 4.5:1 the theme promises, as the wash is computed for `element_mid` and the focused editor lies on
  `element_strong`. The color picker's value field has it too. Target: `p.accent_wash(&[p.element_mid,
  p.element_strong], SELECTION_MAX)`. **PUBLIC** (dark look). Test, in `theme/tests/floors.rs`: the selection over the
  editor's focused fill joins the drawn pairs; its alpha is 20 in the dark theme and 61 in the light.
- [ ] **API-1** `widgets/combo_box/mod.rs:216`, `widgets/tabs/tab_strip.rs:679`: `menu_style` never reaches the rows
  these widgets record, so a light menu shows the dark theme's rows. Target:
  `.style(self.menu_style.map(|menu| &menu.item))` on both. **PUBLIC** (behavior). Test, in `list_height`: rows padded
  by 5 px more on each edge make the list of two 20 px taller, through the theme and through `menu_style` alike (today 0
  through the latter).
- [ ] **SML-2** `icons/svg_facts.rs:16`: an icon's SVG that links to an image reads that file from the disk, at load and
  again in the middle of a frame, from any path the file names. Target: a resolver that keeps data URLs and skips the
  rest. **PUBLIC**, doc of `from_svgs`: "an image it links to outside itself is not drawn". Test: a link to a real SVG
  on disk beside one black rect: `tintable` is true (today false).
- [ ] **SML-6** `icons/svg_facts.rs:50`: a hidden path makes an icon untintable, though it is not drawn. Target: count
  only what `is_visible()`. Test: the outline icon with a hidden 24 x 24 rect in front is tintable; with it shown it is
  not.
- [ ] **SML-3, SML-4** `clipboard/clipboard_state.rs:27`, `system_backend.rs:24, 56`: after a refused copy, an image
  another application copies stays hidden behind the held one, as only text is compared. Target: `PrimaryShown`, read
  only while a copy is held. The cause of a refusal, and a clipboard that does not open, are logged once. Test: a
  refused "fresh", then an image on the primary: `image()` gives it and `text()` is `None` (today `None` and "fresh").
- [ ] **THM-2** `theme/switch.rs:24`, `widgets/switch/mod.rs:127`: the knob of a disabled switch that is off keeps the
  full text ink and stands out more than an enabled one's. Target: `SwitchTheme::knob_unchecked_disabled` =
  `text_disabled`, read through `ToggleBox::disabled`. **PUBLIC** (a new field, which each theme file must hold). Test:
  the knob's fill in both states.
- [ ] **THM-4** `theme/drag_value.rs:42`: `DragValueTheme::placeholder` paints nothing. Target: the field goes, and from
  every theme, in a file or in code, of the crates that use it. **PUBLIC**.
- [ ] **THM-3, WGC-5** panics that name a line of palantir for a caller's mistake. Target: `#[track_caller]` on
  `EffectRegistry::{load, insert, contains}` and on the `show` of button, checkbox, switch, color swatch, color button,
  progress bar, separator and spinner; and `let … else { panic!() }` or a `match` for each closure that panics, as the
  attribute does not reach into one (`effect_registry.rs:295, 413, 460, 495, 518, 558`, `material/mod.rs:228, 260`,
  `float_material.rs:38`, `theme/mod.rs:292`). Test: one table over `panic_probe::panic_site`.
- [ ] **PRA-1** `primitives/geometry/mesh/mod.rs:35`: a mesh vertex takes a NaN color and draws it. Target:
  `color.validate()` in `add_vertex`. **PUBLIC** (a panic, as `Stop::new` has). Test: NaN and both infinities in each
  channel, for `add_vertex` and `filled_polygon`; (2, -1, 0, 1) is stored as (255, 0, 0, 255).
- [ ] **PRB-2** `primitives/input/interaction/response.rs:114, 210`: `press_fraction` answers for a click made by a key,
  so a custom knob jumps to a resting pointer. Target: the response keeps that its click was synthesized, and answers
  `None`. Test: 100 x 20, pointer at (80, 10): `activate()` gives `None`, a real release `Some((0.8, 0.5))`.
- [ ] **PRB-3** `primitives/layout/track/mod.rs:87`: a fixed track's `max` depends on the order of its setters. Target:
  store both as given, `max()` answers `max.max(min)`, and the hash and equality read that. Test:
  `fixed(100).with_max(50).with_min(20)` equals the other order, both 50 wide (by reading: 100).
- [ ] **PRB-4** `primitives/paint/image/mod.rs:88, 339`: `Image::texel` computes its index in `u32`. Target: `usize`.
- [ ] **PRB-5** `primitives/input/interaction/scroll_delta.rs:35`: `ScrollDelta::pan` with an unbounded `viewport` gives
  NaN. Target: both axes are checked as lengths, under `# Panics`. **PUBLIC**. Test: `Size::INF` panics with the length
  rule.
- [ ] **WGC-2** `widgets/color_swatch/mod.rs:89`, `widgets/toggle_row/mod.rs:106`: a press effect a theme sets is hidden
  under a swatch's color, and fills a toggle's whole row, which no doc says. Target: `Widget::take_presses` and
  `WornPresses::draw`, by which the swatch draws it after its color; the toggle stays as it is. **PUBLIC**, doc of
  `PressEffect`: "over a swatch's color, and over the whole row of a checkbox, a switch or a radio option". Test: an
  80 x 30 swatch with `RIPPLE`, pressed: the effect call follows the color's, with the chip's corners; without a press
  effect in the theme no effect call.
- [ ] **WGC-3** `widget_core/widget/mod.rs:242`: a swatch without the click sense still clicks by key, against its doc.
  Target: `activation_response` adds its keys to the scope and reads them only where the authored sense has `CLICK`, for
  each of its eight callers. **PUBLIC** (behavior; one sentence in the doc of `Widget::activation_response`). Test:
  under `Sense::NONE` Space does not click, and an enclosing scope reads it; with `Sense::CLICK` the two swap.
- [ ] **WGC-4** `widgets/axis_keys.rs:166`: where key repeats share a slow frame, a held arrow moves a value by one step
  a frame, not one a repeat. Target: `Widget::presses_of(ui, shortcut) -> u32`, over `Ui::shortcut_presses_as` and
  `Input::shortcut_presses_at`, which count where today's three stop at the first; `AxisKeys::read` adds the counts to
  its steps and pages. **PUBLIC** (behavior of sliders, drag values, color strips, splitters and scrolls). Test: a
  slider at 50 of 0..=100, ArrowRight and two repeats in one frame: 53 (today 51); with a Shift+ArrowRight before them
  63, at ten steps a coarse one.
- [ ] **VAL-10** `widgets/radio_group/mod.rs:76, 217`: a radio group takes Home and End, which come with the arrows in
  `KeyFilter::CARET`, and does nothing with them, so the page around it does not scroll either. Target: Home checks and
  focuses the first option that can be reached, End the last, in `arrow_target`, renamed `key_target`. **PUBLIC**
  (behavior; doc of `RadioGroup::show`: "by click, Space, arrow, Home or End"). Test: three options, B
  disabled, A checked: End gives C, Home A.
- [ ] **API-2** `widgets/editable_label/mod.rs:197, 238`: a label whose text is not at the left jumps as its editor
  opens. Target: `EditableLabel::text_align(impl Into<Align>)`, read by both halves. **PUBLIC** (new method). Test: 200
  px wide, the glyphs start at the same x in both halves for left, center and right.
- [ ] **API-3** `window/{window_commands, window_config}.rs`, `primitives/input/input_event.rs:17`: the window commands
  a harness hands out cannot be compared. Target: `WindowCommand` derives `Clone` and `PartialEq`, `WindowConfig` and
  `InputEvent` `PartialEq`; the test-only mirror `Seen` goes. **PUBLIC**. Test: two opens with one title and different
  sizes: the last wins.
- [ ] **API-4** `theme/text_style_overrides.rs:115`: `TextStyleOverrides` lacks the `bold()` and `italic()` its siblings
  have. **PUBLIC** (two methods). Test: `NONE.bold().italic()` sets both axes and no other.
- [ ] **HST-5** `host/harness/harness_builder.rs`, `ui/app.rs:21`: an app that sets up in `RecordPass::Warmup`, as its
  doc says, is never set up in a harness. Target: `HarnessBuilder::cold()`, and the doc says that a harness starts warm.
  **PUBLIC** (new method). Test: `warm_constructors_run_one_pass_and_cold_runs_two` builds its cold one so.
- [ ] **PRB-6, SML-7, OWN-4, API-5, PRA-4, THM-5, SCN-3, DFB-2, DFA-3** docs that say what the code does not do.
  `Stop::new`: an offset outside 0..=1 is an error in a file. `IconTable` and `IconHandle::view_box`: the size the SVG
  was drawn at, its width and height, or its viewBox where it has none. `TextShaper::glyphs`: a `# Panics` that names
  every call on the shaper. `README.md:94` names a branch of the wgpu fork where the manifest pins a revision, and
  `README.md:233` gives `Harness` two methods of `HarnessSession`. `frame.wgsl:2`: the includer declares no constant.
  `effect_registry.rs:439` and `material/mod.rs:250` lack the blank line before `# Panics`; `theme/error.rs:57` formats
  `MAX_LANES`; `effect/tests/loading.rs:551` names a type that is gone. `tree_fingerprint.rs:1, 12, 15`,
  `cascade/engine.rs:189`, `cascade/rows/entry_row.rs:10`, `grid_cell.rs:21` and the messages of
  `cascade/tests/incremental.rs:331, 480`: `CascadeEngine::refresh` compares the counts. `damage/bench/mod.rs:476`:
  `is_inverted`. Comments past 100 columns, or broken in a sentence, from the last round: `input/mod.rs:956`,
  `surface_manager/mod.rs:166`, `agent_window.rs:79`, `window_geometry.rs:9`, `dock_view.rs:469`, `gradient/mod.rs:59`,
  `composer/mod.rs:8`, `driver/error.rs:12`, and in tests `tab.rs:619`, `draw_order.rs:206`, `window_set/tests.rs:163`,
  `ps/tests/visual/fixtures/shapes.rs:554`.

## Batch 16: Structure and the cost of a burst

Files: `gpu/backdrop/backdrop_blur/{mod, blur_layout, tests}.rs`, `widgets/color_picker/{mod, picker_state}.rs`,
`cascade/{paint_rect, engine}.rs`, `primitives/identity/inline_name.rs`, `text/font_family.rs`,
`primitives/effect/effect_name.rs`, `renderer/frontend/payload/draw_closed_payload/`, `widgets/{text_edit/mod,
editable_label/mod, drag_value/mod}.rs`, `gpu/raster/text_backend/encode/cache/mod.rs`, `ui/state/mod.rs`,
`animation/animation_map_typed.rs`, `layout/cache/measure_snapshot.rs`.

- [ ] **STR-1** `gpu/backdrop/backdrop_blur/mod.rs:661` (`lay_out`): the largest file of the crate plans the blur's
  scratch and runs it, and the plan, which reads no device, can only be tested through a GPU. Target: `BlurLayout` as
  declared; the parameters and passes stay. `lay_out` also counts `first_slot`, which the parameters write today as they
  go. Test, with no GPU: two level-0 jobs of 97 x 64: a ceiling of 128 gives round 0 at (0, 0) and (0, 64), one of 97
  rounds 0 and 1 at (0, 0). Regions that start at (14, 9) with 1 level and at (5, 1) with 3: a levels' origin of (12,
  4).
- [ ] **STR-3** `widgets/color_picker/mod.rs:79, 282, 470, 845`: the picker's edit session, about 200 lines that need no
  `Ui`, stands in two halves 200 lines apart. Target: `PickerState::{begin, finish}` in `picker_state.rs`; `Writes`
  keeps whether the session resumed. Test: a settled red, the axes written with the settled coordinates and alpha 0.5:
  the exact red with alpha 0.5.
- [ ] **HOT-1** `gpu/raster/text_backend/encode/cache/mod.rs:309` (`dies_at`): every run first encoded on one frame
  comes due on one frame, for as long as it is shown: 3,000 probes and re-files every 31st frame, and 6,000 releases in
  one frame after a page closes. Target: spread the deadline by `key.text.keep_spread()`, as the shaped buffers do.
  Cost: a zoom drag keeps rows 7.5 frames longer on average. Test: runs encoded on one frame fall due 31 frames later
  plus their own `keep_spread`, 0 to 15.
- [ ] **HOT-2** `ui/state/mod.rs:164`: each state store walks every removed widget, however few rows it holds: 150,000
  probes where a page of 10,000 nodes closes over 15 stores. Target: walk the smaller side. Test: rows a, b, c, d and a
  removed set of b, d and eight others: a and c stay; the same with b alone.
- [ ] **HOT-3** `animation/animation_map_typed.rs:175`, after SML-1: the sweep reads every row on every recorded frame,
  also where all were ticked. Target: `AnimationMapTyped` gains `pass: PassStamp` and `ticked: usize`, started again by
  the first tick of a pass and raised where a row's stamp moves; the sweep clears the map where `pass` is not the last
  one, and walks it only where `ticked` differs from the row count. Test: a
  and b ticked in frame 1; frame 2 ticks a twice: one row is left. Run `atomic/animation/cpu/steady` before and after,
  and drop the item if the count costs more than the sweep.
- [ ] **HOT-4** `cascade/engine.rs:418`, `layout/cache/measure_snapshot.rs:96`: two maps are filled with a known count
  and no reserve, about 11 rehashes in the frame a page of 10,000 nodes opens. Target: `reserve` after the `clear`.
- [ ] **DUP-3** `text/font_family.rs:51`, `primitives/effect/effect_name.rs:151`: one serde visitor written twice.
  Target: `InlineName::deserialize(deserializer, what)`. The refusal tests of both types hold it.
- [ ] **DUP-4** `closed_effect.rs:127`, `closed_fill/mod.rs:58`: the same match on whether a placed shape is empty.
  Target: `PlacedClosed::is_paint_empty(self)`.
- [ ] **DUP-5** `editable_label/mod.rs:256`, `drag_value/mod.rs:483`, after batch 6: the rule for when an inline editor
  is over is copied with its comment. Target: `TextEdit::is_over(ui, &TextEditResponse) -> bool` beside `in_session`,
  `pub(crate)`.
- [ ] **STR-5** `cascade/paint_rect.rs:60`: a comment says that the rect is clipped where the call does not clip.
  Target: "A run with no ink has no slack. `screen` is not clipped yet: a run just past the clip can still reach into it
  by its slack."

## Batch 17: Tests and benches

Files: the tests and benches named, `ps/clippy.toml`, `bench/fixture.rs`.

- [ ] **UTS-1** six tests that name the encoder or the composer run at `HarnessDepth::Record`, which builds no draw
  list: `widgets/scroll/tests/bars/cold_mount.rs:140, 166`, `widgets/tests/widget_core.rs:242`,
  `widgets/tests/theme_file_values.rs` (`render`), `ui/tests/oracle.rs:293`. Target: `HarnessDepth::Compose`; the scroll
  pair asserts that frames 1 and 2 have equal draw lists that are not empty, the border test one quad (**seen**: all
  pass at that depth, the slowest in 0.17 s).
- [ ] **UTS-2** `widgets/dock/tests.rs:750`: the table of corrupt files compares message text, so one case checks
  another error and `UnreachableSlots` is reached by none. Target: `load_err` returns `DockError<Tab>`, compared whole.
  New row: a layout of one group with a copy of it pushed behind gives `UnreachableSlots`. The `[1, 1]` case is "both
  children one slot".
- [ ] **TST-1** `text/bench.rs:28`: the drag and ellipsis benches step a quarter px, and the offer is floored to whole
  px, so three measured frames in four are cache hits. Target: `(40 + step % 256) as f32`, 192 prime frames, and an
  assertion that each step's key differs from the last. Its numbers do not compare with those before; note it in
  `docs/PERF.md`.
- [ ] **UTS-8** gaps. (1) 129 one-byte edits leave 128 undos, and all of them leave the first edit in the text. (2) A
  row table of 1100 ramps, all drawn but row 1050: the first decay expires 0, the second 1. (3) An overlay's barrier
  under a right and a middle click: `Dismissed`, and `None` under `Block`. (4) 16 passes give `Some(16)` statistics, 17
  `None`. (5) Eight screenshots queued, then `shot`: `PlayError::ScreenshotsFull`. (6) `press_fraction(20)` at (30, 10)
  in 100 x 40: (0.25, 0); with a band of 100, x is 0. (7) Each `default_*` of `Configurator` yields to an authored
  value. (8) `sub_instance_count` of 6120, 6144 and 10,000: 255, 256, 256. (9) `segments` of 0, 4, 1e6 and NaN: 1, 4,
  256, 256.
- [ ] **TST-2** `layout/cache/bench.rs`, `cascade/bench.rs`: cases do not check what their names claim, against
  `bench/mod.rs`. Target: the layout arms assert the restores of one cycle, derived from the fixture's tree; the
  cascade's counters become `BenchOnly`, and its cases assert that it ran, with no full rebuild and no abandoned pass.
- [ ] **TST-5, TST-6** `ps/tests/visual/fixtures/{widgets, clip}.rs`: the corner test takes a green leak for the
  background; and "draws only inside the clip" is held by a golden the gate skips. Target: `assert_px` with (20, 20, 26)
  at (0, 0) and black at the four other pixels; a gated `no_draw_kind_passes_a_rect_clip`, every pixel outside (20,
  20)..(220, 160) equal to the background, and (219, 27) painted.
- [ ] **UTS-3** `widgets/scroll/tests/zooming.rs:196, 208`: the second assertion holds for any code. Target: drop it,
  and compare the zoom with the product of the pinches.
- [ ] **UTS-4** five tests whose assertion does not reach their name: `tooltip/tests.rs:601` (assert the width, 300),
  `encoder/tests/visibility.rs:121` (a sense on the block), `scene/tree/tests/layers.rs:149` (compare ids and rects),
  `cold_mount.rs:117` (no thumb in frame 1), `damage/bench/sweep/tests.rs:848` (more than 0 kept frames).
- [ ] **UTS-5** exact values for loose ones: `text_edit/tests/align.rs:319` (caret 1), `text_edit/tests/theme.rs:345`
  (40), `ui/tests/ids.rs:337` (1), `damage/tests/transforms.rs:168, 214` (one table, damage (0, 0, 100, 50) for each
  dx).
- [ ] **WGC-6** `widgets/tests/widget_core.rs:182`: a test named for `id_salt` never calls it. Target: `id_salt("k")`
  twice is one id, `id_salt("j")` another.
- [ ] **UTS-7** `srgb_transfer/tests.rs:28` counts 925,826 inputs, not 450,000; `platform/macos.rs:409` waits 30 s, as
  its siblings do.
- [ ] **TST-3, TST-8** `gpu/resource/bench.rs`: the gaps are 1, 3, 7, 16, 64, and the doc says that the slopes and the
  bake of a folded row set `MERGE_GAP_ROWS`. Stale comments: `gradient.rs:18` ("the 256 soft rows a table holds before
  it evicts"), `frame/schedule/bench.rs:17`, `gpu/resource/bench.rs:164`.
- [ ] **TST-4** `ps/clippy.toml`: add `avoid-breaking-exported-api = false`, a base rule it says it holds.
- [ ] **TST-7** three `WholeFrames` and two timing loops written out. Target: `AlternatingClear` in `bench/fixture.rs`,
  and `settle_timestamps` and `device_time` in the image and curve benches.
- [ ] **UTS-6** pairs of tests over one scene, merged when their file is next changed: `damage/tests/transforms.rs:62`,
  `tooltip/tests.rs:341`, `effect/tests/painting.rs:547`, `animation/tests/spring.rs:464`, `driver/tests.rs:715`,
  `host_core/tests.rs:191`, `paint_sink/tests.rs:206`, `query_tracer/tests.rs:259`, `layout/cache/tests/reuse.rs:488`.

## Batch 18: Showcase

`palantir-showcase2` rebuilt the pages and the shell, and took the shot tool and the job as they were; the old crate
stays. So this batch holds what is in both, and what a new page must not copy.

- [ ] **SHW-3** `ps/src/shot/script.rs:337`: a shot's name is not checked: quotes land in the file name, `../x` leaves
  the folder and a second shot of one name overwrites the first. Target: `ShotName`, and
  `ParseErrorKind::DuplicateShot`. Test: `shot "whole window"` names `whole window`; a name used twice fails on line 2;
  `../x`, `a.diff` and `""` are `Bad`.
- [ ] **SHW-9** `ps/src/shot/{mod, script}.rs`: a script's size and wait have no bound, so a large window panics and a
  long wait runs for ever. Target: `ShotError::WindowTooLarge`, checked before the build; a wait of 60 s at most. Test:
  `wait 61s` is `Bad`, `wait 60s` is not.
- [ ] **SHW-10** `ps/src/shot/report.rs:14`: the report cuts the text a locator needs whole. Target: `widgets` prints
  all of it, the legend keeps the cut. Test: a text of 65 characters, whole in one, 48 and `…` in the other.
- [ ] **SHW-13** `ps/src/shot/tests.rs`: no test of `scroll-lines`, `TooLarge` or a probe's value. Rows:
  `scroll-lines "A" 0,-3`; `max-side 100` with a region of 50 x 10 at zoom 2 (100 x 20) and at zoom 3 (`TooLarge`, 150);
  `probe 1,1` is the page's background.
- [ ] **SHW-7** `ps/examples/reel/deck.rs:652`: the reel paints transparent scroll bars and still pays their gutter.
  Target: `.hidden_bars()`. Test: the canvas of the first slide is 1280 x 720.
- [ ] **SHW-12** `ps/src/error.rs:26` prints the library's name for the binary's; `ps/examples/reel/main.rs:84` leaves
  out three options; `deck.rs:569` gives a frame time of a fixture that is gone.
- [ ] **SHW-1, SHW-2, SHW-4, SHW-5, SHW-6, SHW-8, SHW-11** for the pages as they are rebuilt: fix them there, or in
  place if the old pages stay. A cube that adds up `GpuFrameCtx::dt` jumps by the whole rest when Spin is turned on (60
  s: 36 rad); its angle is a function of the `Ui` clock, `Spin { Still { angle }, Turning { from, since } }`, and the
  doc of `dt` says that it covers the frames sat out (**PUBLIC**, doc). Ctrl+Q closes one window with no question about
  unsaved changes: `Ui::request_close` for both windows, so one ask serves the chord and the title bar. The fake sync
  ends on a threshold and shows nothing under reduced motion: `MotionRole::Essential`, `SNAP` back, end on `settled`.
  Page state whose type has a `Default` goes through `Ui::with_singleton`, not a hashed string; the rows built from a
  value keep their ids. A menu rebuilt by hand is `Menu::below`. A stepper clamps both ends on each step. A mesh is kept
  in the page's state.

## Batch 19: On another system, or measured first

- [ ] **PLT-1, PLT-2** by hand, before and after: an app whose `Drop` sleeps 2 s (500 ms on Linux) and then writes a
  file. Windows: sign out, sign in, look for the file. GNOME, started from the launcher: log out, look for it.
- [ ] **WIN-1** by hand on Windows: an endless animation, the title bar held for 3 s and dragged. Does it move?
- [ ] **WIN-2** by hand on Wayland with an input method: a focused field, switch away and back, open the candidate list.
  Does it open at the caret? The same for a window that opens with a field focused.
- [ ] **WIN-3** by hand on macOS, on a US and a German layout: Option+Shift+`/` and Option+Shift+`7` fire a chord on the
  character that Shift types there, and Option+Shift+`e` one on `e`.
- [ ] **HOT-5** `gpu/wgpu_backend/mod.rs:465` (`ensure_pipelines`): the first rounded clip or shadow builds up to seven
  pipelines inside the frame that shows it. The time is not known. On a cold driver cache, time the first frame that
  adds one rounded clip and one shadow to a page of boxes, images and text. If it takes more than a refresh: build the
  clipped half of each pipeline in use, then the shadow's, one a frame after a frame that was on time, and keep the
  build on first use as the fallback. If not: state the cost in the doc of `ClipVariant`.
- [ ] **WINIT-2** `host/winit/window/system_facts.rs:191`: on macOS an animated maximize may store a size from its
  middle as the one to return to. Log each `Resized` with `isZoomed` through one zoom; if none reads false after the
  first step, delete this item. Target, if one does: `NormalRect { cur, before_run }`, the older one taken where a run
  of resizes ends maximized.
- [ ] **GPU bench assertions**: `cargo bench-once` on a machine with a GPU. CI runs the CPU cases alone, so no lane has
  run the blur, effect and clip counts since the damage and backdrop code changed.
