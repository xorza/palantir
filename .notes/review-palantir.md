# Review: palantir

The whole crate, its derive crate and its showcase, at `d378a4b33`. The review was reading and hand
traces, with some float arithmetic replayed in Python. Nothing was built, run or measured. So an
expected value below is derived by hand: a test that disagrees on its first run means the value is
derived again, not pasted. What only a run can settle is the first batch of the plan.

Paths are relative to `palantir/`; one that starts at a module (`widgets/…`, `gpu/…`) is under
`src/`, and `ps/` is `palantir-showcase/`. Item names such as `UI-1` are the plan's, and each has
one entry there.

- [Part 1: Proposal](#part-1-proposal): the causes, the target, the decisions
- [Part 2: Plan](#part-2-plan): 20 batches, 239 items

# Part 1: Proposal

The crate's shape is right and stays. No import runs against the stated module order, one derived
method alone has no caller that ships (CM-2), ownership is a tree with no cycle, and every shared
handle but two has a reason that holds. The target changes what some values *mean*, and gives a few
rules one owner. It moves no layer.

## Root causes

Ordered by what they cost a person using an app.

1. **A frame's reason is lost between the host and the runtime.** The host knows a wake came from a
   worker, a follow or a window shown again. The runtime decides alone whether a frame may skip the
   app, and is never told. So beside a spinner, `Waker::wake` can run a frame the app never sees. A
   setting written in the warmup, a font loaded by another window and a wake merged into a later one
   are lost the same way. (UI-1, SO-01, UI-3, UI-5, FR-2, WO7, HD-1)
2. **What damage compares is not what is painted.** The fingerprint of a rounded clip leaves out its
   corners and its unclamped rect. Debug marks stay on pixels nothing repaints. A material's fallback
   is judged by the draw it replaced. (DM-1, FR-3, SH-1, and DM-2 and SW8, whose oracle does not see it)
3. **A passing shortage is treated as a permanent one.** At four full pages an insert is refused
   though last frame's items could go, and the frame paints a hole. A drain moves one item back and
   forth for ever, as it compares counts its own move changes. (FR-1, GA-1, GA-2, GA-3, GP3, GF1, GF2, GF3)
4. **A byte in wrapped text names two places, and nothing says which.** Hit test, caret, selection
   and row motion each guess. Down sticks at a row break inside a word, Home and End swap in
   right-to-left text, and a double click takes the neighbor. (TX-1 to TX-4, WT3, WT7, WT8, WT9)
5. **Each editor decides for itself when an edit session ends and what counts as a commit.** The
   field's own menu ends the session, so Paste by mouse closes a drag value. Opening an editor can
   rewrite a value nobody touched. The color picker and the splitter commit gestures that changed
   nothing. (WT1, WT4, WT5, WT10, WT11, WT13, WR-1, WR-2, WS-4, WS-7)
6. **Input is read against the wrong moment or the wrong owner.** One frame's events are judged
   under a state another event of that frame changes. Focus passes through a barrier to what lies
   under it. A disabled or hidden overlay keeps half of its claims. (CI-1 to CI-4, CI-6 to CI-8, SC-1, SC-3,
   WO1, WO4, WR-3, WS-2, WS-6, PI-1)
7. **A place is read from last frame, or before an inner step moved it.** Nested scrolls pan to where
   a row was. An offset is clamped to a box that does not exist yet. A grid tells its parent a
   smaller least size than it takes. Color chips and handles sit where last frame's size puts them.
   (LA1 to LA5, WS-1, WS-5, WS-8, WS-10, WS-11, WO3, WO5, WR-5 to WR-7, PI-3)
8. **The window's facts have no owner and no unit.** Position, fill and monitor are asked at the
   wrong moments and mixed in three units, so a restored window reopens elsewhere. Two platform
   watches can act on a foreign message or report out of order. (HW-1 to HW-6)
9. **The harness does more than one frame at a time, and reads state that lags its own queue.** So a
   test or a script can click the wrong place, lose text or miss its picture. (HD-2 to HD-9)
10. **A shape computed in one frame of reference is read in another.** Turned shadows, icons and
    text, dash ends, sub-pixel boxes and the reflected gradient. (GP1, GP2, RF1 to RF3, PG1, PC-1, SH-3)
11. **A value is checked at some doors and not at others.** A bad brush, target, color, override or
    material fails far from the call that passed it, or in debug alone. (SH-2, PI-5, PC-2 to PC-4,
    PC-9, AP1, TH-7, TH-8, TH-11, WS-12)
12. **The theme promises contrast that its test does not measure.** The test holds a hand-written
    list of pairs, and the three recipes that miss their floor are not on it. (TH-1, TH-2, TH-4, TH-9)
13. **Checks that cannot fail.** A pixel oracle that never asks whether a frame was partial, a
    conversion test that compares an instruction with itself, a follow test over a copy of the loop,
    and 59 GPU tests no gate runs. (SW3, SW7, SW8, DU1, DU5, HW-8, HW-9, WR-9, CM-4, CM-6)
14. **One structure is written several times, or one file holds two.** The keyed slab of three pool
    tenants, the color-only pass, the theme walk, and three pairs of modules that import each other.
    (DU2, DU7, TH-10, WR-11, SH-4, MG1 to MG3)

An item no cause names is a fault of its own.

## Data structures

Only what the target adds or changes. A type a graph names and this section does not is kept as it
is. Rules, tests and call sites are in the plan item named in brackets.

### Frames and wakes

`src/ui/frame_runtime/`, `src/ui/window_frames/`, `src/ui/frame_report.rs` [UI-1, UI-5, FR-3, FR-4]

```rust
// frame_runtime/mod.rs
pub(super) enum FramePlan {
    PaintOnly,
    /// `leads` is whether the other windows follow this frame: it is false only where a follow is
    /// the frame's one cause.
    FullRecord { base: DamageBase, leads: bool },
}
pub(crate) struct FrameRuntime { /* as today, plus */ follow_requested: bool }
impl FrameRuntime {
    pub(crate) const fn request_follow(&mut self);
}

// frame_runtime/wake.rs
struct Wake { first: Duration, deadline: Duration, reasons: WakeReasons }
impl WakeReasons {
    pub(super) const fn has_real(self) -> bool;
}

// frame_report.rs: `FrameProcessing::ran_app` goes
pub(crate) struct RecordedFrame { /* as today, plus */ pub(crate) leads: bool }

// window_frames/present/
/// The debug marks the target's pixels still carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OverlayMarks { outlined: bool, dimmed: bool }
impl OverlayMarks {
    const fn outlives(self, overlay: DebugOverlayConfig) -> bool;
}
struct PresentFacts { strategy: PresentStrategy, capturing: bool, backbuffer_fresh: bool }
impl PresentFacts {
    fn path(self, plan: RenderPlan, promote_share: impl FnOnce() -> f32) -> PaintPath;
}
```

- `FrameRuntime` holds *why* a frame runs, through every frame a hidden or held window skips.
  `take_frame_plan` alone consumes the reason.
- A paint-only frame has no `leads`, so it cannot lead: the enum holds that.
- `Wake`: `deadline - first` is under one coalesce period, held by the merge rule. A wake is never
  late by more.
- `OverlayMarks` replaces `WindowFrames::target_outlined`, as `target_marks`.

`src/host/winit/`, `src/ui/resources/` [UI-1, FR-2]

```rust
// host/winit/window/mod.rs, moved to frame_present.rs by MG1
pub(super) enum FramePresent { Immediate, At(Instant), Idle }
impl FramePresent {
    pub(super) fn resolve(self, now: Instant) -> Self;
    pub(super) fn held_until(self, earliest_redraw_at: Option<Instant>) -> Self;
}

// host/winit/window_set/mod.rs
pub(super) trait Paced {
    fn next(&self) -> FramePresent;
    fn set_next(&mut self, next: FramePresent);
    fn follow(&mut self);
    fn request_redraw(&self);
    fn earliest_redraw_at(&self) -> Option<Instant>;
}
impl<W: Paced> WindowSet<W> {
    /// `frame` answers whether the other windows follow it; a skipped frame answers `false`.
    pub(super) fn run(&mut self, slot: WindowSlot, frame: impl FnOnce(&mut W) -> bool);
    pub(super) fn follow_all(&mut self);
}

// ui/resources/
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadEpochs { font: u32, effect: u32 }
impl UiResources {
    pub(crate) fn load_epochs(&self) -> LoadEpochs;
}
```

- `FramePresent` holds *when* a frame runs, and no reason. `Window::ask_frame` asks for a record and
  a frame, for each event whose reason is the window's own; `Window::follow` asks for a follow and a
  frame.

### GPU memory

`src/gpu/atlas/page_list/`, `src/gpu/backdrop/`, `src/gpu/surface/`, `src/gpu/wgpu_backend/`
[FR-1, GA-1 to GA-3, GF2, GF3]

```rust
// page_list/mod.rs
struct Dry { frame: u64, age: u64 }
struct ShelfDry { frame: u64, size: U16Vec2, age: u64 }
pub(crate) struct PageList { /* as today, but */ dry: Option<Dry> /* was `dry_frame` */, content: u64 }
struct Page { /* as today, but */ stalled: Option<u64> }
const PURGE_ROUNDS_MAX: usize = 2 * MAX_PAGES + 1;

impl PageList {
    fn evict_for(&mut self, size: U16Vec2, frame: u64, age: u64, evictions: &mut Evictions) -> u32;
}

// wgpu_backend/mod.rs
/// Whether a commit of the atlases also uploads the gradient rows.
enum RowUpload { Skip, Upload }
impl WgpuBackend {
    fn commit_atlases(&mut self, rows: RowUpload);
}

// surface/window_surface.rs, in place of `max_extent`
struct Extent { wanted: UVec2, max: NonZeroU32 }
impl Extent {
    const fn configured(self) -> UVec2;
}

// the render stream, `canvases: [Option<HeldCanvas>; 2]`
struct HeldCanvas { canvas: DamageCanvas, last_use: u64 }
impl RenderStream {
    pub(crate) fn expire_canvases(&mut self, frame: u64);
}
```

- `AtlasError::Full` now means one thing: what this display frame drew or pinned fills the pages. It
  holds because the last eviction pass runs with age 0.
- `PageList::content` moves where an item is placed or freed, or a page grows, and not by a drain. A
  stalled page is tried again exactly when it moved.
- `Extent::wanted` keeps the size the host asked for, so a better device gets it back.

`src/common/keyed_slab.rs`, new [DU2]

```rust
pub(crate) struct KeyedSlab<K, V> { slots: FxHashMap<K, SlabKey>, entries: GenSlab<Keyed<K, V>> }
impl<K: Copy + Eq + Hash, V> KeyedSlab<K, V> {
    pub(crate) fn len(&self) -> usize;
    pub(crate) fn contains(&self, key: &K) -> bool;              // #[cfg(test)], its callers are tests
    pub(crate) fn get(&self, key: &K) -> Option<&V>;
    pub(crate) fn get_mut(&mut self, key: &K) -> Option<&mut V>;
    /// Files `value` under `key`, which must be absent.
    pub(crate) fn insert(&mut self, key: K, value: V) -> &mut V;
    /// [`Self::insert`] of the value `make` builds from its slot; nothing is filed where it fails.
    pub(crate) fn try_insert_with<E>(&mut self, key: K, make: impl FnOnce(u32) -> Result<V, E>) -> Result<&mut V, E>;
    pub(crate) fn remove(&mut self, key: &K) -> Option<V>;
    /// Drops the entry in `slot` if `is_gone` still names its value.
    pub(crate) fn remove_slot_if(&mut self, slot: u32, is_gone: impl FnOnce(&V) -> bool) -> Option<(K, V)>;
    pub(crate) fn retain(&mut self, keep: impl FnMut(&K, &mut V) -> bool);
    pub(crate) fn values(&self) -> impl Iterator<Item = &V>;     // #[cfg(test)], its callers are tests
}
```

- The map and the slab agree, held by the type alone. `RasterAtlas`, `CutoutPlacements` and
  `Backdrops` each hold one, and their about ten `expect`s for the pair go.

`src/gpu/resource/color_pass.rs`, new [DU7]

```rust
/// Begin a pass over `view` alone that stores what it draws.
pub(crate) fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'e>;
```

### Text positions

`src/text/text_pos.rs`, new [TX-1]

```rust
/// Which of its two places a byte at a soft wrap or a direction change names, as Flutter's `TextAffinity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TextAffinity {
    /// After the character before it: the end of the upper row.
    Upstream,
    /// Before the character after it: the start of the lower row.
    #[default]
    Downstream,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextPos { pub(crate) byte: usize, pub(crate) affinity: TextAffinity }

impl TextPos {
    pub(crate) const fn upstream(byte: usize) -> Self;
    pub(crate) const fn downstream(byte: usize) -> Self;
}
```

`src/text/probe/text_row.rs`, new, private to `probe` [TX-1]

```rust
/// One visual row and the bytes of its hard line it shows.
pub(super) struct TextRow<'b> { pub(super) run: LayoutRun<'b>, pub(super) bytes: Range<usize> }

/// One grapheme where the row draws it.
pub(super) struct PlacedGrapheme { bytes: Range<usize>, x: f32, width: f32, rtl: bool }

impl PlacedGrapheme {
    fn leading_x(&self) -> f32;   // rtl: x + width, else x
    fn trailing_x(&self) -> f32;  // rtl: x, else x + width
}

impl<'b> TextRow<'b> {
    pub(super) fn new(run: LayoutRun<'b>) -> Self;
    pub(super) fn for_each_grapheme(&self, visit: impl FnMut(PlacedGrapheme));
    pub(super) fn caret_x(&self, index: usize, affinity: TextAffinity) -> f32;
    pub(super) fn hit(&self, x: f32) -> TextPos;   // `byte` is an index into the hard line
}
```

`src/text/probe/mod.rs` [TX-1]

```rust
impl TextProbe<'_> {
    pub(crate) fn caret(&self, pos: TextPos) -> Caret;
    pub(crate) fn hit(&self, point: Vec2) -> TextPos;
    /// The bytes of the visual row `pos` sits on, without the blanks its wrap dropped.
    pub(crate) fn row_range(&self, pos: TextPos) -> Range<usize>;

    pub fn caret_at(&self, byte_offset: usize) -> Caret { self.caret(TextPos::downstream(byte_offset)) }
    pub fn byte_at(&self, pos: Vec2) -> usize { self.hit(pos).byte }
}
impl Shaped<'_> {
    fn row(&self, cursor: cosmic_text::Cursor, affinity: TextAffinity) -> TextRow<'_>;
}
```

- A `TextPos` always states its side: there is no `From<usize>`. The public `caret_at` and `byte_at`
  are sugar over `caret` and `hit`.
- `TextRow` is the one place that says where a grapheme sits, so hit, caret and selection agree.

`src/text/cosmic/glyph_ink.rs` [TX-6]

```rust
// src/text/cosmic/glyph_ink.rs
pub(super) struct RunInk { pub(super) block: Spacing, pub(super) line: LineOverhang }
/// The most any line's ink passes its own box, in logical px.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LineOverhang { pub(crate) above: f32, pub(crate) below: f32 }
```

`src/widgets/text_edit/` [TX-1, WT9]: `EditState::caret`, `GoalColumn::caret`, `Shown::caret`,
`GeometryInput::caret`, `ViewUpdateInput::caret` and `ViewState::last_followed_caret` are `TextPos`.
`Composition` gains `at: usize` and

```rust
/// What the last pass painted over `text`, while a composition showed in it.
pub(super) fn painted_over(&self, text: &str) -> Option<&str>;
/// The buffer position a hit on that run names; inside the preedit, where it is spliced.
pub(super) fn buffer_pos(&self, shown: TextPos) -> TextPos;
```

### Edit sessions and commits

`src/widgets/text_edit/` [WT1, WT5]

```rust
impl TextEdit<'static> {
    /// Whether the field `id` is in an edit session: it holds the focus, or its edit menu is open.
    pub(crate) fn in_session(ui: &Ui, id: WidgetId) -> bool { ui.focus() == Some(id) || Menu::is_open(ui, id) }
    /// Take the focus from the field and its menu, and close the menu: the field's next pass ends the session and commits.
    pub(crate) fn blur(ui: &mut Ui, id: WidgetId);
    /// Drop the session of a field its wrapper stops recording: closes its menu, `view.last_pass = SessionPass::default()`,
    /// `commit_pending = false`. Mints no row.
    pub(crate) fn forget_session(ui: &mut Ui, id: WidgetId);
}
```

```rust
// view_state.rs, in place of `FocusPass` and `FocusEdges`
struct SessionPass { held: bool, frame: u64 }
struct SessionEdges { /* as `FocusEdges` */ }
// input_pass.rs, in place of `is_focused`
struct InputPass<'a> { /* as today, but */ in_session: bool, takes_keys: bool }
```

- One answer to "is this field still edited", asked by the field and by both widgets that wrap it. A
  field's own menu is part of its session.

`src/widgets/drag_value/mod.rs` [WT4, WT11, WT13]

```rust
enum DragValueState {
    #[default] Idle,
    Scrubbing(Scrub),
    Opening { restore: Option<Num> },   // WT13
    Editing(Draft),
    Canceling { restore: Num },
}
/// An open editor's text and the value it is an edit of.
struct Draft {
    buffer: String,
    /// What Escape restores and a commit is a change from; follows the bound value until the first edit.
    base: Num,
    typed: bool,
}
impl Draft { fn of(value: &BoundNum<'_>) -> Self }   // edit_string(), stored(), false
```

- `Draft::base` follows the bound value until the first edit. A commit is a value that differs from
  it, so an untouched editor writes nothing and commits nothing.

`src/widgets/color_picker/mod.rs` [WR-1, WR-2]

```rust
struct PickerState { coords: ColorCoords, written: Option<RgbaF32>, settled: Settled, history: History }
/// The color and axes the last commit or outside edit left: what a commit is a change from, and what a canceled channel edit restores.
#[derive(Clone, Copy, Debug, Default)]
struct Settled { color: RgbaF32, coords: ColorCoords }
fn apply(state: &mut PickerState, color: &mut RgbaF32, writes: Writes) -> PanelEdits;
```

`src/widgets/splitter/` [WS-4, WS-7, WS-13]

```rust
struct SplitterState { drag: Option<SeamDrag>, sync: Option<PendingSync> }
/// A live drag: the seam's center where it latched, and the size it found.
struct SeamDrag { from_px: f32, start: SplitSize }
/// The arranged size is due on the next record; a key or a reset commits it there if it differs from `commit_from`.
struct PendingSync { commit_from: Option<SplitSize> }
```

- `AxisKeys::SPLITTER_X` and `SPLITTER_Y` join the key maps in `axis_keys.rs`.

### Focus, keys and overlays

`src/input/`, `src/cascade/` [CI-1, CI-2, CI-3, CI-9]

```rust
// input/pointer.rs, in place of `under_pointer`, `scroll_targets`, `pinch_target`
pub(super) struct Pointer { pos: Option<Vec2>, targets: HitTargets, /* the rest as today */ }
impl Pointer {
    /// The buttons whose press latched a drag.
    pub(super) fn move_to(&mut self, p: Vec2) -> [bool; PointerButton::COUNT];
}
// input/mod.rs, one field `policies` of `Input`
#[derive(Clone, Copy, Debug, Default)]
struct Policies { focus: FocusPolicy, input: InputPolicy }
// input/focus.rs
impl Focus {
    pub(super) fn press(&mut self, next: Option<WidgetId>, pressed: Option<WidgetId>, cascade: &Cascade);
}
pub(super) struct FocusEntry { within: WidgetId, end: TabEnd, cause: FocusCause }
// cascade/mod.rs: derives `PartialEq, Eq`
impl HitTargets {
    pub(crate) const fn any(self) -> bool;
}
impl Cascade {
    /// `None` when `id` is absent or its root is invisible.
    pub(crate) fn root_of(&self, id: WidgetId) -> Option<&RootRow>;
}
```

`src/scene/`, `src/ui/`, `src/widgets/` [SC-2, SC-3, WO1, WO2, WO4, WR-3, WS-2]

```rust
// scene/tree/recording_scratch.rs
pub(crate) struct PendingRoot { placement: Placement, layer: Layer, inherited: Inherited }
impl RecordingScratch {
    pub(crate) fn inherited(&self) -> Inherited;
}
// scene/node/id_recipe.rs, moved to scene/id_recipe.rs by SC-8
pub(crate) enum IdKind { Auto, Salt, Verbatim }
// ui/mod.rs, all crate-private
impl Ui {
    pub(crate) fn recording_inherited(&self) -> Inherited;
    pub(crate) fn barrier_response(&self, id: WidgetId) -> Response;
    pub(crate) fn move_focus_by_key(&mut self, id: WidgetId);
    pub(crate) fn enter_focus_by_key(&mut self, within: WidgetId, end: TabEnd);
}
// widgets/popup: a private field, set by `Menu::dressed`
pub struct Popup<'a> { /* as today, plus */ arrow_entry: Option<MenuLanding> }
// widgets/menu_bar/mod.rs
fn carries_focus(ui: &Ui, titles: &[WidgetId], from: WidgetId) -> bool;
// widgets/tooltip/mod.rs, the singleton
enum LastTooltip { Shown(WidgetId), HiddenAt(Duration) }
// widgets/dock/dock_view.rs, a row under the dock's id
struct DockFocus { seen: TabGroupId }
```

- A root that is invisible has no `RootRow`, so it is no dialog, no Tab domain and holds no focus to
  give back. A root that is disabled keeps its row, and its claim on the keys where it blocks.
- An arrow enters a menu in the menu's own code, not in the shared traversal, so `Input` knows no menus.

### Layout, scroll, tabs and dock

[LA1 to LA5, WS-1, WS-3, WS-5, WS-8, WR-5 to WR-7]

```rust
// layout/drivers/grid/grid_axis.rs, in place of `floor_non_fill`
impl GridAxis {
    pub(super) fn floor(self, content_min: &[f32], sizes: &[f32]) -> f32;
}
// primitives/layout/offer.rs
/// `from` as an offer that holds at `offer`: an answer measured at an offer holds there.
pub(crate) const fn held_at(from: f32, offer: f32) -> f32;
// primitives/layout/grid_def/mod.rs, moved to scene/tree/ by MG8
impl GridDef {
    pub(crate) const fn is_empty(self) -> bool;
}

// widgets/scroll/viewports.rs, new, in place of `FocusedScroll`
pub(super) struct Viewports { frame: u64, cur: Vec<Viewport>, last: Vec<Viewport> }
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport { pub(super) id: WidgetId, pub(super) frame: ScrollFrame, pub(super) band: PanBand }
impl Viewports {
    /// Notes a scroll before its body. The first note of a new `render_frame` turns `cur` into `last`;
    /// a second pass drops the rows from this id on.
    pub(super) fn note(&mut self, render_frame: u64, viewport: Viewport);
    pub(super) fn innermost(&self, ui: &Ui) -> Option<WidgetId>;
}
// widgets/scroll/mod.rs, private to the folder
/// What a scroll authored that its geometry needs, and nothing measured.
#[derive(Clone, Copy, Debug)]
struct ScrollFrame { axes: ScrollAxes, reserve: Spacing, padding: Spacing, content_margin: Spacing, bar_thickness: f32, min_thumb: f32 }
impl ScrollFrame {
    /// The geometry of scroll `id` now: last frame's boxes, and the offset and zoom its state holds.
    fn measure(self, ui: &Ui, id: WidgetId) -> ScrollGeometry;
}
impl ScrollGeometry {
    fn bounds(&self) -> Option<ScrollBounds>;
}

// widgets/tabs/tab_carry.rs, in place of `end_if_gone` and `release`
impl<K: Copy + PartialEq> TabCarry<K> {
    pub(crate) fn follow(&mut self, drag: impl FnOnce(K) -> Drag) -> Option<K>;
}
// widgets/tabs/tab_strip.rs
struct StripState { carried: TabCarry<TabKey>, shown: Option<TabKey> }

// primitives/paint/image/image_placement.rs
pub(crate) enum ImagePlacement {
    Fit(Fit),
    Tile { offset: Vec2, scale: Vec2 },
    /// One repeat covers `size` logical px from the rect's top left.
    TileOf { size: Vec2 },
}
impl ImagePaint {
    pub(crate) const fn tile_of(self, size: Vec2) -> Self;
}
// primitives/color
impl RgbaF32 {
    pub(crate) const fn over(self, under: Self) -> Self;
}
// widgets/checkerboard.rs: `Chip` and `paint_chip` go
impl Checkerboard {
    pub(crate) fn paint(&self, ui: &mut Ui, shape: RectShape);
}
// widgets/value_area.rs; in `AreaValue`, `marker` becomes these two and `underlay` loses its size
/// Fractions of the area from its top left.
pub(crate) enum HandleAt { Across(f32), Point(Vec2) }
pub(crate) trait AreaValue {
    fn underlay(&self, _ui: &mut Ui, _theme: &ColorPickerTheme) {}
    fn handle_at(&self) -> HandleAt;
    fn handle(ui: &mut Ui, theme: &ColorPickerTheme);
}
```

- A scroll notes itself before its body, so an outer row stands before its inner ones. Both lists
  are reused and allocate nothing when warm. A row holds what was authored; boxes and offsets are
  read when it is used, so no row is a frame late.
- A scroll with no measured box has no bounds: its geometry answers `Option<ScrollBounds>`, so an
  offset cannot be clamped to a box that is not there.
- Checker and handles are placed by layout and by the tile, so no size is read from last frame.

### The windowed host

`src/host/winit/window/system_facts.rs`, new [HW-1 to HW-4]

```rust
/// Where the window is and what it fills, asked of the windowing system. A trait so the cache runs on a test's window, as `Paced` does for pacing.
pub(super) trait FactsSource {
    /// The frame's top-left in the unit the desktop places windows in.
    fn pos(&self) -> Option<IVec2>;
    fn fill(&self) -> ScreenFill;
    fn monitor(&self) -> Option<MonitorFacts>;
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ScreenFill { pub(super) maximized: bool, pub(super) fullscreen: bool } // both can hold on macOS; `is_normal()`
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MonitorFacts { pub(super) area: MonitorArea, pub(super) refresh_millihertz: Option<NonZeroU32> }
/// The rect the window returns to: at its last frame neither maximized nor full screen, or what it opened with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct NormalRect { pub(super) pos: Option<IVec2>, pub(super) inner_size: Size } // logical, divided at its own scale
enum Stale { Fresh, Fill, All }
pub(super) struct SystemFacts { held: Option<Held>, stale: Stale, normal: Option<NormalRect> } // Held { pos, fill, monitor }
impl SystemFacts {
    pub(super) const fn new(normal: Option<NormalRect>) -> Self;
    pub(super) const fn invalidate(&mut self);   // All; keeps `held`
    pub(super) const fn note_resized(&mut self); // Fresh -> Fill
    pub(super) fn read(&mut self, source: &impl FactsSource, inner: UVec2, scale: SystemScale, minimized: bool) -> FrameFacts;
}
pub(super) struct FrameFacts { pub(super) placement: WindowPlacement, pub(super) restored_size: Option<Size>, pub(super) refresh_millihertz: Option<NonZeroU32> }
```

Each platform file (`macos.rs`, `windows.rs`, `linux.rs`, `other.rs`):

```rust
/// winit's physical px in one unit of the space the desktop places windows in, at `scale`.
pub(super) const fn desktop_unit(scale: f64) -> f64;  // macOS: scale; others: 1.0
/// The winit position that opens a window's frame at `at`.
pub(super) fn frame_position(at: IVec2) -> Position;   // macOS: LogicalPosition(x, y + title bar height); others: PhysicalPosition
```

- `SystemFacts` is the only reader of position, fill and monitor. It asks nothing while the window is
  minimized. `NormalRect` is written only while the window fills nothing, so a maximized place cannot
  be kept as the one to return to.
- `CreatedWindow { window: Arc<WinitWindow>, normal: Option<NormalRect> }` is what
  `native::create_window` returns. `WindowFacts::restored_size` is a logical `Option<Size>`.

`src/host/winit/platform/` [HW-5, HW-6]

```rust
// windows.rs; `WindowHandle` and its `unsafe impl Send` go
struct SystemWatch { thread_id: Arc<Handoff<u32>>, thread: Option<JoinHandle<()>> }
// macos.rs
struct ObserverIvars { reporting: Mutex<()>, on_change: /* as today */ }
```

### Harness and driver

[HD-2, HD-5 to HD-7, HD-10, AP2]

```rust
// host/harness/mod.rs
impl Harness {
    /// Exactly one frame at the clock's time. `drive` moves the clock, then calls it.
    fn run_frame(&mut self, app: &mut impl App) -> RecordedFrame;
}
impl WindowLog {
    fn new() -> Self; // `Harness::WINDOW` open; the derived `Default` goes
}
// input/mod.rs
impl Input {
    pub(crate) fn pointer_pos_after_held_input(&self) -> Option<Vec2>;
    pub(crate) fn is_queue_full(&self) -> bool;
}
// driver/play.rs
const TYPED_AT_ONCE: usize = MAX_HELD / 4;
```

`src/driver/error.rs`, `src/driver/locator.rs` [AP2, public]

```rust
/// Why a place found nothing, without the locator, which `Locator` adds.
#[derive(Clone, Debug, PartialEq)]
pub enum LocateMiss {
    NotFound { nearest: Vec<String> },
    OffScreen,
    /// The app's own reason, for a person to read.
    Refused { reason: String },
}
impl LocateMiss {
    pub fn not_found(wanted: &str, candidates: impl Iterator<Item = impl AsRef<str>>) -> Self;
}
// trait Locate
fn find_all(&self, app: &A, ui: &Ui, out: &mut Vec<Found>) -> Result<(), LocateMiss>;
```

`LocateError` gains `Refused { locator: String, reason: String }`.

### Values, theme and shapes

`src/clipboard/clipboard_state.rs` [PI-4]

```rust
struct ClipboardState { primary: Option<Primary>, held: Option<Held>, refusal_logged: bool }
/// What palantir holds because the system does not.
struct Held { content: OwnedContent, primary_then: Option<String> }
enum OwnedContent { Text(String), Image(Image) }
```

`src/theme/focus_ring.rs` [TH-2, public]

```rust
pub struct FocusRingTheme {
    pub color: RgbaF32,
    pub width: f32,
    /// A second band inside the first, so the ring shows on a control filled with
    /// [`Self::color`]. [`Border::NONE`] draws one band.
    pub inner: Border,
}
// from_parts
color: p.border_focused, width: m.stroke.line, inner: Border::new(p.on_accent, m.stroke.hairline)
```

`src/text/run.rs` [AP6, public]

```rust
/// `text` in `font` on one line, left-aligned and unbounded, as `Shape::text` starts.
pub const fn new(text: &'a str, font: GlyphFont) -> Self;
pub const fn with_wrap(self, wrap: TextWrap) -> Self;
pub const fn with_align(self, align: Align) -> Self;
pub const fn with_max_width(self, max_width: f32) -> Self;
```

[PI-2, PC-2, PC-3, AP7, TH-4, SH-1, SH-4, WR-11]

```rust
// animation/animation_row.rs
struct AnimationRow { /* as today, plus */ pub(super) shown: bool }
// primitives/paint/image/png_rgba.rs
pub(crate) fn decode(bytes: &[u8], out: &mut Vec<u8>, max_bytes: usize) -> Result<UVec2, png::DecodingError>;
// effect/error.rs, public: one case more
pub enum EffectError { /* as today, plus */ Override { name: String } }
// primitives/geometry/rect/mod.rs, public; `square_about` goes
impl Rect {
    pub const fn from_center_size(center: Vec2, size: Size) -> Self;
}
// theme/palette.rs
impl Palette {
    pub(crate) fn accent_wash(&self, grounds: &[RgbaF32], most: u8) -> RgbaF32;
}
// shape/record: set by `push_record`
struct AddedSlot { /* as today, plus */ reads_time: bool }
impl ShapeRecord {
    pub(crate) const fn reads_time(&self) -> bool;
}
// shape/; `CurvePath` goes
pub struct CurveShape { pub(crate) bezier: CubicBezier, pub(crate) placement: PointPlacement }
impl CubicBezier {
    pub(crate) const fn of_line(a: Vec2, b: Vec2) -> Self;
    pub(crate) const fn of_quadratic(q: QuadraticBezier) -> Self;
    pub(crate) const fn is_point(self) -> bool;
}
// widgets/toggle_row/mod.rs; `ToggleFace::slot` goes
pub(crate) struct ToggleRow<'a> { widget: Widget, label: TextInput<'a> }
impl ToggleRow<'_> {
    pub(crate) fn show<F: ToggleFace>(self, ui: &mut Ui, slot: &ToggleTheme, face: F, glyph: impl Glyph)
        -> /* as today */;
}
```

### Painting geometry

[DM-1, GP1, PC-1]

```rust
// scene/tree/mod.rs: the one definition, read by the cascade and the encoder
impl Tree {
    pub(crate) fn rounded_corners(&self, node: NodeId, rect: Rect) -> Option<Corners>;
}
// cascade/engine.rs: `mask` unclamped, in screen px
fn rounded_within(self, mask: Rect, corners: Corners) -> ContentHash;
// cascade/paint_rect.rs
struct PaintRectCtx { /* as today, plus */ own_clip: ContentHash }
// renderer/render_buffer/shape_header.rs
pub(crate) fn own_shaded_rect(&self) -> Rect;
pub(crate) fn to_own_frame(&self, surface: Rect) -> Rect;
```

```wgsl
// effect/stock/glass.wgsl, built once by glass_lens(params), each field coerced as Lens::coerce does
struct GlassLens { bezel: f32, thickness: f32, index: f32, dispersion: f32, highlight: f32 }
```

## Ownership graph

One thread owns the whole frame, and no lock is taken in it. Every line is the target; `(new)`
marks what it adds, and what a line does not say is unchanged.

```text
main thread
WinitHost<T>
├─ owns EventLoop, HostPhase<T>  Bootstrap | Failed | Running(Box<WinitRuntime<T>>)
├─ owns HostHandle<T>
│  ├─ channel EventLoopProxy → main thread (winit's queue; Repaint held to one a window by WakeLatch)
│  └─ shared Arc<FrameLog>
└─ WinitRuntime<T>                     drops in this order: app, surfaces, core, windows, handle, system
   ├─ owns app: T
   ├─ owns SurfaceManager
   │  └─ shared Arc<dyn InstanceDisplay>
   ├─ owns HostCore
   │  ├─ owns HostCpu
   │  │  ├─ shared UiResources = Rc<SharedResources>
   │  │  │  └─ owns TextShaper, ImageRegistry, IconRegistry, EffectRegistry, SharedDevice,
   │  │  │          Clipboard { ClipboardState { primary, held: Option<Held> (new) } },
   │  │  │          AppSettings, WindowDirectory
   │  │  ├─ owns Frontend { Encoder, Composer, RenderBuffer }
   │  │  └─ owns RenderOwners
   │  └─ owns HostDevice
   │     ├─ owns BackendSpec ─ shared Rc<WgpuImageStore>
   │     └─ owns WgpuBackend           rebuilt whole after a device loss
   │        ├─ owns Gpu ─ shared DeviceHealth(Arc<AtomicBool>)
   │        ├─ owns AtlasPool { a PageList a format { dry, content (new) }, RowTable, moves }
   │        ├─ owns AtlasTextures, RowTexture, UploadStaging, DisplayFrames, pipelines, WgpuEffectStore
   │        ├─ owns TextBackend, IconBackend ─ RasterAtlas<K> ─ KeyedSlab<K, AtlasSlot> (new)
   │        ├─ owns CutoutPlacements ─ KeyedSlab<CutoutKey, PlacedTable> (new)
   │        ├─ owns Backdrops ─ KeyedSlab<ResultKey, Kept> (new)
   │        │      each value: handle AtlasHandle → AtlasPool, its generation tells a stale one
   │        └─ shared Rc<WgpuImageStore>
   ├─ owns loads: LoadEpochs (new)
   ├─ owns WindowSet(Vec<Window>)
   │  └─ Window
   │     ├─ shared Arc<WinitWindow>, owns WindowSurface { Extent (new) }
   │     ├─ owns next: FramePresent, PresentSchedule, Visibility, Translator, RealtimeClock, RemoteEnd
   │     ├─ owns facts: SystemFacts (new)
   │     └─ owns WindowFrames
   │        ├─ owns Ui
   │        │  ├─ owns Forest { a Tree a plane, RecordStore, SeenIds, RecordingScratch a plane }
   │        │  ├─ owns Input { Arranged { Layout, Cascade }, Pointer { targets: HitTargets (new) },
   │        │  │              Keyboard, Ime, Focus, Scopes, Watches, InputQueue, Policies (new) }
   │        │  ├─ owns Memory: rows by (WidgetId, type)
   │        │  │      Viewports, LastTooltip (singletons, new), StripState, DockFocus (new),
   │        │  │      SplitterState, DragValueState, TextEditState, PickerState, ScrollState, ..
   │        │  ├─ owns WindowTheme ─ shared Rc<Theme>
   │        │  ├─ owns FrameRuntime { wakes, repaint_requested, follow_requested (new) }
   │        │  ├─ owns OverlayStack, HostSeam { Waker }
   │        │  └─ shared UiResources
   │        ├─ owns LayoutEngine { LayoutScratch, TextSystem, MeasureCache }
   │        ├─ owns CascadeEngine, DamageEngine, DamageBase, target_marks: OverlayMarks (new)
   │        ├─ owns BackdropCaptures, ScreenshotLane
   │        └─ owns RenderStream { Backbuffer, [Option<HeldCanvas> (new); 2], CutoutPlan, GpuTimings }
   └─ owns SystemFollow ─ owns SystemWatch ─ the platform thread below

threads
├─ palantir-fonts    owns FontScan; moves its FontSystem back through join, before the first record
├─ palantir-system   Windows: shared Arc<Handoff<u32>> (new: its thread id), stopped by a thread message,
│                    joined in drop. Linux: shared Arc<Stop>, ends itself after `Stop`
├─ palantir-power    macOS: shared Retained<PowerSaverObserver> { reporting: Mutex<()> (new) }, joined in drop
└─ app threads       hold HostHandle, Waker clones
   every one of them reaches the main thread through EventLoopProxy alone; a first report and a
   remote's answer come back over sync_channel(1), with a time limit

OffscreenHost, Harness                 no surface, no schedule, no visibility
├─ owns HeadlessWindow { HostCpu, WindowFrames, shared Arc<WakeSignal> }
├─ owns HostDevice                     Harness: only at `HarnessDepth::Gpu`
└─ Harness owns [Option<PressOrigin>; N], last_press, time, WindowLog
```

Widgets own their `Widget` by value and borrow theme slots and bound values from the caller for one
`show`. `LayoutPass`, `IntrinsicPass`, `PlaneWalk`, `TreeSink`, `Editor`, `InputPass` and the driver's
`HarnessSession` are borrows for one call and own nothing.

### Every shared case in shipped code

Two change; the rest stay, each because no single owner can exist. Searched by text for `Rc`, `Arc`,
`Weak`, `RefCell`, `Cell`, `Mutex`, `RwLock`, `OnceLock`, `LazyLock`, atomics, `static`,
`thread_local` and channels. There is no `Weak`, no `RwLock` and no `thread_local`.

#### Single-thread sharing

| Site | Holders, life | Mutated by; failure reachable? | Verdict |
|---|---|---|---|
| `ui/resources/mod.rs:31` `Rc<SharedResources>` | HostCpu, each window's Ui; host life | parts through their own cells | keep; settled, reason in its doc |
| `ui/resources/app_settings.rs:21-37` 8 × `Cell` | in SharedResources | any window or the host; Copy values, no borrow to panic | keep: N windows write one setting |
| `ui/resources/shared_device.rs:10-11` 2 × `Cell` | in SharedResources | device attach only | keep |
| `window/window_directory/mod.rs:14` `RefCell<Vec<WindowToken>>` | in SharedResources | WindowFrames new and drop; borrow per call | keep |
| `ui/theme_pair.rs:11-12`, `ui/theme_transition.rs:19,28-30`, `ui/window_theme/mod.rs:50-129`, `ui/mod.rs:198-257` `Rc<Theme>` | window's pair, a transition's ends and spares, the app | `Rc::make_mut`, so no holder sees a write | keep; settled: too costly to copy |
| `Rc::clone(ui.theme())` at 22 sites in 21 widget files (grid, value_area, tabbed_view, tab_strip, editable_label, popup, tooltip, panel, color_picker, color_swatch, color_button, radio_group, segment_option, expander, menu, menu_separator, menu_bar, combo_box, modal, toggle_row, dock_view) | one `show` | immutable | keep: the look is read while `&mut Ui` records; a count, no allocation |
| `widgets/gpu_view/mod.rs:65-66`, `gpu/gpu_paint/gpu_paint_ref.rs:11,14` `Rc<RefCell<dyn GpuPaint>>` | app, and Ui's store until the view leaves | app in record, `paint_gpu_views` in upload, after record returned; panics only if the paint borrows itself, documented | keep: the app owns the state, the host calls it later |
| `host/host_core/mod.rs:31`, `host/host_device.rs:38`, `gpu/wgpu_backend/mod.rs:155`, `backend_resources.rs:15`, `image_registry/mod.rs:29,33` `Rc<WgpuImageStore>` / `Rc<dyn ImageStore>` | backend, its spec, registry, each image token | see next row | keep: a handle's drop frees its texture from app code |
| `gpu/resource/wgpu_image_store.rs:31` `RefCell<Option<AttachedStore>>` | the store | attach, write, free; read refs only inside `render_runs`, where no app code runs; GpuPaint callbacks run before any is taken | keep; no reachable panic |
| `image_registry/image_handle.rs:17,26` `Rc<ImageToken>`, `Cell<u32>` | app's clones | upload bumps the generation; last drop frees | keep: RAII handle |
| `icons/icon_set.rs:21` `Rc<IconSetToken>` | app's clones | last drop queues the slot | keep: RAII handle |
| `icons/icon_registry/mod.rs:16,50` `Rc<IconTable>` | slot, token, a rasterizer's `get` | immutable | keep: read with no registry borrow held |
| `icons/icon_registry/mod.rs:17,73` `Rc<RefCell<Inner>>` | registry, IconBackend, each token | register, token drop, `drain_released`, whose `borrow_mut` spans the backend's `forget_sets` and atlas `forget`; neither drops a token | keep |
| `effect/effect_registry.rs:34,37` `RefCell<Effects>`, `Cell<u32>` | in SharedResources | want and load; `reach` fn pointers run under a shared borrow and capture nothing | keep |
| `text/shaper.rs:27,34,35` `Rc<Shared>{RefCell<ShaperInner>, Cell<u32>}` | SharedResources, layout, text backend, app, a second host | per call; the public `glyphs()` lease documents its panic | keep; settled: two hosts may share a shaper |
| `text/family_keys.rs:31` `Rc<RefCell<Table>>` | measure, each record store | per call | keep: one intern table, many writers |
| `clipboard/mod.rs:21` `Rc<RefCell<ClipboardState>>` | SharedResources, the app's handles | per call, no callback inside | keep |
| `renderer/frontend/composer/occlusion_pruner.rs:39`, `rect_grid/mod.rs:45` `TestOnly<Cell<u32>>` | test counters | zero-sized outside tests | keep |

#### Cross-thread

| Site | Holders, life | Ordering, lost wake, deadlock | Verdict |
|---|---|---|---|
| `window/waker.rs:16` `Arc<dyn Fn + Send + Sync>` | Ui, app workers | calls out, no lock | keep: outlives a window on any thread |
| `host/winit/wake_latch.rs:11` `Arc<AtomicBool>` | waker, in-flight event | AcqRel swap both sides, lowered before the frame; no lost event | keep |
| `host/wake_signal.rs:13-14` `Mutex<bool>` + `Condvar`, `host/headless_window.rs:39` `Arc` | headless window, its wakers | predicate loop, set under the lock; no lost wake | keep |
| `host/winit/handle.rs:23` `Arc<FrameLog>`, `frame_log.rs:16,18` `Mutex<Windows>` + `Condvar` | every handle and remote | predicate loop; cleared when `run` ends, so no waiter hangs; no second lock taken inside | keep |
| `host/winit/handle.rs` `EventLoopProxy` | as above | winit's channel | keep. The mpsc arm at `:31` is test-only |
| `host/winit/user_event.rs:93-96`, `remote/mod.rs:219-220` `sync_channel(1)` + `Arc<AtomicBool>` given up | one ask: remote thread and event | one answer, capacity 1, never blocks; Release and Acquire suffice (Relaxed would do) | keep |
| `host/winit/system_follow.rs:97` `sync_channel(1)` | first report | receiver waits 100 ms at most; sender uses `try_send` | keep |
| `host/winit/platform/handoff.rs:12` `Mutex<State<T>>`, `windows.rs:155` `Arc` | watch, its thread | close before file handled; one lock | change: it hands over a thread id, no window handle (HW-5) |
| `host/winit/platform/stop.rs:12` `Mutex<State>`, `linux.rs:81` `Arc<Stop>` | watch, its thread | files the waker before it polls the work, wakes outside the lock; no lost wake | keep |
| `host/winit/platform/desktop_watch.rs:105` `Mutex<DesktopSettings>` | the observer | held through a report on purpose, for order | keep |
| `host/winit/platform/macos.rs` `Retained<PowerSaverObserver>` | watch, joining thread | no lock, so two reports can cross | change: a `Mutex<()>` over read and send (HW-6) |
| `gpu/device/device_health.rs:11,29` `Arc<AtomicBool>`, `Arc<handler>` | each Gpu clone, wgpu's callbacks | one-way flag that guards no data, Relaxed is right | keep: wgpu wants `'static + Send` |
| `gpu/resource/map_state.rs:23` `Arc<AtomicU32>` | buffer, its map callback | AcqRel CAS on generation and status; a stale callback changes nothing | keep, same reason |
| `gpu/frame/gpu_timings/wall_clock_tracer.rs:21` `Arc<AtomicU64>`, `query_tracer/mod.rs:94` `Arc<AtomicBool>` | slot, its callback | Release and Acquire; a slot is reused only when done | keep, same reason |
| `gpu/surface/surface_manager/mod.rs:46,91` `Arc<dyn InstanceDisplay>` | manager, each wgpu instance | immutable | keep: recovery opens a new instance on it |
| `host/winit/window/mod.rs:96,131`, `native.rs:78` `Arc<WinitWindow>` | Window, its wgpu Surface | `runtime.rs` asserts the count is 1 after the surface drops | keep: wgpu's safe `Surface<'static>` needs it |
| `text/font_scope.rs:42`, `text/cosmic/mod.rs:212` `Arc::new(bytes)` | fontdb | immutable | keep: `fontdb::Source::Binary`'s shape |
| `common/executor.rs:14-27` `Arc<ThreadWaker>` | block_on, wgpu's futures | park loop; an early wake leaves the token | keep; settled over pollster |

#### Statics

| Site | Verdict |
|---|---|
| `primitives/identity/texture_id.rs:23`, `primitives/text/text_epoch.rs:15`, over `common/id_counter.rs:9` `AtomicU64` | keep: a handle carried to another host must not collide; Relaxed `fetch_add` is right for uniqueness |
| `effect/stock/mod.rs:25` `LazyLock<StockEffects>` | keep; settled, immutable |
| `common/tracy.rs:74` `AtomicUsize` | keep: only under the Tracy feature, whose frame names are process-global |
| `platform/macos.rs:206` extern static | keep: libdispatch's own |
| `gpu/test_gpu.rs:43,176,178` `AtomicU64`, `static PROCESS: Mutex`, `atexit` | internals and tests only; keep, its doc gives the reason and what was refused |

`Rc::clone(ui.theme())` also stands in `tests` and the showcase. In the showcase, `Rc<RefCell<Cube>>`
is the shape `GpuView` asks for, and `Arc<AtomicU16>` in `ps/src/job.rs` is one worker's progress:
both stay.

No cycle exists: the stores hold no handle, the icon registry holds tables and no tokens, and a waker
holds the proxy, the log and its latch, none of which holds the waker's owner.

## Call graph

`[f]` runs every frame, `[p]` a painted frame, `[c]` is cold; `(new)` marks a changed step. No step
allocates in a warm frame. Only device, surface and thread calls do I/O.

```text
WinitHost::window_event(..)                                                    host/winit
├─ Window::on_window_event ─ Translator::translate ─ WindowFrames::on_input    an event
│  └─ Input::on_input(InputEvent) -> InputDelta
│     ├─ InputQueue::admits(..) -> bool        waits while an event of this frame reads the old state (new rows)
│     └─ apply
│        ├─ on_pointer_moved ─ Pointer::move_to(Vec2) -> [bool; N] ─ InputQueue::note_capture (new)
│        └─ on_pointer_pressed ─ Cascade::hit_test_press ─ Focus::press(next, pressed, &Cascade) (new)
├─ Focused(true), CursorEntered, Moved, ScaleFactorChanged ─ SystemFacts::invalidate (new)
└─ RedrawRequested ─ WinitRuntime::draw(WindowSlot) -> Result<(), WinitHostError>    [f]
   ├─ recover(..) -> Result<(), WinitHostError>                                [c] [I/O: GPU]
   └─ WindowSet::run(slot, frame) (new shape)
      ├─ Window::frame<T: App>(..) -> Option<RanFrame { leads (new), .. }>
      │  ├─ SystemFacts::read(&impl FactsSource, inner, scale, minimized) -> FrameFacts (new) [I/O: window system]
      │  ├─ WindowSurface::prepare(&Gpu) -> Prepared
      │  ├─ HostDevice::frame(..) -> CpuFrame
      │  │  ├─ WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame { leads (new), .. }
      │  │  │  ├─ open_frame ─ OverlayMarks::outlives (new) ─ FrameRuntime::take_frame_plan -> FramePlan
      │  │  │  ├─ record_frame                                      unless PaintOnly
      │  │  │  │  ├─ warmup                                         [c] asks again where a setting moved (new)
      │  │  │  │  ├─ App::record(WindowToken, &mut Ui)              once, twice on an action or a relayout
      │  │  │  │  ├─ Forest::post_record, LayoutEngine::run, CascadeEngine::run
      │  │  │  │  └─ finalize_frame ─ Input::settle ─ Focus::reconcile
      │  │  │  └─ close_frame ─ DamageEngine::compute | compute_paint_only
      │  │  └─ WindowFrames::build_paint(..) -> CpuFrame
      │  │     ├─ PresentFacts::path(plan, || promote_share(..)) -> PaintPath (new)
      │  │     └─ Frontend::build, RenderStream::plan_cutouts                                 [p]
      │  └─ Window::present(..) -> FramePresent
      │     ├─ WindowSurface::acquire -> Acquired                                             [p] [I/O]
      │     ├─ HostDevice::submit ─ WindowFrames::submit ─ WgpuBackend::submit                [p] [I/O: GPU]
      │     │  ├─ Backdrops::prepare ─ slot_for ─ AtlasPool::allocate -> Result<_, AtlasError>
      │     │  │  └─ Full, Oversized ─ acquire_scratch (Full: new)
      │     │  │     AtlasPool::allocate ─ PageList::evict_for(.., GRACE_FRAMES), grow, evict_for(.., 0) (new)
      │     │  ├─ TextBackend, IconBackend::prepare_batch, AtlasTextures::commit, passes
      │     │  └─ AtlasPool::end_submit, RenderStream::expire_canvases (new)
      │     └─ PresentSchedule::after -> PresentDecision
      └─ if it leads: Window::follow on every other window ─ FrameRuntime::request_follow (new)

about_to_wait                                                                  idle
├─ WinitRuntime::repaint_on_shared_change ─ LoadEpochs, settings ─ WindowSet::follow_all (new)
└─ WindowSet::wake(Instant) -> Option<Instant> ─ request_redraw

any thread: Waker::wake ─ WakeLatch ─ UserEvent::Repaint
└─ main thread: Window::ask_frame ─ FrameRuntime::request_repaint (new) ─ next = Immediate

WinitRuntime purge ─ WgpuBackend::purge_atlases
├─ commit_atlases(RowUpload::Skip) (new)                                       [c] [I/O: GPU]
└─ at most PURGE_ROUNDS_MAX: PageList::purge, commit_atlases(..) (new)

in one record, a widget at a time
├─ Scroll::show ─ Viewports note (new) ─ reveal, inner scrolls first (new) ─ keys where innermost ─ body
├─ TextEdit::show
│  ├─ TextEdit::in_session(&Ui, WidgetId) -> bool (new)
│  ├─ InputPass::run ─ TextProbe::hit(Vec2) -> TextPos, caret(TextPos) -> Caret, row_range (new)
│  ├─ Editor::show_menu ─ ViewState::roll_session (new)
│  └─ TextProbe::selection_rects ─ PaintInput::record
├─ DragValue::show ─ show_editing ─ TextEdit::show, BoundNum::parse_from ─ StoreRule::snapped_whole (new)
├─ ColorPicker::show ─ PickerBody::record ─ apply(&mut PickerState, &mut RgbaF32, Writes) -> PanelEdits (new)
├─ Popup::show ─ OverlayScope::claim, record ─ arrow_entry ─ Ui::enter_focus_by_key (new)
└─ DockView::show ─ scan ─ TabCarry::follow, DockFocus (new) ─ DockState::apply

test seams
├─ Harness::{frame, step} ─ deliver_held_input ─ drive ─ run_frame -> RecordedFrame (new)
├─ Harness::on_input(InputEvent) -> InputDelta                  notes a press, its place and its time (new)
├─ Harness::capture ─ run_frame (new)
├─ HarnessSession::play ─ driver::play ─ Locate::find_all -> Result<(), LocateMiss> (new)
│                                       ─ Type: TYPED_AT_ONCE characters, then settle (new)
├─ HarnessSession::shot ─ deliver_held_input (new) ─ one frame ─ Result<_, PlayError>
└─ Ui::inspect                                                  panics inside a record (new)
```

## Module layout

The stated order of modules holds and does not change; a script over shipped imports found no edge
against it at depth 1, in `primitives` or in `gpu`. Three circles tie modules that are meant to be
read apart, and the moves cut them:

```text
host::winit                 window_set → window → frame_present            (MG1: was window ⇄ window_set)
                            system_follow → platform → system_report       (MG2: was platform ⇄ system_follow)
gpu::pipeline::effect_pipeline   mod → wgpu_effect_store → effect_device   (MG3: was mod ⇄ store)
```

New files, by the batch that makes them:

```text
src/common/keyed_slab.rs                              KeyedSlab                            DU2
src/gpu/resource/color_pass.rs                        begin                                DU7
src/text/text_pos.rs                                  TextPos, TextAffinity                TX-1
src/text/probe/text_row.rs                            TextRow, PlacedGrapheme              TX-1
src/widgets/scroll/viewports.rs                       Viewports, Viewport                  WS-1
src/host/winit/window/system_facts.rs                 SystemFacts and its satellites       HW-1
moves
src/host/winit/frame_present.rs                       FramePresent                         MG1
src/host/winit/system_report.rs                       SystemReport, DesktopSettings        MG2
src/host/winit/winit_host_builder.rs                  WinitHostBuilder                     HW-12
src/host/offscreen/offscreen_host_builder.rs          OffscreenHostBuilder                 NEW-1
src/gpu/pipeline/effect_pipeline/effect_device.rs     EffectDevice, EffectTarget           MG3
src/gpu/backdrop/spectrum_tables/                     SpectrumTables                       MG9
src/theme/theme_walk.rs                               ThemeWalk and its parts              MG6
src/theme/float_material.rs                           FloatMaterial, MaterialRefusal       MG7
src/scene/tree/grid_def/                              GridDef                              MG8
src/scene/id_recipe.rs                                IdRecipe and its parts               SC-8
src/primitives/effect/backdrop_reach.rs               BackdropReach                        PC-12
src/text/{placed_glyph, run_placement, subpixel_origin}.rs                                 MG10
src/widgets/text_edit/edit_action.rs, src/widgets/glyph.rs, src/input/scopes.rs            WT19, NEW-2
gone: src/clipboard/memory_backend.rs, src/scene/bar_geometry.rs, src/text/render.rs
```

The other circles each stay inside one concept, as `AGENTS.md` states for `shape`, `layout` and `text`.

## Decisions

Written as design-document entries. Each goes to the `AGENTS.md` of its subsystem when its item lands.

- **The runtime holds why a frame runs, the host when.** Refused: a cause on `FrameSpec`, which dies
  with a frame a hidden window skips; letting any frame that recorded lead the others, with which
  two spinner windows wake each other for ever.
- **The host states its own reasons, the runtime weighs them.** An event that is one window's own asks
  for a record, a change every window sees asks each to follow, and a frame leads unless a follow is
  its one cause. Refused: a moved baseline as a cause, with which windows that share one settings
  write would each lead the others.
- **At four full pages the grace ends.** An item this frame did not draw goes, as the other choice is
  a hole. As Skia evicts any flushed plot at its last page
  ([GrDrawOpAtlas](https://github.com/google/skia/blob/main/src/gpu/ganesh/GrDrawOpAtlas.cpp)).
  Refused: reporting the refusal and painting again, which in a zoom never ends or still shows a hole.
- **A backdrop result that full pages refuse takes a scratch texture**, as one past half a page does.
- **A stalled page waits for its contents to change**, counted by one version number. Refused:
  comparing the drain's counts, which its own move changes.
- **A text position holds its side.** Which of its two places a byte at a wrap names is part of the
  position, as Flutter's `TextAffinity`
  ([getWordAtOffset](https://api.flutter.dev/flutter/rendering/RenderEditable/getWordAtOffset.html))
  and Parley's cursor ([source](https://docs.rs/parley/latest/src/parley/editing/cursor.rs.html)).
  Refused: a side beside the byte in the edit state, which a writer can forget; cosmic's `hit` and
  `cursor_position`, which work a glyph at a time and leave out the side.
- **A wrong answer is refused, not guessed.** A refused clipboard read is an error, `Ui::inspect`
  inside a record and a screenshot past the device's buffers are named panics, and a wrapping row
  compares exact extents, as Flexbox 9.3 does, within 1/64 px for its own rounding. Refused: the old
  copy, an empty list, and a pixel grid that hides an overflow of 63/64 px.
- **A field takes the chords it binds and no others**, six of them, so an app's Ctrl+Shift+A reaches
  it past a focused field.
- **A field's edit menu is part of its session.** As Qt's `QLineEdit`, which does not finish an edit
  when focus goes to its own popup
  ([source](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qlineedit.cpp)).
- **A commit is a value that differs from the one its gesture began at**, for every widget that
  answers `ValueResponse`. `TextEdit` keeps committing each session, changed or not, as a caller may
  act on the confirmation. Refused: a shared commit type, as "differs" is another question in each
  widget; what they share is one test.
- **A press focuses what it hit or a focusable ancestor of it**, never what lies under a cover.
- **An event waits while one of its frame reads the state it changes.** A move waits for a press or
  release, an arrow for typed keys, a composition for a Tab. Cost: one frame, once a gesture.
- **An overlay hides with the widget it was raised from**, and shows again with it: hidden, it paints
  nothing, blocks nothing and takes no key. As CSS takes an element that is no longer rendered out of
  the [top layer](https://drafts.csswg.org/css-position-4/#top-layer). Refused: closing it, which
  loses a dialog's state when its owner hides for a moment; leaving it on screen, blocking a window
  with no owner in sight.
- **A disabled overlay still takes the keys and still dismisses**, by Escape and by a press outside,
  so no key reaches the layer under it and a person can leave it. As an HTML popover's
  [close watcher](https://html.spec.whatwg.org/multipage/popover.html) is enabled whatever its
  element's state. Refused: an overlay only the app can close, whose own buttons are dead.
- **The first arrow enters a menu the pointer opened**, at the first row, the last, or a combo's pick,
  as Qt's [`QMenu`](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qmenu.cpp) does with
  no current action. Refused: focus on every open, as the
  [menu pattern](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/) of the W3C has it, which moves
  focus on a click; a rule in the shared traversal, which would know menus.
- **A combo scrolls its list, a menu's body is the app's.** The combo owns its rows, as egui's
  [`ComboBox`](https://github.com/emilk/egui/blob/main/crates/egui/src/containers/combo_box.rs)
  and Fluent's `Listbox` do. Refused: a scroll around every menu, which nests in one the app wrote
  and carries a search field above it away.
- **Reveal pans each scroll from the innermost out**, as CSSOM View's
  [scroll into view](https://drafts.csswg.org/cssom-view/#scroll-a-target-into-view). Refused: view
  rects kept in the cascade, which a refresh leaves stale; each scroll's geometry kept from last
  frame, which was measured from the layout before it.
- **A fill track counts its content in a grid's least size**, as CSS Grid's `1fr` has an
  automatic minimum ([fr](https://www.w3.org/TR/css-grid-1/#fr-unit)).
- **An overlay that fits on neither side takes the roomier one**, as Floating UI's `flip` with
  [`bestFit`](https://floating-ui.com/docs/flip). Refused: a tolerance in the fit test.
- **Window facts have one owner, and a place has one unit a system**: points on macOS, pixels
  elsewhere, the unit the desktop itself places windows in.
- **A foreign window message cannot reach the watch**: it talks to its thread by thread messages.
  Refused: range checks on the message, which still act on one whose values fit.
- **A NEON half conversion is std's intrinsic**, stable since 1.94. Refused: the inline assembly,
  which claims to keep flags it changes.
- **An effect's WGSL declares no `override`**, as nothing can set one; the load refuses it by a case
  of its own.
- **A place an app names answers why it found nothing, and the locator adds its own text**, so no app
  fills in a field it does not know. Refused: an associated error type, which puts a type parameter
  on every error that holds it.
- **Reflect runs start to end first**, as
  [SVG 2](https://www.w3.org/TR/SVG2/pservers.html) defines it.
- **A picked menu row wears ordinary ink, and its tick marks it**, as Fluent's list
  [option](https://github.com/microsoft/fluentui/blob/master/packages/react-components/react-combobox/library/src/components/Option/useOptionStyles.styles.ts)
  does, so the text floor holds for every accent. Refused: a darker light accent, which moves every
  control that wears it.
- **A fill under text is the strongest wash that keeps the text at its floor**, searched on every
  ground it lies on, for a selection and a drag value's range alike. Refused: a fixed alpha, which
  took the dark figures to 2.28:1; a bar under the figures, a new look in light for a fault in dark.
- **The float shadow is Fluent's `shadow16` key layer**: 8 px down, σ 8, as CSS takes a
  [blur radius](https://drafts.csswg.org/css-backgrounds-3/#shadow-blur) of 16 px for twice σ.
  Refused: σ 16, a softness of no source.
- **A focus ring is two bands**, so one shows on any stock ground, after WCAG technique
  [C40](https://www.w3.org/WAI/WCAG22/Techniques/css/C40). Its inner band is 1 px, as WinUI's, so it
  does not claim C40's guarantee for any background. Refused: two bands of 2 px, which run into a
  segment's label and miss C40's 9:1 in light anyway; one band in another color, which some ground hides.
- **The text probe keeps the side of a byte to the crate** until a caller outside it needs one.
  Refused: exporting `TextPos` now, with `byte_at` and `caret_at` changed for no caller.
- **The visual tests that need no golden join the gate**, if they fit its time; the goldens stay by
  hand. Refused: the whole suite by hand, which leaves the damage oracle unrun.
- **Touch is not a target yet**: its measurement goes to `.notes/TODO.md`. Refused: slops guessed for
  a finger, with a public event changed for them.
- **The public names follow the rules `AGENTS.md` states**, and are renamed where they do not, in a
  batch of their own: `desktop_pos`, `ScreenshotError`, `set_time`, `Palette::stock`,
  `scroll_notches`. Refused: a noted exception for each.
- **An error the device, the system or a host adds cases to is `#[non_exhaustive]`**; one that says
  which of palantir's own rules an input breaks is exhaustive, so a caller's match shows a new rule.
  Refused: the mark on none, with which each new device failure breaks every caller's build.
- **A type a root method returns is at the root**, `AnimatedLook` with it. What only a root trait's
  methods name, for those who implement it, stays in `palantir::widget`.
- **The list of allowed abbreviations holds the common words the crate uses**, `len`, `iter` and
  `params` among them; the rare ones are spelled out. Refused: renaming some 4000 sites, std's own
  words among them.

Nothing waits for an answer: the changes to the public API, the looks and the behavior that these
decisions name are approved. The first batch still needs its runs.

# Part 2: Plan

Batches run in this order, most impactful first, each after what it needs. Each leaves the build and
the tests green, and ends with the gate of `AGENTS.md`; a rendering change also with `cargo visual`,
and a public one with `cargo drive surface`. Whoever addresses an item deletes it. A decision that an
item makes goes to the `AGENTS.md` of its subsystem in the same commit.
A choice an item marks *Decided* is settled.

## Batch 1: measure first

Files: the benches and tests named, .notes/PERF.md

No production code changes here. Each entry says which later item it decides. Run on an idle machine,
one bench at a time, by the rules of `ps/benches/AGENTS.md`. DM-3 and SW9 come first, as they mend the
tools two of the numbers come from; after DM-3, `cargo bench-all -- 'integration/damage/cpu/'` gives
the damage bench its new baseline, and no old number compares.

- [ ] **DM-3: The damage bench's grid lies partly off its surface, so "two corners" measures one rect.**
  - **Where and what:** src/damage/bench/mod.rs: SURFACE 1280x800 at scale 2 is 640x400 logical; the grid spans x 4..1026, y 4..706, so cell 1023 (996,686) is off it; the assert is only `>= 1`. A 1280x800 LOGICAL surface is marginal: the grid's bounds are 1022*702 = 717,444 of 1,024,000 = 70.06 % against the 0.70 full threshold.
  - **Target:** `const GRID_SURFACE: UVec2 = UVec2::new(2 * (4 + COLS * 32 - 2 + 4), 2 * (4 + ROWS * 22 - 2 + 4))` = (2060, 1420) for the grid and hot cases; the churn cases keep SURFACE. The cells then cover 614,400 / 731,300 = 84 %, so full stays full. `two_corner_change` asserts `iter_rects().count() == 2`.

- [ ] **SW9: an allocation inside a showcase page is reported without the page's line.**
  - **Where and what:** `classify` (ps/tests/alloc/harness/format.rs:62-70) keeps `src/` and `tests/alloc/fixtures/` only; the strict-zero gate runs `palantir-showcase/src/` from `tests/alloc/gates/`, both `Other`.
  - **Target:** `src/` or `palantir-showcase/src/` is `Src`; `palantir-showcase/tests/alloc/fixtures/` or `.../gates/` is `Fixture`; the enum's two doc lines follow. Test, in `user_relative_keeps_crate_files_and_drops_everyone_else`: `palantir-showcase/src/pages/tabs.rs` and `palantir-showcase/tests/alloc/gates/mod.rs` are kept; `tests/alloc/harness/format.rs` stays dropped.

- [ ] **SW7: the full-tree allocation gate holds its clock at zero, so no turned draw is audited.**
  - **Where and what:** `audit_compose_frames` (ps/tests/alloc/gates/mod.rs:53-66) never advances; at time 0 every turn is 0 and `Spin::about_owner` gives `None`. With the clock moving, an animated page paints `Partial`, so moving the clock alone would stop composing the rest of that page, against the helper's doc.
  - **Target:** in the closure of `run_frames`: `frontend.advance(Duration::from_millis(16));`, and `if frame(&mut frontend).paint != FramePaint::Full { frontend.paint_full(); }`, so each frame composes the whole scene at its own angle; 272 frames cover 4.35 s. The doc: "a frame that paints less than the whole is composed whole after it". Data: `cargo gate-test full_tree_cpu_frame_alloc_free` and `backdrop_cpu_frames_alloc_free`. Green confirms that turned draws allocate nothing; red names an allocation, a new item.
  - **Needs:** SW9 first, so a red run names the page's line

- [ ] **M1: how long each test takes (DU9).** Run `cargo gate-test --no-run`, then the library's test binary twice with `RUSTC_BOOTSTRAP=1 <binary> -Z unstable-options --report-time`, and keep the second. Check first whether the `alloc` and `reel` targets take libtest arguments. Confirms: a test over 1 s, or the library binary over 30 s; each one named becomes an item. Refutes: none is.

- [ ] **M2: baseline of the half conversions, for PG3.** `cargo bench-all -- '^atomic/half_simd/cpu/' --save-baseline before`, on aarch64. After PG3 the same with `--baseline before`. `from_f32x4/runtime_simd`, `to_f32x4/runtime_simd` or `scaled/fused` slower past the noise refutes PG3's intrinsics: the assembly stays, without `preserves_flags`, and its doc says why.

- [ ] **M3: baseline of the glyph path, for DU2.** `cargo bench-all -- '^atomic/(text_atlas|encoded_cache)/' --save-baseline before`. After DU2, slower past the noise refutes `KeyedSlab` for `RasterAtlas`; the other two owners still take it.

- [ ] **M4: baseline of the rect checks, for AP1.** `cargo bench-all -- '^(atomic/(cascade|composer|encode)|integration/frontend)/' --save-baseline before`. After AP1, a case slower past the noise asks for the `pub(crate)` twin AP1 names.

- [ ] **M5: the intrinsic lookups (LA6).** Spike LA6's target, and compare `cargo bench-all -- '^integration/measure_cache/cpu/(broad|deep|grid)/resizing'` before and after. Confirms: one falls by more than the noise and none rises. Refutes: anything else; drop LA6 with one line in .notes/PERF.md.

- [ ] **M6: the text compare of a probe (TX-9).** Add the case `atomic/text_shape/cpu/probe` to src/text/bench.rs: 2,000 lines of 50 bytes, one `layout`, `caret_at(text.len())` and `selection_rects(0..text.len())`. Time it as it is and with the two compares stubbed out. Confirms: 10 % or more. Refutes: less; drop TX-9 with one line in .notes/PERF.md, and keep the case.

- [ ] **M7: one large node on a partial frame (RF4).** Add two cases beside `atomic/encode/cpu/partial` in src/renderer/frontend/bench.rs: one node of 4096 cubics with 1 % of them in the damage, and a node of those 41 alone. Confirms: the first costs over twice the second. Refutes: less; drop RF4.

- [ ] **M8: the damage canvas's size class (GF4).** Needs a tiled GPU, whose passes move the whole target (`WholeTarget`). A 1920 × 1080 partial frame with 1088 × 576 bounds: device time with the canvas at its class against one at the bounds rounded to 64 px. Confirms: the class costs over 10 % of the frame. Refutes: less; record the number and drop GF4.

- [ ] **M9: frames inside a maximize animation (HW-7).** Log `(maximized, inner, restored)` in `Window::frame`, run the showcase at 800 x 600 and double-click its title bar, on macOS and on X11. Confirms: `restored` leaves 800 x 600. Refutes: it never does; drop HW-7.

- [ ] **M10: a restored window on macOS (HW-1).** Open an app with a saved geometry, quit it, open it again, and compare the saved y, three times over. Confirms: y falls by the title bar's height, about 28 points, each time. If it does not, HW-1 leaves out `frame_position`'s macOS arm.

- [ ] **M11: the visual tests without a golden (SW3).** Run the 59 on a branch on each CI system, and time them beside `gate-test`. Confirms SW3's split: they pass, or fail only where a tolerance belongs to one adapter, and fit in 30 s. Refutes: they do not fit; the suite stays by hand.

- [ ] **M12: goldens and shots of today.** `cargo visual` on the unchanged tree, stale goldens rewritten with `UPDATE_GOLDEN=1`, and `cargo shot` of the pages a look changes: gradients, menus, focus, drag values, floats, glass, color pickers, shadows. Every rendering batch is compared with these.

- [ ] **M13: whether touch meets the mouse's slops (CI-5).** No run now: palantir's slops are sized for a mouse, and touch is not a stated target. Add to .notes/TODO.md: on a touchscreen, `Press::travel.length()` at release over about 50 deliberate taps on one button; more than 2 of 50 past 4 px ask for `InputEvent::PointerPressed { button, kind: PointerKind }`, a public change, with slops of 18 and 100 px for a finger, as Flutter's `kTouchSlop` and `kDoubleTapSlop`.

## Batch 2: why a frame runs

Files: `src/ui/{frame_runtime, window_frames, frame_report.rs, resources, tests}`, `src/host/winit/{mod.rs, runtime.rs, window, window_set}`, `src/host/realtime_clock.rs`, `src/window/`, `src/common/time/`, `src/widgets/tooltip/`

UI-1, UI-6 and HW-8 are one change. FR-2 follows it.

- [ ] **UI-1, SO-01: A frame asked for by a `Waker`, a follow, `run_on_main` or a window shown again can run paint-only beside a due animation wake, so the app never sees it.**
  - **Where and what:**
    - src/ui/frame_runtime/mod.rs:259-296: `paint_only` reads wakes, requests, input and close. The host's own reason reaches none of them: the `Repaint` arm (src/host/winit/mod.rs:370-377) and a follow only set `win.next = Immediate`. A spinner queues an `ANIMATION` wake each frame, so the plan is `PaintOnly` and `App::record` does not run.
    - Hidden and shown again: the skipped frame drops the reason, and `WindowFacts.shown_again` (read at src/ui/mod.rs:285) is lost when the first shown frame is paint-only.
    - Two narrower fixes fail. Letting any recorded frame lead: `followed` resolves a spinner's `At(past)` to `Immediate`, so each of two spinner windows leads the other without end. A cause on `FrameSpec`: it dies with a skipped frame or a `hold_until`, and it stops a new window's first frame from leading, so the opener would not see `is_window_open` turn true.
    - Headless hosts are right today: `HeadlessWindow::take_wake` calls `request_repaint` (src/host/headless_window.rs:154, 203).
  - **Target:**
    - src/ui/frame_runtime/mod.rs: `follow_requested: bool`; `pub(crate) const fn request_follow(&mut self)`. `take_frame_plan` consumes it with `mem::take`, as `repaint_requested`; it is not part of the report's `repaint_requested`. It stays set through a hidden, rate-held or recovery-held frame. `withdraw_requests` leaves it alone (it is already consumed).
    - wake.rs: `pub(super) const fn has_real(self) -> bool`.
    - Rule in `take_frame_plan`: `let followed = mem::take(..); let own = repaint_requested || input_forces_record || input.close_requested || fired_reasons.has_real();` `paint_only` also requires `!followed`. `FramePlan::FullRecord { base: DamageBase, leads: bool }` with `leads = own || !followed`: a recorded frame leads unless a follow is its only cause, so a frame nothing followed leads as today. A baseline move alone is not a cause of its own, as a settings write and a load move every window's baseline and `follow_all` already reaches each. A resize or a first frame that a follow also flagged must lead, so the host states it: see `ask_frame`. `PaintOnly` holds no `leads`, so it cannot lead.
    - `RecordedFrame { .., leads: bool }` (false on paint-only); the field carries the same `cfg_attr(all(not(feature = "winit"), not(test)), expect(dead_code, reason = ".."))` form host_device.rs uses. `FrameProcessing::ran_app` goes; `RanFrame::ran_app` becomes `leads`.
    - src/host/winit/window/mod.rs: `enum FramePresent { Immediate, At(Instant), Idle }`. `Follow`, `followed`, `leads` and `owed` go, `owed`'s caller setting `Immediate`; `held_until` loses its `Follow` arm. Its decision text (every window follows, and what was refused) moves to `WindowSet::run`.
    - window_set/mod.rs: `Paced` keeps `next`, the recovery hold, `request_redraw`, `earliest_redraw_at`, and gains `fn follow(&mut self)`. `WindowSet::run(&mut self, slot, frame: impl FnOnce(&mut W) -> bool)`, the bool being whether the others follow: `RanFrame::leads`, and `false` where `Window::frame` skipped. It loses `started` and `clock`. `follow_all(&mut self)` loses `now`.
    - `Window::follow`: `request_follow()` on the frames' `Ui`, then `next = Immediate`. New `Window::ask_frame(&mut self)`: `request_repaint()`, then `next = Immediate`; used by every arm whose reason is this window's own and that the plan cannot read: `Repaint`, `Occluded(false)`, the restore from minimized, a `Resized` that changed the surface, `ScaleFactorChanged`, and `Window::new` for the first frame. So a follow that lands beside one of them does not take its lead, and an opener still sees `is_window_open` turn true. The input and close arms keep setting `Immediate`, as the plan reads their reason, and so do a shot, a device loss and a lost swapchain, which change nothing another window reads.
    - `Waker` doc (src/window/waker.rs): the three per-host sentences become one, "The window's next frame takes the wake as a repaint request, so it runs the app." Keep the harness-settle sentence.
    - Checked by hand. Two spinners, input in A: A records and leads, B is flagged, records, does not lead; A's next frame has its `ANIMATION` wake alone and is paint-only: one follow, then paint-only frames for both. `run_on_main`: both follow, neither leads. Hidden: the flags wait on the `Ui`, and the first shown frame records. A `REAL` wake due with a follow leads, as today.
    - Tests:
      - `frame_classification_covers_external_entry_facts` (src/ui/frame_runtime/tests.rs), rows on a warm runtime: ANIMATION -> PaintOnly; ANIMATION + repaint -> FullRecord{Prev, leads: true}; ANIMATION + follow -> {Prev, false}; follow alone -> {Prev, false}; repaint + follow, which is what a resize or a first frame beside a follow makes -> {Prev, true}; REAL + follow -> {Prev, true}; nothing -> {Prev, true}.
      - src/ui/tests/repainting.rs: a window with a forever spinner: due wake -> PaintOnly; `request_follow` -> SingleLayout, `leads == false`; next due wake -> PaintOnly.
      - window_set/tests.rs: `FakeWindow` counts follows; `windows_settle_after_one_follow_each` and the `frames_until_idle` table of window/tests.rs move onto it, with the two-spinner row: input in A gives exactly one follow of B and none of A.
  - **Public API:** behavior only: `Waker::wake` and `HostHandle::run_on_main` run the app beside an animation, as their docs say. `Waker` doc text.
  - **Needs:** lands with UI-6; FR-2 uses `follow_all()`

- [ ] **UI-6: The classification table never sets `repaint_requested`, and one test doc names a `REAL | ANIMATION` wake no request makes.**
  - **Where and what:** src/ui/frame_runtime/tests.rs: every row is `repaint_requested: false`. src/ui/tests/repainting.rs:~457: a request is a bool, not a wake.
  - **Target:** the ANIMATION + repaint row of UI-1. Doc of `paint_only_skipped_when_widget_requested_repaint`: "A repaint request beside a due animation wake records (`SingleLayout`) instead of `PaintOnly`."
  - **Needs:** UI-1

- [ ] **HW-8: the test that windows settle runs a copy of the pacing loop.**
  - **Where and what:** `frames_until_idle` (src/host/winit/window/tests.rs:120-138) repeats the loop of `WindowSet::run`; a change there leaves the test green.
  - **Target:** UI-1's tests replace it: `FakeWindow` in src/host/winit/window_set/tests.rs counts follows, and the table runs through `WindowSet::run(slot, frame)`. Delete `frames_until_idle` and its copy of the loop from window/tests.rs.
  - **Needs:** UI-1, in the same change

- [ ] **FR-2: A font or an effect loaded by one window leaves the winit host's other windows on the old text and paint until some event.**
  - **Where and what:** src/host/winit/runtime.rs:347 reads only `settings().take_change()`. `load_font` moves `font_epoch` (src/text/shaper.rs:164) and `load_effect` moves the registry's epoch (src/effect/effect_registry.rs:349); both are in `RecordBaseline`, which only a frame already running reads. A load inside a frame that leads reaches the others, as they follow that frame. What is lost is a load in a frame that only follows, and one made outside any frame, through a `TextShaper` the app or a second host holds. It is the gap `take_change` closes for a setting.
  - **Target:** src/ui/resources: `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub(crate) struct LoadEpochs { font: u32, effect: u32 }` and `UiResources::load_epochs(&self) -> LoadEpochs`, both gated as `take_change` is. `WinitRuntime` holds `loads: LoadEpochs`, set in `new` after the app's factory. `repaint_on_shared_change`:
    ```rust
    let resources = &self.core.cpu.resources;
    let settings_moved = resources.settings().take_change();
    let loads = resources.load_epochs();
    let loaded = mem::replace(&mut self.loads, loads) != loads;
    if settings_moved || loaded { self.follow_all(); }
    ```
    A load costs one spare follow round. Refused: a `changed` signal raised inside the shaper and the registry, a second source beside their epochs. Test in resources/tests.rs: a font load moves `font` alone by 1, an effect load moves `effect` alone by 1, a refused load moves neither. The follow is covered by UI-1's window_set tests, as `WinitRuntime` needs a real event loop.
  - **Public API:** behavior only
  - **Needs:** UI-1 (`follow_all()` without `now`)

- [ ] **UI-3: A setting written in the warmup pass loses its frame request, so a headless first frame keeps the old scale, scheme or snap and reports nothing owed.**
  - **Where and what:** src/ui/window_frames/mod.rs:424 withdraws the requests; the first pass writes the held value, which is no move (src/ui/resources/app_settings.rs `write`), so nothing asks again. `preferences` (`open_frame`) and the stamp were fixed before the warmup. `pixel_snap` is in the stamp's `Display` too.
  - **Target:** at the end of `warmup`, after `withdraw_requests()`:
    ```rust
    let settings = self.ui.resources.settings();
    let display = self.ui.frame_runtime.stamp().display;
    let stale = settings.resolve() != self.ui.frame_runtime.preferences
        || settings.user_scale() != display.user_scale
        || settings.pixel_snap() != display.pixel_snap;
    if stale {
        self.ui.frame_runtime.request_repaint();
    }
    ```
    Refused: minting the stamp again for frame 1, as its input was already routed at the old scale. Test in src/ui/tests/starting.rs with `support::cold_ui()` and still themes, two bodies run each frame: `set_user_scale(1.5)`, and `set_preferences` with a fixed scheme other than the shown one. Frame 1: `repaint_requested`; frame 2: `display().user_scale == 1.5` / the scheme shown; frame 3: not `repaint_requested`. A body that sets nothing: frame 1 owes nothing.

- [ ] **UI-5: Coalescing moves a wake later without a bound, so a chain of `request_repaint_after` deadlines fires at the last one.**
  - **Where and what:** src/ui/frame_runtime/mod.rs:298-331: the merge into the wake before sets `deadline = deadline` and forgets the first ask. At 60 Hz, asks at 500, 512, .., 1088 ms leave one wake at 1088 ms: the first is 588 ms late.
  - **Target:** `struct Wake { first: Duration, deadline: Duration, reasons: WakeReasons }`, invariant `deadline - first < coalesce`. Merge into the wake after (deadline within `coalesce`): `first = first.min(deadline)`. Merge into the wake before only while `deadline - wake.first < coalesce`: its deadline moves. The `MAX_WAKES` fold also sets `first = first.min(deadline)`. So an ask is never early (but for the fold) and late by less than one coalesce period.
    Tests: `request_repaint_after_dedups_within_frame` expects `[504, 512, 600]` ms (coalesce 8.33 ms; 512 - 500 >= 8.33 opens a wake, 508 joins it). `coalesce_floor_follows_refresh_rate` keeps its values. New chain at 60 Hz, asks 500 + 12k ms for k in 0..50: 25 wakes at 512, 536, .., 1088 ms.
  - **Public API:** behavior only: staggered wakes fire on time

- [ ] **HD-1: `request_repaint_after(Duration::MAX)` panics the winit host, where `Instant + Duration` overflows.**
  - **Where and what:** src/host/realtime_clock.rs `deadline` is `self.origin + at`; its callers are src/host/winit/window/mod.rs:386, 411, 412. The headless hosts take the same value without a panic.
  - **Target:** `pub(crate) fn deadline(&self, at: Duration) -> Option<Instant>` = `self.origin.checked_add(at)`: `None` is a time the clock never reaches. In `Window::present`, `Wake::After` and `Wake::At` both map `None` to `FramePresent::Idle`; `earliest_redraw_at` takes `and_then`. Test: `assert_eq!(c.deadline(Duration::MAX), None)` in `deadline_and_skip_are_exact`; its other calls unwrap.
  - **Public API:** behavior only: no panic
  - **Note:** UI-1 edits the same `FramePresent`

- [ ] **WO7: A tooltip asks for its wake only on the first hover frame, so a wake folded early or a delay shortened mid-hover leaves it unshown or late, and no test holds that it asks at all.**
  - **Where and what:** src/widgets/tooltip/mod.rs: 162: the ask sits under `prev == Idle`. A full wake queue (64) folds wakes early and relies on widgets asking again (src/ui/frame_runtime/mod.rs:319), which this one does not. The early fold is rare; the fix is smaller than the code it replaces.
  - **Target:** on each `Hovering` frame: `ui.request_repaint_after(delay.saturating_sub(now.saturating_sub(since)))`; the `prev == Idle` branch goes. The deadline is the same `since + delay`, which `schedule_wake` merges into the held wake. Test in `tooltip_delay_keeps_subsecond_precision_after_long_uptime` (src/widgets/tooltip/tests.rs:249): `repaint_at == Some(started_at + 250 ms)` on the first hover frame. The first ask's wake outlives the +249 ms frame, so that frame proves nothing; the re-ask is shown by a second hover: delay 250 ms at `t`, delay 100 ms at `t + 50 ms` -> `repaint_at == Some(t + 100 ms)`.

- [ ] **CM-1: A panel a hair above a nominal rate (60.01, 120.02 Hz) gets one refresh period too many while the frame rate is reduced, 20 Hz at 60.01 Hz.**
  - **Where and what:** src/common/time/mod.rs:35-45: `N >= mHz / 30_000` with 60_010 mHz gives 3 periods, 49.99 ms.
  - **Target:** count periods against the nominal rate and time them by the real one: `let nominal_hz = (mhz + 500) / 1000; let periods = nominal_hz.div_ceil(REDUCED_FRAME_RATE_HZ).max(1); Duration::from_nanos(periods * 1_000_000_000_000 / mhz)` in `u64`. Rows added to its test, mHz -> ns: 30_003 -> 33_330_000; 60_010 -> 33_327_778; 90_020 -> 33_325_927; 120_020 -> 33_327_778; 144_003 -> 34_721_498. Existing rows keep their values. Docs: the function's, `FrameReport::earliest_repaint_at`'s "at or above 1/30 s" (src/ui/frame_report.rs:51) and the src/ui/AGENTS.md:20 bullet say "at most 30 Hz of the panel's nominal rate". The nanoseconds truncate, as today.
  - **Public API:** behavior and doc text only

- [ ] **UI-2: `Ui::inspect` inside a record reads last frame's node indices in the tree being recorded: a bare index panic, or another widget's text.**
  - **Where and what:** src/ui/mod.rs:1291; src/ui/inspected_widget.rs `collect` takes `endpoint.node` from the last cascade and reads `forest.trees`, which `pre_record` cleared. The doc has no `# Panics`. All callers (src/driver/locator.rs:202, 233; showcase src/bench.rs:64; darkroom's src/driver/state.rs:146; tests) run between frames.
  - **Target:** in `Ui::inspect`, `#[track_caller]`, `assert!(!self.forest.is_recording(), "Ui::inspect inside a record pass: the last frame's widgets are gone, read them between frames")` and a `# Panics` section, as `request_relayout` (src/ui/mod.rs:485) does for the opposite case. `Forest::is_recording` exists (src/scene/forest.rs:191). Test: one `should_panic(expected = "inside a record pass")` in inspected_widget.rs.
  - **Public API:** a documented panic where there was an undocumented one or a wrong answer
  - **Decided:** panic with a message. Refused: answering empty, which reads as "no widgets"; a copy of last frame's tree, which costs memory and a copy a frame for a call nobody makes.

- [ ] **UI-7: `WindowRequests` docs say the cursor has no `Ui` reader and only `vsync` reads back.**
  - **Where and what:** src/window/window_requests/mod.rs:19, 27; `Ui::cursor` (src/ui/mod.rs:512) and `Ui::ime_area` (:1363) read the levels.
  - **Target:** in the type's doc delete "Only `vsync` reads back through `Ui`."; in `levels`' doc delete "(hence no `Ui` reader)". The reasons for the per-pass reset and the seeded vsync stay.

## Batch 3: what damage compares, and what shows it

Files: `src/cascade/`, `src/scene/{tree, forest.rs}`, `src/renderer/frontend/encoder/`, `src/ui/window_frames/present/`, `src/damage/tests/`, `src/shape/`, `ps/tests/visual/`

SW8 first: it makes the pixel oracle able to fail.

- [ ] **SW8: the pixel damage oracle does not check that its partial frames were partial, and its animated case never moves.**
  - **Where and what:** ps/tests/visual/fixtures/damage_oracle.rs: `run` drops `.paint`; the turn has `started_at` zero and a 4 s period, and the rig's clock stays at 0, so its angle is always 0. `VisualRig::host` is reachable and `OffscreenHost::at` parks the clock, so `VisualRig::advance` is not needed.
  - **Target:** `Knobs` gains `at: Duration` (zero in `BASE`); `run` calls `host.at(k.at)` on both rigs before each frame and asserts the partial rig's paint: `Full` for frame 0, `Skip` for frame 1, `Partial` for each script frame. The spin script: `{ spin, at: 500 ms }` (45 degrees), `{ spin, at: 1 s }` (90 degrees, a paint-only step), `{ at: 1 s, ..BASE }`. Should a step read `Full` on the first run, make that change smaller; do not loosen the assert.

- [ ] **DM-1: A rounded clip's shape is missing from what damage compares: the arcs of a clip can move with no child, direct shape or chrome row changing, and stale pixels stay.**
  - **Where and what:** src/cascade/engine.rs `rounded_within` folds only the mask rect, so a radius or padding change at one mask is invisible; direct shapes' rows (src/cascade/paint_rect.rs:408) carry nothing of their own node's clip; the encoder (src/renderer/frontend/encoder/plane_ctx.rs, ~:640) clips by `inner_rect` with `painted.inner(rect.size, padding)`. Three cases trace: a radius change, a padding change, and a direct shape under its own node's clip. A fourth: the hash takes the mask *clamped to the parent's clip*, while the composer (`push_clip`, compose_session.rs:146) keeps it unclamped. Host radius 100, 200x200 -> 300x300 at the origin under an ancestor clip of 150x150, transparent chrome, child fixed at the top left: the clamped mask is (0,0,150,150) both times, the child reads unchanged, yet the 200 px box's top-right arc cuts x 100..150 and the 300 px box's does not.
  - **Target:** the exact fingerprint is the UNCLAMPED screen mask and the INNER corners the encoder pushes, folded after the parent's `rounded`. The scale is already in the prefix.
    - src/scene/tree/mod.rs: `pub(crate) fn rounded_corners(&self, node: NodeId, rect: Rect) -> Option<Corners>`: `Some(painted.inner(rect.size, padding))` for `ClipMode::Rounded` alone. The encoder and the cascade both take the corners from it, so there is one definition.
    - src/cascade/engine.rs: `fn rounded_within(self, mask: Rect, corners: Corners) -> ContentHash` (mask unclamped, in screen px; corners as `Corners::as_u64()`). `run_tree` computes `mask_screen` once, clamps it for `clip`, and hands the unclamped one here.
    - src/cascade/paint_rect.rs: `PaintRectCtx` gains `own_clip: ContentHash`, the very fold the descendants get for a Rounded node, `ContentHash::default()` otherwise; a direct shape's row hash is `shape_hash.xor(own_transform).xor(own_clip)`. No salt.
    - Refused: corners alone (an asymmetric padding change moves the mask at equal inner radii); a push of the union whenever the node's hash changes (repaints for any flag).
    - EXISTING TESTS THAT MOVE: none. Read: `a_clip_that_rounds_damages_its_mask` (still [(0,0,100,100)]), `a_transparent_rounded_clip_damages_nothing_of_its_own` (no direct shape; still 20x20), src/cascade/tests/incremental.rs (`..ROOT` contexts, rect clips), damage/tests/shapes.rs:428 and the CPU oracle (compare two computed rows). No test pins a raw row hash.
    - Tests, beside those in src/damage/tests/clipping.rs, all with transparent chrome: (1) 100x100, radius 12 -> 24, filling child -> [(0,0,100,100)]; (2) direct shape, clip Rect <-> Rounded radius 20 -> the shape's clipped rect, both ways; (3) 100x100 radius 20, direct shape (10,10,80,80), padding 5 -> 10 -> [(10,10,80,80)]; (4) the 150 clip, 200 -> 300, radius 100 -> damage covers the fixed child's rect.
  - **Needs:** DM-2 needs it

- [ ] **DM-2: The partial-against-full oracle never changes a rounded clip.**
  - **Where and what:** palantir-showcase/tests/visual/fixtures/damage_oracle.rs `Knobs`/`scene`/`run`: no clip, pan or material knob. The 320x240 stack is nearly full, so a new host does not fit in it.
  - **Target:** in the scene add `ui.layer(Layer::Popup).at((230, 140))` with one 70x70 host of transparent chrome holding a direct shape and a child. `Knobs` gains `clip: ClipMode`, `clip_radius: f32`, `clip_padding: f32`, and `pan: Vec2` applied as a panel transform. New test `a_rounded_clip_changes`: steps radius 12 -> 24, Rect <-> Rounded, padding 5 -> 10, each compared partial to full; all three fail before DM-1. One pan step in the existing sweep. Drop the blur-over-moving-content step from the must-have list: src/damage already covers capture damage on the CPU.
  - **Needs:** DM-1

- [ ] **FR-3, UI-4: Turning `damage_rect` or `dim_undamaged` off leaves the outline or the dim on pixels no later frame repaints.**
  - **Where and what:**
    - src/ui/window_frames/present/mod.rs:206-217, 359, 435, 473: `target_outlined` is read only where a frame already paints partial. With no damage the frame is `Still`. The dim is drawn into the persistent backbuffer (`dim_quad`, `LoadOp::Load`) and nothing tracks it.
    - A `FrameBaseline` that holds the marks is refused: palantir-showcase/tests/visual/fixtures/damage.rs `static_scene_repeats_clean` pins `FramePaint::Skip` at the dim's turn-on, and `single_button_change_repaints_partially` pins `Partial`; a baseline move repaints whole there. It would also need `RecordBaseline` plumbing.
  - **Target:**
    - Beside the present code, crate-private: `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] struct OverlayMarks { outlined: bool, dimmed: bool }` with `const fn outlives(self, overlay: DebugOverlayConfig) -> bool { (self.outlined && !overlay.damage_rect) || (self.dimmed && !overlay.dim_undamaged) }`.
    - `WindowFrames::target_outlined: bool` becomes `target_marks: OverlayMarks`.
    - `open_frame`, before the plan: `if self.target_marks.outlives(self.ui.debug_overlay()) { self.damage_base = DamageBase::Discarded; }`. A discarded base forces a whole record and paint, so it holds for a paint-only frame and for another window's flag too.
    - `submit_paint`: `outlined = damage_rect`; `dimmed` is `false` after a whole frame and `|= dim_undamaged` after a partial one. `CopyBackbuffer` clears `outlined` alone, as the dim sits in the backbuffer. `loses_kept_pixels` and `PresentDamage::of(.., was_outlined)` read `target_marks.outlined`; both stay, for a flag the app clears during the record of the very frame.
    - Turn-on behavior is unchanged.
    - Pinned rows that change, both because the turn-off frame is now whole: `a_retained_target_keeps_no_damage_outline` (src/host/offscreen/tests/mod.rs:200) row 3 `(3, false, true, true)` -> `(3, false, false, false)`, row 4 unchanged. `a_painted_frame_answers_the_pixels_it_changed` (src/host/host_core/tests.rs): the whole direct frame at turn-off leaves the backbuffer stale, so the row after it is `(true, false, Whole)`, and a new seventh row `(false, false, scissor())` ends the table. present/tests.rs:1488 sets `target_marks.outlined`.
    - New test, over each flag and each `PresentStrategy`: frame 1 plain, frame 2 partial with the flag, frame 3 flag off and the scene unchanged -> `FramePaint::Full`, and the target equals that scene painted whole with no overlay; frame 4 -> `FramePaint::Skip`.
  - **Public API:** none (debug overlay behavior only)

- [ ] **SH-1: While transparency is reduced, a clocked backdrop effect paints a still fallback and wakes every frame.**
  - **Where and what:** `reads_time` comes from the authored draw (src/shape/draw.rs:73, src/ui/mod.rs:761), but `record_effect` returned a plain `Fill`; `Forest::animate` (src/scene/forest.rs:241) lists it, and `next_wake` of a forever clock is `now`.
  - **Target:** `impl ShapeRecord { pub(crate) const fn reads_time(&self) -> bool }` (`Closed` with `ClosedPaint::Effect` alone); `AddedSlot` gains `reads_time: bool`, set in `push_record` before the record moves; `Forest::animate` returns first thing where `!slot.reads_time && !animation.drives_channel()`, before the hash fold, so the still shape's hash stays still. `Draw::reads_time` and the panic stay on the authored draw, so misuse fails the same in every mode; its doc says so.
    - Test, extending `a_backdrop_effect_paints_its_fallback_while_transparency_is_reduced` (src/effect/tests/painting.rs:1219), with `PaintAnimation::clock()` forever: no wake while reduced, a wake at `now` while not; `PaintAnimation::alpha(0.4, 1.0)` forever over the same fallback still wakes while reduced.

- [ ] **FR-4: `PresentFacts::promote_share` is an `Option` that one arm must `expect`, and the whole path goes through it.**
  - **Where and what:** src/ui/window_frames/present/present_facts.rs:78-125; the caller computes the share for any partial frame, though only `DirectAdaptive` reads it, so `BackbufferCopy` and `Retained` walk the paint rows for nothing.
  - **Target:** `PresentFacts { strategy, capturing, backbuffer_fresh }`. `fn path(self, plan: RenderPlan, promote_share: impl FnOnce() -> f32) -> PaintPath`; only the `DirectAdaptive` partial arm calls it. Private `const fn whole(self, whole: RenderPlan) -> PaintPath`: through the backbuffer when `capturing` or `BackbufferCopy`, else direct; used by `path`'s capturing and whole cases and by `whole_path(.., ByStrategy)`. The `expect` goes. Tests: the four `PresentFacts` literals in present/tests.rs (135, 171, 209, 1493) lose the field and pass `|| share`; the capturing row passes `|| unreachable!()`, as do new partial rows for `BackbufferCopy` and `Retained`, which shows that they do not ask.

- [ ] **DM-4: src/cascade/cascade_key.rs says each plane's rect hash is kept on its `PlaneCascade`; it is not.**
  - **Where and what:** `PlaneCascade` has no such field.
  - **Target:** delete the sentence.

## Batch 4: GPU memory

Files: `src/gpu/{atlas, backdrop, wgpu_backend, surface, device, resource, pipeline}`, `src/gpu/AGENTS.md`

GA-1 and GA-3 are one change.

- [ ] **FR-1, GA-4: At four full pages an insert is refused although items last drawn a frame ago could go, so a frame paints with holes and nothing repaints it.**
  - **Where and what:**
    - src/gpu/atlas/page_list/mod.rs:451, 501 with `GRACE_FRAMES = 1` (src/common/clock_sweep.rs:7): after `grow(Hard)` fails, what the last frame drew is still held, so 9 color icons that go from 400 to 440 px in one frame are refused. `WgpuBackend::submit` returns `()`, the base is `Prev`, and the report is already sealed.
    - Refused: a report and a repaint. One retry an episode leaves the last hole of a zoom, one retry a starved frame spins for ever on a set that never fits, and both still show one frame with holes.
    - Practice: Skia's `GrDrawOpAtlas::addToAtlas`, at its most pages, evicts the least recent plot already flushed (`lastUseToken() < nextFlushToken()`), with no aging; aging matters only below the maximum (https://github.com/google/skia/blob/main/src/gpu/ganesh/GrDrawOpAtlas.cpp).
  - **Target:**
    - `fn evict_for(&mut self, size: U16Vec2, frame: u64, age: u64, evictions: &mut Evictions) -> u32` and the same `age` on `evict_shelf`; both pass it to `is_idle(frame, age)`. `allocate` calls it with `GRACE_FRAMES` before `grow(Budget::Hard)` as today, and once `grow(Hard)` fails, again with `0`, looping while it evicts; then `Err(AtlasError::Full)`.
    - Latches carry the age: `dry: Option<Dry>` with `struct Dry { frame: u64, age: u64 }`, `ShelfDry { frame, size, age }`; each covers a query of the same frame with `age >= self.age` (a larger age admits a subset). `unpin` and `stamp` still leave them, as `last_use == frame` is held at age 0 too.
    - So `Full` means: what this display frame drew, or pins, fills the pages. It is permanent for the scene, so no retry can help and no bound on one is needed. The starvation log stays.
    - Safe: an item drawn or queued for upload this frame has `last_use == frame`; the cutout tables of a plan are pinned; `Backdrops::prepare` stamps the held results first; cached text runs resolve their handles again. An item of the last frame that is needed later in this one is rasterized again.
    - src/gpu/AGENTS.md:195-199: add to the clock bullet: "At four full pages the grace ends: an item this frame did not draw goes, as the other choice is a hole. As Skia evicts any flushed plot at its last page." The sentence that begins "Nothing drawn this display frame or the last goes" and "past them it refuses" follow. Docs of `Filed::Full` and `IconBackend::find` likewise.
    - Tests (page_list/tests, 4 pages of 64², items of 32², so 16 fit): `at_the_hard_cap_a_list_refuses_until_a_frame_frees_one`: 16 at frame 0, the 17th at frame 0 is `Full`, the 17th at frame 1 evicts one and lands. New: 9 at frame 0, 9 others at frame 1: all placed, exactly 2 evictions, all of frame 0's. `the_pool_agrees_with_a_model_over_a_seeded_run`: an evicted item has `last_use < frame`, and `last_use + 1 < frame` while the list could still grow; its `refused > 0` may need a larger share of same-frame inserts. `a_dry_shelf_covers..` gets rows for the age.
  - **Needs:** GA-2 is the matching half for backdrops; either may land first

- [ ] **GA-2: With four result pages full of results drawn this frame, a small backdrop is refused and draws blank on every frame.**
  - **Where and what:** src/gpu/backdrop/backdrops/mod.rs:~594-625: only `Oversized` falls back to scratch, and `Full` leaves the backdrop without a result (17 cards of 500 px). It contradicts src/gpu/AGENTS.md:172, which refuses "a hard cap that refuses an item, which would leave a backdrop the frame draws blank".
  - **Target:** in `Backdrops::slot_for`, `Err(AtlasError::Full) => Kept::Scratch(pool.acquire_scratch(RESULTS, owner, size)?)`, as `Oversized` does. Only `Oversized`, a scratch past the device's limit, then leaves the function, and the `Full` arm in `prepare` (~375) goes as unreachable. AGENTS: "An item past half a page takes a scratch texture" gains "and so does a backdrop result that full pages refuse". Test in the backdrops tests: 4 pages of 64² filled with results of this frame, one more -> `ResultTexture::Scratch`, and no result evicted.
  - **Note:** FR-1 makes it rarer, not unreachable

- [ ] **GA-1: A purge after a dropped build panics: a page opened by that build has no texture when the purge moves its items.**
  - **Where and what:** a build whose acquire fails never commits, so a page is open in the CPU half alone. `purge_atlases` (src/gpu/wgpu_backend/mod.rs:1254) purges first and commits after; the drain moves items off that page, and `AtlasTextures::commit` panics in every build at `.expect("a move's source page was committed")`.
  - **Target:** in `purge_atlases`, commit once before the first `purge`. Extract the round's body: `fn commit_atlases(&mut self, rows: RowUpload)`: an encoder of its own, a `GpuCtx`, `atlas_textures.commit`, the gradient upload on `RowUpload::Upload`, then submit. Call it with `Skip` first, then once per round, with `Upload` on the last. Every open page then has its texture, and waiting moves of a decay land first. Cost: one more submission per purge.
    Tests: atlas_textures/tests.rs: fill page 0, commit, open page 1 with one pinned item and no commit, advance, then commit -> purge -> commit until no more: no panic, the item sits on an open page and reads back its texels. src/host/offscreen/tests/purge.rs: build a frame without its submit, `purge_atlases`, then a frame that equals the reference.
  - **Needs:** with GA-3 (the same loop)

- [ ] **GA-3: Two half-empty pages can trade one item for ever: each decay moves it and stalls, and the other page's stall lifts.**
  - **Where and what:** `is_stalled` compares a `DrainCount` that the drain's own move changes (src/gpu/atlas/page_list/mod.rs:894-907). A model of the packer, run by hand, runs the period-2 cycle through all 12 decays it was given; with a content version it ends after 2.
  - **Target:** `PageList.content: u64`, bumped where an item is placed by `allocate`, where one is freed, and where `grow` enlarges a page; not by a drain's or a shrink's move. `Page::stalled: Option<u64>`; `is_stalled(idx)` is `stalled == Some(self.content)`. `DrainCount` leaves the stall and stays only as the drain choice's local counts. A page that stalled is tried again exactly when contents changed; the counts could also match again after an insert and an equal release that changed the shape.
    Bound: `const PURGE_ROUNDS_MAX: usize = 2 * MAX_PAGES + 1;` (each of 4 pages stalls once, 3 close, 1 shrinks, 1 last round finds nothing) for the loops of `PageList::purge` and `purge_atlases`.
    Tests: the modelled fill on pages of 64²: exactly two decays move, the third moves nothing. `a_drain_that_finds_no_room_stalls_until_its_count_moves` (renamed `.._until_the_contents_change`) and `a_shrink_opens_the_smallest_page_its_items_pack_into` assert `is_stalled(..)` in place of `DrainCount` values.
  - **Needs:** with GA-1

- [ ] **GP3: The mesh pipeline and the cutout bake skip the upload on an empty frame, so their buffers never step down.**
  - **Where and what:** mesh_pipeline/mod.rs:90 returns before `upload_instances`; cutout_tables/mod.rs:135 returns before `self.tables.upload_instances`. `DynamicBuffer::upload_parts` states that an empty upload still ages the window. All other pipelines upload unconditionally. 1 M vertices and 3 M indices keep 29 MB.
  - **Target:** delete `mesh_upload_required` and its two tests. `MeshPipeline::upload` always uploads the three streams; where `instances` is empty, `vertices` and `idxs` are replaced by `&[]` (a culled mesh leaves geometry in the store); else the two `debug_assert!`s stand. `CutoutTables::bake` uploads `&[]` to `self.tables` on its early return; keep the return before any pass. An empty upload in an open window is a compare and a max.
    - Test in mesh_pipeline: 1000 vertices, 3000 indices, 100 instances -> capacities 1024, 4096, 128; after 2·EXPIRY_FRAMES frames with non-empty geometry and no instances -> 256, 1024, 64 (the capacities it is made at).

- [ ] **GF2: After a recovery onto a device with a larger texture limit, a window stays at the old device's smaller extent.**
  - **Where and what:** surface_manager/mod.rs `rebuilt` seeds from `old.size()`, already clamped; the one `resize` caller is a host resize event (src/host/winit/mod.rs:497).
  - **Target:** src/gpu/surface/window_surface.rs: `struct Extent { wanted: UVec2, max: NonZeroU32 }` with `const fn configured(self) -> UVec2` (today's `clamp_extent`), held by `WindowSurface` in place of `max_extent`. `pub(super) const fn wanted(&self) -> UVec2`; `rebuilt` passes `old.wanted()`. `resize` always stores `wanted` and answers whether the configured size changed. `an_extent_holds_inside_the_device` moves onto `Extent::configured`, plus wanted (5000,100) at 4096 -> (4096,100) and at 8192 -> (5000,100).

- [ ] **GF3: Damage canvases have no expiry.**
  - **Where and what:** `RenderStream.canvases: [Option<DamageCanvas>; 2]`, written by `ensure_canvas` alone; src/gpu/AGENTS.md "Scratch decays".
  - **Target:** `struct HeldCanvas { canvas: DamageCanvas, last_use: u64 }`; `ensure_canvas(.., frame: u64)` stamps it; `pub(crate) fn expire_canvases(&mut self, frame: u64)` drops each with `frame - last_use >= EXPIRY_FRAMES`, called by the backend on EVERY painted submit (beside wgpu_backend/mod.rs:485), not only on ones that use a canvas. Test, extending `a_stream_keeps_the_canvases_of_its_last_two_classes`: held at last_use + 119, gone at + 120, the other class kept by its own use.

- [ ] **GF1: A read-back past 256 MiB ends the process on a healthy device.**
  - **Where and what:** device_requirements.rs:99: only `max_texture_dimension_*` come from the adapter; `downlevel_defaults` holds 256 << 20 (wgpu-types limits.rs:660). `create_buffer_inner` refuses more, and device_health.rs asserts. A 10000x10000 offscreen frame asks for 400 MB. Raising it is safe: wgpu-core already caps the adapter's value to u32 where indirect validation needs it (instance.rs:618), and hal caps Linux Vulkan, GL and DX12 near 2 GiB.
  - **Target:** `max_buffer_size: ceiling.max_buffer_size.max(BASELINE.max_buffer_size)` in `against`, so an adapter under 256 MiB is still refused. Bands are refused: what is left is a caller-supplied device at the default limit with a target over 64 Mpx, or a 16384² half-float target, for a multi-buffer map state on every capture. In their place `ReadbackStaging::new` asserts, in release too, `bytes <= gpu.device.limits().max_buffer_size` with the size and limit in the message, and `request_screenshot` and the offscreen docs gain that `# Panics`. `rows_into` reserves `self.row as usize * self.size.y as usize`, as the u32 product can wrap once the limit is up.
    - Tests: `against` at a ceiling of 1 GiB -> 1 GiB; at 256 MiB -> 256 MiB; at 128 MiB -> `Limit { name: "max_buffer_size", .. }`.
  - **Public API:** behavior only: `DeviceRequirements::limits` holds the adapter's buffer limit; two docs gain a `# Panics`
  - **Decided:** the named panic: the caller chooses the size. Refused: a new `ScreenshotRefusal` case, a public enum change for a sizing error.

- [ ] **FR-5, GP4: Retained buffers grow by `reserve_exact`, so a slowly growing scene reallocates on each frame that adds an entry.**
  - **Where and what:** each site clears and refills a kept buffer: src/cascade/engine.rs:357, src/gpu/gpu_paint/gpu_views.rs:107, src/text/cosmic/mod.rs:593, src/widgets/dock/dock_view.rs:557, src/widgets/tabs/tabbed_view.rs:199, src/gpu/pipeline/quad_pipeline/cutout_plan/mod.rs:335-336. No recorded reason for the exact form (searched `.notes/` and the AGENTS files).
  - **Target:** `reserve_exact` -> `reserve` at those seven calls. One-shot outputs keep the exact form (readback_staging, wgpu_image_store, icon_rasterizer, bitmap_raster). No test: the growth is std's. Cost: up to twice the entries' memory.

- [ ] **GF6: `GpuTimings::for_runs` defines its two links twice.**
  - **Where and what:** frame/gpu_timings/mod.rs:176-177 and :179-180.
  - **Target:** delete one pair and its blank `///` line.

- [ ] **GP6: `PassRecorder` keeps a third vertex-buffer slot nothing binds.**
  - **Where and what:** every `.vertex(` under src, tests and benches: slots 0 and 1 only.
  - **Target:** `const BUFFER_SLOTS: usize = 2;`, doc "Vertex-buffer slots: 0 and 1 (a mesh's instances, a shadow's corners)."

## Batch 5: one text position

Files: `src/text/`, `src/widgets/text_edit/`

TX-1 is one change of its own, and WT9 comes after it. WT15 and WT16 share its files.

- [ ] **TX-1, TX-2, TX-3, TX-4, WT3, WT7, WT8: a text position keeps no side at a soft wrap, and hit, caret and selection each place graphemes by their own rule.**
  - **Where and what:**
    - **TX-1/WT3 traced.** `LineMap::byte` (probe/mod.rs:370) drops `Cursor::affinity`. `caret_at` (:137) takes the first run that answers, and cosmic `cursor_glyph` (buffer.rs) accepts `index == glyph.end`, so a byte at a wrap with no dropped space is always the upper row's end. Down from there hits the same byte again.
    - **TX-2 traced** through cosmic's `layout_to_buffer`, congruent branch: one blank past the width is let in and later dropped (`i - 1`), the next one restarts the row at `i + 1`. `last_in_line` is then overwritten by every later run. A narrower fix is incomplete: a line whose *leading* blanks are dropped has no run at or before the byte, and falls to `Caret { 0, 0 }` of the whole block.
    - **TX-3/WT8 traced.** cosmic `hit` treats a point as before the row only for `!rtl && x < 0.0`; `byte_at` adds `left`, so a shorter aligned row falls to `run_end`. In an RTL row x = -1 gives the largest `end`, and x past the right gives glyph 0's start.
    - **TX-4 traced.** `hit` walks a cluster from `glyph.x` rightward whatever the level; 0.9 w gives byte 2, 0.6 w gives 4, 0.4 w gives 0.
    - **Clusters.** `cursor_glyph` and `hit` work per glyph, not per cluster. A cluster of two advancing glyphs that ends a row (a Devanagari i-matra and its base) draws its end caret after the first glyph, and a click on that glyph's right half answers the cluster's end. The walker below merges a cluster's glyphs, which closes it.
    - **WT7 traced.** Flutter resolves it the same way: `RenderEditable.getWordAtOffset` reads "upstream affinity is effectively -1 in text position" ([source](https://api.flutter.dev/flutter/rendering/RenderEditable/getWordAtOffset.html)).
    - **WT8, arrows.** `README.md:257` already lists logical arrow motion in right-to-left text under "Not yet implemented". It is a recorded gap, not a bug to file. Home and End are not covered by that entry and are wrong against their own doc.
    - The rich-text proposal wants exactly this: "a range holds an anchor, a head, an affinity and a goal x", and step 3 asks for "a probe's caret, hit and selection rects". Its rope "position" (row and byte column) is another type; it should take another name when it lands (Zed calls it `Point`).
  - **Target:**

    **1. The type.** New file `src/text/text_pos.rs`, module `pub(crate) mod text_pos` in `src/text/mod.rs`. Not under `probe/`: the edit state stores it with no probe alive.
    (Declared in the proposal.)
    No `From<usize>`: a caller names the side. `TextAffinity`, not `Affinity`, as cosmic's `Affinity` is a different enum in reach of the same files.

    **2. The row.** New file `src/text/probe/text_row.rs`, private to `probe`.
    (Declared in the proposal.)
    - `new`: `bytes` is the least `glyph.start` to the greatest `glyph.end`; for a glyphless row `0..run.text.len()`.
    - `for_each_grapheme`: array order. Consecutive glyphs with equal `start` and `end` are one cluster: start with the first glyph's `x` and `w` unchanged, and for each further one `right = (x + w).max(g.x + g.w)`, `x = x.min(g.x)`, `w = right - x`. Keep the one-`char` shortcut. The graphemes share the cluster's width in reading order, from its right edge when RTL: the body now in `push_run_selection_rects:286-313`.
    - `caret_x`: `index = index.max(bytes.start)`. `leading` is `leading_x` of the first grapheme that starts at `index`; `trailing` is `trailing_x` of the grapheme with the greatest start below `index`. Upstream answers `trailing.or(leading)`, Downstream `leading.or(trailing)`, then `expect`: one always exists, as `index` is either the row's start or past it. This covers an index inside a grapheme (after it, as `cursor_xy_walks_with_the_paragraph_direction` pins), the row's end, and a byte whose blank the wrap dropped (TX-2).
    - `hit`: a glyphless row gives `downstream(0)`. For `x` outside the row's extent, the paragraph's direction decides, as cosmic does past the right edge and for its stated reason (mixed directions): the side the paragraph starts on gives `downstream(bytes.start)`, the other `upstream(bytes.end)`. Write the test as `x < left`, then `!(x <= right)`, so a NaN answers as past the right. Inside, take the grapheme of least distance to `x`, the first on a tie, so a rounding gap between two glyphs has an answer; `(x < g.x + g.width / 2.0) != g.rtl` gives `downstream(g.start)`, else `upstream(g.end)`. This is Parley's `Cursor::from_point` ([source](https://docs.rs/parley/latest/src/parley/editing/cursor.rs.html)).

    **3. The probe**, `src/text/probe/mod.rs`. cosmic's `hit` and `cursor_position` are no longer called.
    (Declared in the proposal.)
    - `row`: walk the runs of `cursor.line`, keeping the current row. Stop before a row that starts past the index, or, Upstream, one that starts at it while the kept row ends at it. So: the last row that starts at or before the index; the line's first row when none does; the upper row only when Upstream and no byte was dropped between the two. `expect` a row, as every hard line lays out at least one.
    - `caret`: `row`, then `caret_x - left`; a glyphless row keeps `empty_line_x`.
    - `hit`: `point.y < 0.0` gives `downstream(0)`; else the first run with `point.y < line_top + line_height`; past the last, `upstream` of the shown text's end. Both ends are today's answers, which Down on the last row relies on. The row's index maps through `LineMap::byte`, the affinity unchanged.
    - `row_range`: both ends through `LineMap::byte`.
    - `selection_rects`: unchanged in result; `push_run_selection_rects` takes a `&TextRow` and visits `for_each_grapheme`.
    - Nothing shaped: `caret` as today, `hit` gives `downstream(0)`, `row_range` gives `0..text.len()`. The mono metric: `mono::nearest_byte` becomes `mono::hit(text, target_x, font_size) -> TextPos`, the same byte, Downstream at byte 0, Upstream at the text's end, else Upstream when `target_x` is left of that byte's x.
    - Nothing allocates; `long_multiline_selection_alloc_free` still holds.
    - Fix the docs: the module's "stays private to this file" becomes "to this folder", and `caret_at` no longer cites `cursor_position`.

    **4. The text field**, `src/widgets/text_edit/`. All crate-private.
    - `EditState::caret: TextPos`, not a second `caret_affinity` field: with one value, a writer cannot set the byte and leave a stale side. `selection` and `drag_anchor` stay bytes. `GoalColumn::caret: TextPos`.
    - `normalize`: repairs the byte; if it moved, the side becomes Downstream.
    - `SelectionState` (history) keeps bytes; undo and redo restore a Downstream caret. `replace_range` and `apply_history` set Downstream.
    - `Editor::caret() -> TextPos`, `press(at: TextPos, …)`, `drag_to(at: TextPos)`, `arm_drag(at: TextPos)`, `select_range(anchor: usize, caret: TextPos)`, `move_caret(to: TextPos, motion)`. Every grapheme, word and document move and `select_all` pass `downstream`. A double-clicked word passes `upstream(word.end)`, so its caret stays on the word's row where the row breaks right after it.
    - `press` with two clicks (WT7): `under` is `prev_grapheme_boundary(text, at.byte)` when Upstream, else `at.byte`; select `word_range_at(text, under)`. `word_range_at` loses its `prev` arm: it answers the run that holds the byte, and `byte..byte` for whitespace or the text's end.
    - `ProbeTarget::byte` becomes `ProbeTarget::pos(self, probe, from: TextPos, caret: Caret, x) -> TextPos`: Above on the first row `downstream(0)`, else `hit`; Below `hit`; RowStart `downstream(probe.row_range(from).start)`; RowEnd `upstream(probe.row_range(from).end)`. The two off-edge points go.
    - `Shown::caret`, `GeometryInput::caret`, `ViewUpdateInput::caret` (was `caret_byte`) and `ViewState::last_followed_caret` are `TextPos`, so a caret that changes row at one byte resets the blink and is scrolled to. A composition's caret is `downstream(caret + cursor)`.
    - `bench.rs:57` and about 150 test lines read or set `caret`: a mechanical edit to `.caret.byte` and `TextPos::downstream(n)`.

    **5. Tests**
    - `text/tests/geometry.rs`, a wrap with no space: `"a" * 20` at 16 px, `a` = `caret_at(1).x`, width `8.5 * a`, lh = 19.203125; premise rows `0..8`, `8..16`, `16..20`. `caret(upstream(8))` = (8a, 0); `caret(downstream(8))` = (0, lh); `caret_at(8)` equals the latter. `row_range`: `upstream(8)` 0..8, `downstream(8)` 8..16, `downstream(20)` 16..20. `hit((0, 1.5 lh))` = `downstream(8)`; `hit((8.4a, 0.5 lh))` = `upstream(8)`.
    - TX-2: `"hello  hi hello"` at width 38; premise rows `0..5`, `7..9`, `10..15`. `caret_at(5) == caret_at(6)` = (36.1328125, 0) (9.4609375 + 9.328125 + 2 * 3.875 + 9.59375); today byte 6 answers row 3. `caret_at(7)` = (0, lh). (`"hello  world"` will not do: "world", 43 px, is wider than such a width and would split by glyphs.)
    - TX-3: `"wwwwww\nabc"`, width 300, Right and Center: `hit((0, 1.5 lh))` = `downstream(7)`, `hit((size.w + 1, 1.5 lh))` = `upstream(10)`. Four Hebrew letters (42 px): `hit((-1, 0))` = `upstream(8)`, `hit((43, 0))` = `downstream(0)`.
    - TX-4: extend `a_selection_inside_an_rtl_ligature_follows_its_carets` with the merged glyph through a gated `TextRow` helper: x at 0.9, 0.6, 0.4, 0.1 w gives `downstream(0)`, `upstream(2)`, `downstream(2)`, `upstream(4)`; `caret_x` at 0, 2, 4 gives w, w/2, 0.
    - Clusters: a hand-built LTR row of two advancing glyphs, both over bytes 0..6 with text "कि", x 0 w 4 and x 4 w 10: `caret_x(6)` = 14 for both sides, `hit(3)` = `downstream(0)`, `hit(8)` = `upstream(6)`.
    - `multiline.rs`: extend `soft_wrapped_motions_move_by_visual_row` with 60 `a`s in one word. End from 0 gives `upstream(n)`, premise `0 < n` and `2n < 60`; Down, Down from 0 gives `downstream(n)`, `downstream(2n)`; Home from `n + 3` gives `downstream(n)`, and Home again stays; End from 3 gives `upstream(n)`. A two-row Hebrew field: Home and End from the middle of row 2 give `row_range`'s start and end. Move the misplaced doc comment (the "Soft-wrapped motions" paragraph now sits on `vertical_moves_keep_a_goal_column`) back to this test.
    - WT7: in `multi_click.rs`, "foo-bar", a double click at 3/4 of the second `o` selects 0..3, at 1/4 of `-` selects 3..4. In `word_nav.rs`, `at_word_end_picks_previous` becomes (5, 5..5) and `end_of_buffer` (11, 11..11).
    - Existing tests that must stay green unchanged: `byte_at_xy_cosmic_path_hits_each_caret_and_clamps`, `caret_and_hit_test_round_trip_in_block_local_space`, the two middle-cut tests, `a_truncated_run_hits_inside_its_kept_prefix`.
  - **Public API:** behavior only, no item changes. `caret_at(byte)` at a wrap that drops no space answers the lower row's start, not the upper row's end; a byte whose blank the wrap dropped answers the end of the row before it; `byte_at` left of a centered, right-aligned or RTL row answers that side's edge, and inside an RTL ligature the right half. State the wrap rule in both docs. Darkroom reads only `size()`, so no caller moves.
  - **Decided:** `TextPos`, `hit`, `caret` and `row_range` stay crate-private, as no caller outside the crate exists; exporting them later changes `byte_at` and `caret_at` alone.
  - **Needs:** land as one change, before WT9. The `TextRow` walk makes TX-9 easier to do after it.

- [ ] **WT9: a click while the input method composes lands past where it was aimed.**
  - **Where and what:** input_pass.rs:105 hits `ed.text()`, while mod.rs paints `composition.splice(…)`. Reachable on macOS: winit 0.30.13's `mouseDown:` only queues the click and never unmarks the text, so the composition lives on. A mapping needs a guard: the host may have replaced the buffer since the paint, and a mapped byte could then fall inside a character.
  - **Target:** `Composition` gains `at: usize`, set by `splice`.
    (Declared in the proposal.)
    `painted_over` answers `Some(&display)` only while `active` and while `display` without `at..at + preedit.len()` equals `text`; it is asked on a held press alone. `buffer_pos`: `byte < at`, or `byte == at` Upstream, unchanged; `byte > at + len`, or equal and Downstream, minus `len`, side kept; anything between, `downstream(at)`. `InputPass` takes `composition: &Composition`, last pass's, as `roll` runs after it; a held press hits `painted_over(text)` and maps back, else hits the text. Test in tests/ime.rs: "abcd", caret 2, preedit "かな" (6 bytes). A click at the display run's caret x for byte 9 gives buffer byte 3 (9 - 6); one at byte 5, inside the preedit, gives 2; one at byte 1 gives 1.
  - **Needs:** TX-1

- [ ] **WT15: word movement from inside a word stops at marks the word holds.**
  - **Where and what:** unicode.rs:98-107 segments `text[from..]` and `text[..from]`. "don't" at 4: the prefix "don'" ends in a lone `'`, class Other, so prev is 3. "3.14 x" at 1: ".14" starts with a lone `.`, so next is 2.
  - **Target:** segment from the hard line's edge, where UAX #29 always breaks (WB3a, WB3b), and select by bounds:
    ```rust
    pub(super) fn next_word_boundary(text: &str, from: usize) -> usize {
        let start = line_range_at(text, from).start;
        let segments = text[start..]
            .split_word_bound_indices()
            .map(|(i, seg)| (start + i, seg))
            .skip_while(|(i, seg)| i + seg.len() <= from);
        scan_run(segments, |i, seg| i + seg.len()).unwrap_or(text.len())
    }
    pub(super) fn prev_word_boundary(text: &str, from: usize) -> usize {
        let end = line_range_at(text, from).end;
        let segments = text[..end].split_word_bound_indices().rev().skip_while(|(i, _)| *i >= from);
        scan_run(segments, |i, _| i).unwrap_or(0)
    }
    ```
    Both still run on into the next or previous line past whitespace. Rows for `word_boundary_helpers_step_word_then_skip_whitespace` (from, next, prev): ("don't", 4, 5, 0), ("3.14 x", 1, 4, 0), ("ab\ncd", 3, 5, 0). Every existing row keeps its values.
  - **Needs:** same file as WT7's `word_range_at`

- [ ] **WT16: `max_chars` can cut a paste inside a grapheme cluster.**
  - **Where and what:** editor.rs:333 cuts at `char_indices().nth(room)`. `EditState::repair_offset` (edit_state.rs) already is the wanted step: clamp, then back to a grapheme start.
  - **Target:** move `repair_offset` to unicode.rs as `pub(super) fn floor_grapheme_boundary(text: &str, offset: usize) -> usize`, used by `normalize` and by `capped_prefix`: `Some((byte, _)) => &s[..floor_grapheme_boundary(s, byte)]`. The cap stays in scalars, as documented; a cluster that does not fit is dropped whole, and `replace_selection` already drops an input with nothing left. Test beside `max_chars_counts_chars_not_bytes`: the family emoji of 5 scalars (18 bytes) pasted under a cap of 3 leaves ""; "a" plus it leaves "a"; under a cap of 6, "a" plus it stays whole (1 + 5).
  - **Public API:** behavior only: `TextEdit::max_chars` never splits a cluster; one clause in its doc

- [ ] **TX-5: the wrap floor loses the first glyph of a word that starts with a multi-glyph cluster.**
  - **Where and what:** geometry.rs:114-120 resets on every glyph whose `start` is a break; cosmic gives all glyphs of a cluster one `start` (shape.rs, "Adjust end of glyphs"). For "ab x\u{302}wwww": `x` adds its width, then the mark, also at 3, resets it. Glyphs sort by `(start, idx)`, so in RTL the mark comes first and only its zero width is lost.
  - **Target:** in `SegmentScratch::intrinsic_min_width`, `let mut cluster = None;` before the glyph loop; the reset runs when `cluster != Some(g.start) && breaks.binary_search(&g.start).is_ok()`; then `cluster = Some(g.start)`. Test: row `("ab x\u{302}wwww", "x\u{302}wwww")` in `cosmic_intrinsic_min_tracks_the_widest_unbreakable_segment`, with a premise that the second text's first two glyphs share `start` 0. If Inter shapes them as one glyph the premise fails and another uncomposed pair is needed.
  - **Public API:** none (behavior: `WrapWithOverflow` no longer splits such a word)

- [ ] **TX-6: the y-cull drops a line whose ink still reaches into the clip.**
  - **Where and what:** cosmic/mod.rs:463-472 culls by the line box alone. At 40 px and leading 1.0 the baseline is 34.6 px down, so a `g` ends about 43 px, past its 40 px box. `encoder.rs` replays a cached complete template with every line and clips it, so one scroll position does draw two ways. `run_key` carries no bounds. Refused: widening by the block's `ink`, which knows only the first line's top and the last line's bottom; widening by a whole line, a guess that a tall fallback face can pass.
  - **Target:**
    (Declared in the proposal.)
    `GlyphInk::ink` returns `RunInk`; per glyph `above = max(line_top - ink_top)`, `below = max(ink_bottom - (line_top + line_height))`, both from 0. `ShapedBuffer` and `ShapedRun` hold `line: LineOverhang`; both `ink` callers (mod.rs:388, :662) store it. In `extract_glyphs`: cull above when `(line_top + line_height + below) * scale + origin.y + CULL_SLACK_PX < bounds_top`, below when `(line_top - above) * scale + origin.y - CULL_SLACK_PX > bounds_bot`, with `const CULL_SLACK_PX: f32 = 3.0` in physical px: at most half a pixel for the rounded baseline, under one for the origin's whole-pixel part, and under one for the raster rounding outward, 2.5 in all, up to a whole pixel. Test: `"g\ng"` at 40 px, leading 40, scale 1, origin 0: bounds from y = 41 place 2 glyphs and report nothing culled; from y = 50 place 1 and report culled; the mirror below with `"Å\nÅ"` and bounds that end 1 px above row 2's box.

- [ ] **TX-9: every probe query compares the whole text again under a lease that already proved it.**
  - **Where and what:** `layout` ends in `root` or `resolve`, both through the checked `hit`, and holds the borrow until the probe drops, so the compare in `shaped_run` cannot fail. But the same frame already copies and hashes the text (`intern`), and `reconcile` compares it on an edit; and a caret query walks every row up to its own. So the share is unknown and may be small. The rich-text plan shapes one paragraph a run, which removes the case.
  - **Target:** move the test-only `resident_run(key)` out of the gated impls of `ShapedBufferCache` and `CosmicMeasure` as `pub(super)`, and have `TextProbe::shaped` call it in place of `TextShapeRequest::for_key` and `shaped_run`, with a `debug_assert!` that the entry `holds(self.text)`. No second lookup is added under a new name.
  - **Needs:** M6 confirms it; TX-1, as it rewrites `shaped`'s callers

- [ ] **TX-10: two text-edit tests repeat the shaping key's own halign test.**
  - **Where and what:** align_per_line.rs:130-217 calls `TextShaper::measure` alone, no widget; tests/key.rs:247 covers the same keys. `line_align` is still read by that suite at :251 and :346, so its visibility and doc stay.
  - **Target:** in `cache_key_collapses_halign_when_unbounded`, inside the loop, add `assert_eq!(key(&mut c, halign, None).line_align(), LineAlign::Auto)` and the bounded key's `line_align()` against a table: Left → `Left`, Center → `Center`, Right → `Right`. Delete `cache_key_distinguishes_halign` and `unbounded_halign_collapses_to_auto_in_key`, and any import only they used.

## Batch 6: edit sessions and commits

Files: `src/widgets/{text_edit, drag_value, editable_label, slider, bound_num, color_picker, splitter, axis_keys.rs, tests}`, `src/widgets/AGENTS.md`

In this order: the session protocol, the drag value, the picker, the splitter, then the number rules.

- [ ] **WT1: A field's own edit menu ends its session, so a mouse pick commits and closes a DragValue or EditableLabel, and a buffered field drops the edit.**
  - **Where and what:** menu_item.rs `focusable(true)`; input/mod.rs `on_pointer_pressed` moves focus on the left press; text_edit/mod.rs:358, 455; drag_value/mod.rs:465;
    editable_label/mod.rs:260. Release frame of a buffered field: `show_menu` edits the draft, then pass B finds `!was_focused && draft != shown` (mod.rs:338) and resets it.
    Worse, if focus came from the keyboard, `MenuLanding::land` moves focus into the menu as it opens, so the wrapped editor closes on the
    right click alone. Also: a field that turns disabled skips `show_menu`, so its `TriggerRow` stays open and the menu comes back when the field is enabled again.
    Native practice: Qt's `QLineEdit::focusOutEvent` does not emit `editingFinished` when the focus goes to a popup whose parent is the line edit
    ([source](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qlineedit.cpp)).
  - **Target:**
    - text_edit/mod.rs, the protocol, documented there:
      (Declared in the proposal.)
      `blur` clears the focus when it is `id` or `ui.is_focus_within(Menu::menu_id(id))`.
    - `EditField::pass`, in order: (1) disabled: `TextEdit::blur(ui, id)`. (2) Not disabled and `response.right.clicked()`: `ui.set_focus(id)`, as browsers
      and Qt focus on the secondary press. (3) `let mut in_session = TextEdit::in_session(ui, id); response.focused = in_session;` so the look, selection wash and caret hold.
      (4) `input_scope`, caret, wash, `ViewUpdateInput.focused` read `in_session`. (5) Keys, `ime_preedit` and `request_ime_area` read the real
      `ui.focus() == Some(id)`: a menu opened by `Menu::open_at` on another field must not take the focused field's keys or preedit. (6) `roll_focus` moves BELOW `show_menu`
      and takes `in_session` computed again there, so a close that ends the session reports in the same pass. (7) The `!metrics_valid()` branch calls
      `Menu::close(ui, id)` first, as it records no menu.
    - `Editor::show_menu`: when the menu's response is `closed()` and `ui.focus().is_none_or(|_| ui.is_focus_within(menu.id))`, `ui.set_focus(field.id)`. It must be in this
      pass: `Focus::reconcile` returns focus only after pass B, which would already see a blur. An outside press on another widget keeps the focus there, so the session ends and commits;
      one on nothing only dismisses the menu.
    - `InputPass { in_session: bool, takes_keys: bool, .. }` in place of `is_focused`: select-all arm/disarm on `in_session`, the early return on `!takes_keys`.
    - view_state.rs: `was_focused` -> `was_in_session`, `FocusPass { focused, .. }` -> `SessionPass { held: bool, frame: u64 }`, `roll_focus` -> `roll_session`, `FocusEdges` -> `SessionEdges`.
    - Wrappers: `closed = committed || canceled || !TextEdit::in_session(ui, id)`; if `closed`, `TextEdit::forget_session(ui, id)`. The same call where `show` closes an open editor
      because it is disabled or not editable. `stop_editing`: `TextEdit::blur(ui, id)`, and for `Canceled` also `forget_session`.
    - `Menu::open_at` on an unfocused field needs no owner call: it steals no focus; the open menu is a session of its own, which commits as the menu closes unless the focus was
      inside the menu or nowhere, when the field takes it. `open_menu_exclusively_owns_ordered_edit_shortcuts` and `context_menu_cut_copy_paste_clear` hold as written.
    - widgets/AGENTS.md, one bullet: "**A field's edit menu is part of its session**", with the Qt source. Docs of `TextEditResponse::{committed, focus_lost}` say the menu keeps the session.
    - Tests (context_menu.rs), clipboard "9", one table over {live, buffered, EditableLabel, DragValue} starting at "5", all selected: right click, press Paste, release:
      text "9", editor open, focus on the field, no `committed` and no `focus_lost` in any pass; Enter: exactly one commit, "9" (`committed_text: Some("9")` for the two buffered ones, 9.0 for the
      drag value). Cases: right click on an unfocused buffered field "5", Select All, right click, Paste, Enter -> `Some("9")`; the editor opened by Enter on a Tab-focused DragValue survives the right click;
      a press on the disabled Cut row, then Escape, keeps the session; a press on another widget with the menu open commits once; a field disabled with its menu open shows no menu when enabled again.
  - **Public API:** behavior only: a right click focuses the field; the field's own menu fires no `focus_lost` / `committed`
  - **Needs:** WT5 (same protocol, one change)

- [ ] **WT5: A DragValue or EditableLabel reopened on the next recorded frame resumes the ended session: nothing selected, old caret, old draft.**
  - **Where and what:** Enter leaves `last_pass = { focused: true, N }`; `was_focused(N + 1)` holds (view_state.rs:43). Frames are recorded on demand, so N+1 can come seconds later: type 7 2 Enter, wait, type 5
    -> buffer "725.0". `EditableLabel` committed and restarted by the app in that frame skips the draft reset (mod.rs:338).
  - **Target:** `TextEdit::forget_session` (WT1) wherever a wrapper goes from its editor to its label or chip. The frame test in `was_in_session` stays, for a field its caller stops recording.
    Tests: spin.rs `typing_into_the_focused_chip_replaces_the_value` gains 7, 2, Enter, then 5 on the very next frame -> buffer "5", Enter -> 5.0; editable_label: over "A" type "B", Enter,
    the caller keeps "A" and calls `start_editing` in the commit frame -> next frame the draft is "A", all selected; typing "C" and Enter gives `Some("C")`.
  - **Public API:** behavior only (the bug)
  - **Needs:** lands with WT1

- [ ] **WT4, WT11: An open DragValue editor writes and commits a value nobody typed.**
  - **Where and what:** drag_value/mod.rs:458-462 parses the seed back on every editing frame: 150 under `range(0..=100)` becomes 100 on opening, 0.13 under `step(0.25)` becomes 0.25, an outside change is
    overwritten. :476-480 commits an unchanged session. The rule is decided: `ValueResponse::committed` ("an edit ended by Enter or focus loss ... A commit is of a change") and widgets/AGENTS.md landed in `fcf839530`
    ("Value widgets commit a change only"); the test that pins the opposite (`unparseable_and_non_finite_drafts_commit_without_writing`, `aaaeb9110`) is older. The AGENTS exception is for a text edit,
    which returns `TextEditResponse`. Qt agrees: `editingFinished` is not emitted without a text change.
  - **Target:** (drag_value/mod.rs); a flag beside today's `original` would still let Escape restore over an outside change, so the base follows the value until the first edit:
    (Declared in the proposal.)
    In `show_editing`: before the field records, `if !draft.typed && !value.stored().same_bits(draft.base) { draft = Draft::of(&value); TextEdit::forget_session(ui, id); }` (the new number shows, all selected);
    after it, `draft.typed |= edited.changed`; `changed` is `restore(base)` on a cancel, `parse_from` when `typed`, else false; `committed = edited.committed && !value.stored().same_bits(draft.base)`.
    `Num::same_bits` becomes `pub(crate)`. While typed, the parse runs each frame, the committing one included, so a deferred caller is served. Fix the comment on `Editing`; the doc of `DragValue` says `committed`
    "once per gesture that changed the value".
    Tests: 150 in `0..=100` and 0.13 by 0.25, open + Enter and open + blur: value kept, `(false, false)`, editor closed; value 5 -> 9 under an untouched editor: buffer "9.0", Escape leaves 9; type 7 after that,
    Escape -> 9; the four bad drafts now `(false, false)`. `set_edit_buffer` also sets `typed`. `deferred_commit.rs` gains the editable drag value: click, click away -> `(false, false)`.
  - **Public API:** behavior only: `DragValue` no longer reports `committed` for an edit that leaves the value as it was.
  - **Needs:** `forget_session` (WT1/WT5)

- [ ] **WT13: `start_editing` right after `stop_editing(Canceled)` forgets the value to restore.**
  - **Where and what:** drag_value/mod.rs:636-643 replaces `Canceling` with `Opening`; the live binding still holds the typed 42, which then seeds the editor. Public API, no caller in the repository.
  - **Target:** with WT4's enum. `start_editing`: `Editing` and `Opening` stay; `Canceling { restore }` -> `Opening { restore: Some(restore) }`; the rest -> `Opening { restore: None }`. The opening show restores first (its result is the frame's
    `changed`), then `Draft::of`. `stop_editing(Canceled)`: `Editing(draft)` -> `Canceling { restore: draft.base }`; `Opening { restore: Some(n) }` -> `Canceling { restore: n }`; else `Idle`.
    Test, third case of `a_caller_starts_and_stops_the_edit`: 5, type 42, cancel, start, frame -> buffer "5.0", value 5; Escape -> 5, no commit.
  - **Needs:** WT4

- [ ] **WT10: An idle single-line buffered field over text with a line break reports `changed` on each pass and hands over a rewrite nobody typed.**
  - **Where and what:** mod.rs:331-344 refills the draft from the raw text, `enforce_single_line` (editor.rs:391) cleans it and sets `edited`. Real in Darkroom: `const_editor::text` over a string constant with a break loses it on
    a click in and out. `sanitize_single_line` returns an owned `String` on a break, so calling it per frame would allocate.
  - **Target:** unicode.rs `pub(super) fn push_single_line(out: &mut String, s: &str)` holds the loop (a plain `push_str` when break-free); `sanitize_single_line` calls it in its owned branch. `buffered_pass` fills `shown` by
    `push_single_line`, or `push_str` when `self.multiline`. Doc of `TextEdit::buffered`: a break in `current` shows as a space, and an unedited field hands nothing back.
    Tests: `a_buffered_field_hands_over_a_changed_draft_on_commit` gains `[Value("a\nb"), Focus, Press(Enter)]` -> all `None`, with `changed` false on each frame, and `[Value("a\nb"), Focus, Type('x'), Press(Enter)]` ->
    last `Some("xa b")`.
  - **Public API:** behavior only (the bug)

- [ ] **WR-1: The color picker reports `committed` when the bound color did not change.**
  - **Where and what:** color_picker/mod.rs:400-403 never compares. Traced: a click on the swatch of the current color; the hue bar over black; a channel editor opened and left. `History::push` drops a color already first, so
    the row gains nothing when the color is its newest; the showcase's own `recent.insert(0, ..)` does gain a duplicate. On gray, `to_color()` does not depend on the hue (chroma is exactly 0 in both models), but it can
    differ from the bound color by an ulp, so a hue drag there rewrites it.
  - **Target:** (color_picker/mod.rs):
    (Declared in the proposal.)
    - Seeding (`written != Some(*color)`): if `written` is `None` or `*color != settled.color`, `settled = { *color, from_color(..) }` as today; then `coords = settled.coords.with_model(model)`. So a deferred caller that puts the settled
      color back gets its axes back.
    - `Writes` gains `from: ColorCoords` (the axes after seeding) and `editing: bool` (a channel editor is open after its show). `apply` takes the axes branch only if `state.coords.to_color() != writes.from.to_color()`: a second
      conversion, on frames an axis moved.
    - `committed = writes.committed && *color != settled.color`; the history push needs `committed && writes.remember`.
    - Then `if committed || (!writes.editing && *color == settled.color) { settled = { *color, state.coords } }`: the second half keeps the hue black was given.
    Test: a "picker" part of `a_gesture_that_moves_nothing_commits_nothing`: swatch of the current color, hue bar over black, hue bar over `0x808080` (bits unchanged), open and blur R: each `(false, false)` on every frame,
    `history.peek()` unchanged. A field drag that ends on another color commits once. `keyboard_nudges_leave_the_history_alone` holds.
  - **Public API:** behavior only (the documented contract)
  - **Needs:** WT11 closes the same gap for other callers of `DragValue`

- [ ] **WR-2: Escape in a channel editor of the picker does not bring the color back.**
  - **Where and what:** `value_cell` edits a rounded copy: hue 223.7° shows 224; type 5, Escape -> `with_hue(224/360)`. R, G, B rebuild from bytes. With WT11 an unchanged blur also closes with no commit, so "canceled" cannot
    outrank the rest of `Writes`: the blur frame is also the press frame of the strip that took the focus.
  - **Target:** in `value_cell`, `reverted = editing && !DragValue::is_editing(ui, value_id) && !edit.committed && !edit.response.disabled`; when set, `edit.changed = false`, so the rounded value is not written. `CellWrite` gains `reverted` and
    `editing`, and `Writes::typed` folds both. In `apply`, after the exact, axes and alpha branches: `else if writes.reverted && !writes.axes { state.coords = settled.coords.with_model(state.coords.model()); settled.color }`. No
    `CellEnd` enum: `pick` answers another question.
    It also covers a value typed back to the shown number (5, then 224, Enter): no commit, and the exact 223.7° returns.
    Test: `ColorCoords::new(Okhsv, 0.6214, 0.437, 0.613).to_color()` with alpha 0.333, for H, S, R and A (alpha on) and V (alpha off): one frame, keep `color` and `coords`; focus, type 9, frame (premise: color moved), Escape,
    frame: `(true, false)`, color and coords equal the start bit for bit. Black with hue 200/360: type 9 in R, Escape -> black, hue still 200/360.
  - **Needs:** WR-1; WT4/WT11 first

- [ ] **WR-10: A swatch click changes the opacity of a picker that shows no opacity.**
  - **Where and what:** color_picker/mod.rs:608-613 against :479 and :528, where the hex field and R, G, B keep the bound alpha. The type's doc: "Each control writes only the part of the color it owns". No test or caller relies on
    the present behavior; the showcase's second panel (alpha off, `Fixed(recent)`) shows the bug.
  - **Target:** `fn swatch_row(&mut self, ui: &mut Ui, alpha_on: bool, swatches: SwatchRow<'_>)`; the pick is `if alpha_on { color } else { color.with_alpha(self.writes.alpha) }`. Doc of `ColorPicker::alpha`: "Off, the panel keeps the bound
    color's opacity, whatever a swatch holds." Test: binding alpha 0.5, `Fixed(&[opaque red])`: click -> alpha 1.0 with `alpha(true)`, 0.5 with it off, red in both.
  - **Public API:** behavior only

- [ ] **WS-4: A divider held by its content's floor has a dead zone.**
  - **Where and what:** splitter/mod.rs:183 takes the bound size, `Panes::arranged_size` the drawn one. `Ratio(0.1)`, 1001 px, rigid 300 px first pane: seam drawn at 300.5, drag starts from 100.5. `Fixed { First, 100 }` with rigid content has NO
    dead zone: a fixed track reads no content floor (grid_track_store.rs `resolve_axis`), so it is drawn at 100. A fixed split shows the bug when the FILL pane is rigid: `Fixed { Second, 150 }` in 401 px with a rigid 300 px first pane
    draws the seam at 300.5 (the fixed track yields to 100), against a computed 250.5.
  - **Target:** `Panes::seam_center(self, ui: &Ui, rule: f32) -> Option<f32>` = `axis.main(first.layout_rect?.size) + rule * 0.5`; `Seam` gains `center: f32` from it (`seam` is `None` without it). The drag latches `seam.center`, the keys step from it.
    `center` and `SplitSize::first_of` go.
    Tests: the ratio case: drag +50 -> first pane 350, `Ratio(0.35)`; ArrowRight -> 310, `Ratio(0.31)`; the fixed case: drag +50 -> panes 350 and 50, `Fixed { Second, 50 }`. `ratio_at_maps_center_edges_and_floors` fills the new field.
  - **Needs:** with WS-7

- [ ] **WS-7: `Splitter` commits gestures that change nothing.**
  - **Where and what:** splitter/mod.rs:241-242. A second End, a drag out and back, a double click at half: each commits. The dock and Darkroom do not read it.
  - **Target:**
    (Declared in the proposal.)
    `start` is this frame's `size` at the latch. `committed = !disabled && (drag.stopped() && state.drag.is_some_and(|d| size.differs(d.start)) || synced && state.sync.and_then(|s| s.commit_from).is_some_and(|from| size.differs(from)))`. Next
    `sync`: on a resize, `commit_from` is an unlanded one carried over, else `Some(size)` for a key or reset, else `None`; a sync that did not land stays; else `None`. `drag` lives while the drag is live.
    Tests: `a_focused_divider_moves_by_the_keys_within_the_floors` gains a second End and a second Home, 0 commits each (`moved` becomes a column); 200.5 -> 300.5 -> 200.5, release: 0 commits, `Ratio(0.5)`; a double click at half: 0.
    The existing drag test keeps its one commit on the release and one on the reset.
  - **Public API:** behavior only (the documented contract)
  - **Needs:** with WS-4

- [ ] **WS-13: The splitter builds its key map from a scroll's.**
  - **Where and what:** splitter/mod.rs:221-224, :347-360; widgets/AGENTS.md "One key map per role".
  - **Target:** axis_keys.rs `pub(crate) const SPLITTER_X: Self` (Left/Right, no page, Home/End) and `SPLITTER_Y` (Up/Down, same), written out, one doc with the
    [APG window splitter](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/) link; `KEYS_Y` goes, `SCROLL_X_ALONE` stays the scroll's alone. No new test: the key test covers X; add one Down row on a `col` splitter,
    0.5 -> 0.525 over a 400 px span.
  - **Needs:** with WS-4/WS-7

- [ ] **WT2: A step grid with a nonzero min often loses its last step.**
  - **Where and what:** bound_num/mod.rs:125. Replayed: `4.2..=4.6` by 0.1 gives 3 steps, `3.1..=4.1` 9, `36.6..=37.4` 7; over 61,642 decimal ranges today's test loses the last step in 16,478, the target in none, and a bound a
    millionth of a step short still floors in all.
  - **Target:** `let slack = f64::EPSILON * (bound.abs() + self.anchor.abs() + span.abs());` compared with `<=`. It is a proven bound: half an ulp each for the bound and the anchor, and for the difference, the step times the count, and the
    product, is `EPSILON * (0.5 * (|bound| + |anchor|) + 1.5 * |span|)`, and `|span| <= |bound| + |anchor|`. The doc comment of `steps_to` says that instead of "the span and the product". Infinite bounds still fall through
    (NaN and inf compare false). Tests in `a_step_grid_snaps_from_min_inside_the_bounds`: `4.2..=4.6` by 0.1 at 9 -> 4.6; `3.1..=4.1` -> 4.1; `4.6..=4.2` at 0 -> 4.2; the `1e12 + 0.5` row stays.

- [ ] **WT12: With a `step`, an `i64` past 2^53 goes through `f64`: Up can lower it and a typed number changes.**
  - **Where and what:** bound_num/mod.rs:172 and :269. 2^53+1, step 1, Up: stored 2^53, one lower. `Num::widen`'s doc "no write-back path uses it" is false. Rounding the offset to a whole step before the division rounds twice, so it
    moves the snap points: a slider `0..=10` by 4 at 1.6 would go to 4, not 0. The fraction must be kept.
  - **Target:** `StoreRule`:
    ```rust
    /// The grid point nearest `whole + part` on a grid of whole numbers, exact where an `f64` is not; `None` for no grid or one that holds fractions.
    fn snapped_whole(self, whole: i64, part: f64) -> Option<i64>
    ```
    `step` and `anchor` must be whole and inside the `i64` range. In `i128`: `n = whole - anchor`, `k = n / step + (((n % step) as f64 + part) / step as f64).round() as i128`, clamped to `steps_to(lo, ceil)` / `steps_to(hi, floor)`
    (saturating casts), result `anchor + k * step` clamped to `i64`. `commit_drag` on an integer target splits its move by `trunc`: for `Num::I64(a)`, `a.saturating_add(offset.trunc() as i64)` and `offset.fract()`; for `Num::F64(a)`,
    the same of `a + offset`; `None` falls to today's path. `parse_from` passes `Num::I64(n)`, not `n as f64`. Checked against today's snap on 400,000 small cases: equal but for exact half-way points (0.4%), which now round away
    from where the move began, as a scrub with no grid does. Fix the `widen` doc. Tests: at 2^53+1 by 1: Up -> 2^53+2, Down -> 2^53, typed "9007199254740993" kept; `0..=10` by 4 at 1.6 -> 0, at 2.4 -> 4;
    `every_write_lands_on_the_step_grid` unchanged.
  - **Needs:** after WT2 (same function)

- [ ] **WT6: Page Up and Page Down do nothing on a slider whose tenth is under half a step.**
  - **Where and what:** slider/mod.rs:117. `0..=1` by 0.25 from 0.5: `(0.5 + 0.1) / 0.25 = 2.4` -> 0.5. Blink's `bigStep` is the larger of a tenth and the step
    ([RangeInputType](https://chromium.googlesource.com/chromium/blink/+blame/master/Source/core/html/forms/RangeInputType.cpp)).
  - **Target:** `SliderRange::key_page(self, grain: f64) -> f64 { let span = self.max - self.min; (span.abs() / 10.0).max(self.key_unit(grain).abs()).copysign(span) }`; `page: range.key_page(grain)` with the one `grain` both calls read.
    Tests: from 0.5 over `0..=1` by 0.25, Page Up 0.75 and Page Down 0.25 (a small table of its own, as `a_focused_slider_walks_by_key` starts at 5.0); an `i64` at 2 over `0..=4` -> 3 and 1.

- [ ] **WT14: A typed or pasted number with a space around it is dropped silently.**
  - **Where and what:** `f64::from_str` and `i64::from_str` refuse outer spaces; the single-line paste turns a copied cell's line break into one. The picker's hex field already trims.
  - **Target:** `let text = text.trim();` first in `BoundNum::parse_from`. Test: `"12 "` and `" 12"` -> 12 for `i64` and `f64`, with and without a step.

- [ ] **WT17: Three small duplicates.**
  - **Where and what:** slider/mod.rs:181 and drag_value/mod.rs:491; drag_value/mod.rs:67 and :669; editor.rs:151 and :245. Same bodies.
  - **Target:** `pub(crate) fn share_of(value: f64, min: f64, max: f64) -> f32` in bound_num/mod.rs, 0 for a non-finite share, else clamped to `0..=1`, holding the one cast expectation; `SliderRange::fraction_of` and
    `DragValue::range_fraction` call it. The free `is_editing` goes, its body into `DragValue::is_editing`. `mark_local_edit` goes, its three calls become `clear_goal`. No new test.
  - **Needs:** do the drag_value part with WT4

## Batch 7: focus, keys and overlays

Files: `src/input/`, `src/cascade/`, `src/scene/{tree, node, seen_ids, forest.rs}`, `src/widget_core/`, `src/ui/`, `src/widgets/{menu, menu_bar, popup, combo_box, tooltip, expander, modal, radio_group, dock}`, `src/primitives/input/keyboard/`

In this order. CI-1 takes the click half of WO1 with it, as alone it leaves a clicked menu title without focus. CI-2 is a commit of its own: it moves the most tests.

- [ ] **CI-9: `Pointer` repeats `HitTargets` field by field.**
  - **Where and what:** `under_pointer`, `scroll_targets` and `pinch_target` are written together from one `HitTargets` in `retarget`, their only writer outside tests, and read as a group in `on_pointer_moved`, `on_pointer_left` and `snapshot_frame_quiescent`.
  - **Target:** `Pointer { pos, targets: HitTargets, .. }`; `HitTargets` derives `PartialEq, Eq` and gets `pub(crate) const fn any(self) -> bool`; `retarget` is `self.targets = self.pos.map_or_else(HitTargets::default, |p| cascade.hit_test_targets(p));`. `on_pointer_moved` compares one value. Test files that set the fields: input/tests/{scroll,zoom,keyboard,response_state}.rs. No new test.
  - **Needs:** first, as CI-2 edits the same functions

- [ ] **CI-1: a press focuses a focusable widget *beneath* the widget it hits, on any plane, an overlay's barrier included.**
  - **Where and what:** src/cascade/mod.rs:231-248 keeps scanning for a focus row after the click row and stops only on a disabled one, though its doc says "a focusable ancestor". src/input/mod.rs `on_pointer_pressed` moves focus to it. Extra: `FocusCause::Pointer` with `None` makes no `FocusReturn`, so stopping focus at the barrier alone is not enough: click a combo, click it again: the second press hits the barrier, focus goes to `None`, and nothing gives it back.
  - **Target:**
    1. `hit_test_press`: `if targets.focus.is_none() && row.focusable && targets.click.is_none_or(|click| self.is_within(click, row.widget_id))`. Keep the disabled `break`. The loop still ends when both are set. Doc: "focus goes to the press target or a focusable ancestor of it".
    2. src/input/focus.rs, called by `on_pointer_pressed` in place of `move_to(next, Pointer)`:
       ```rust
       /// Move focus as a left press on `pressed` does. A press on an overlay that focuses nothing
       /// notes the holder it takes focus from, which gets it back as the overlay closes.
       pub(super) fn press(&mut self, next: Option<WidgetId>, pressed: Option<WidgetId>, cascade: &Cascade) {
           if next.is_none() && let Some(overlay) = pressed.and_then(|id| cascade.overlay_root_of(id)) {
               self.enter(overlay, self.focused, cascade);
           }
           self.move_to(next, FocusCause::Pointer);
       }
       ```
       A popup's barrier is a root of its own, so the row is keyed by the barrier and resolves as it leaves. Refused: keeping focus on a barrier press, which loses a popup field's commit on blur.
    - Tests: (a) an enabled `Sense::CLICK` sibling drawn over a focusable: press → focus `None`; (b) a click-only child in a focusable parent: → the parent; (c) a focusable in `Main` under a `ClickOutside::Block` modal's scrim: press → focus is not it, and after the modal closes it is the opener; (d) a combo opened by click, then its trigger clicked: list closed, focus == the trigger; (e) an outside press with another focusable under it: list closed, focus == the trigger, not the other.
    - Darkroom: dock panes are focusable ancestors, so a canvas or node press still focuses its pane. A press on a palette row leaves focus `None` until the palette closes, then returns it.
  - **Public API:** behavior only: a press no longer focuses through a cover or a barrier
  - **Needs:** the click half of WO1, in the same change

- [ ] **CI-8: a hidden or collapsed overlay root still counts as open for Tab and as the topmost dialog.**
  - **Where and what:** src/cascade/engine.rs:96-110 pushes a `RootRow` whatever `rows.invisible`; `modal_root` and `tab_domain` read the rows. A hidden modal traps Tab in a subtree with no stop. The `cascade_static` hash holds visibility (tree/mod.rs `roll_up`), so a toggle rebuilds the rows. Extra: `Focus::return_from_closed_overlays` asks `cascade.contains(row.overlay)`, so an overlay that is hidden, or that a modal's cancel records collapsed, never gives focus back.
  - **Target:** in the engine keep `next_root += 1` and `self.root = Some(id)` for every root, and push the `RootRow` only when `!rows.invisible`. `Cascade::root_of` becomes `pub(crate)`, its doc "`None` when `id` is absent or its root is invisible". `return_from_closed_overlays` filters on `cascade.root_of(row.overlay).is_none()`. Tests: a modal kept recorded and switched to `Hidden`, then to `Collapsed`: `modal_root()` is `None`, Tab walks `Main`, and focus is back on the opener; a menu open with focus on its row when a modal cancels it: the modal's return row leads to the menu's trigger.
  - **Public API:** behavior only: hiding an overlay gives focus back
  - **Needs:** SC-3 builds on it

- [ ] **SC-3: an overlay raised from a hidden or collapsed subtree still paints, blocks the window and takes the keys.**
  - **Where and what:** `Forest::push_layer` hands the plane only `ancestor_disabled()`. An in-tree case: `Expander::keep_body(true)` closed over an open combo leaves the list on screen. Darkroom: the menus of ports hang beside the hidden words, not under them; only the header's cache menu and the value column's combos sit under `.visibility(words)`, and they would hide with a node zoomed to its title, which is right. A node's first, unseen frame raises nothing.
  - **Target:** `PendingRoot { placement, layer, inherited: Inherited }`; `RecordingScratch::inherited(&self) -> Inherited` (the open frame's, else pending's, else `ROOT`) replaces `ancestor_disabled`, whose callers read `.disabled`; crate-private `Ui::recording_inherited(&self) -> Inherited` forwards it. `Tree::open_node` for a root: stamps disabled as now, and when `inherited.invisible` sets the root's visibility to `Collapsed` through `pub(super) PackedLayoutMeta::with_visibility`. Claim, hits and paint then go together, and by CI-8 the root row. `Modal::show` arms its cancel only when `!ui.recording_inherited().invisible`, so an unseen dialog closes no menu. The open state stays, so the overlay shows again with its owner. Test: `a_layer_raised_from_a_disabled_scope_is_disabled` gains hidden and collapsed owners: the button has no paint rect, a click at its place reaches a button in `Main`, and a `Block` barrier over the surface silences nothing. Correct `RecordingScratch`'s doc in passing: `pop_layer` clears `pending`, not `close_node`.
  - **Public API:** behavior only
  - **Decided:** the overlay hides with its owner and shows again with it. Refused: closing it, which turns a hidden widget into a changed app state; leaving it on screen, against `Visibility`'s own doc.
  - **Needs:** CI-8

- [ ] **SC-1: a disabled overlay keeps its barrier but loses its key claim, so the keys reach the layer under it.**
  - **Where and what:** src/cascade/engine.rs `keyboard_off = rows.disabled || rows.invisible || inert` also gates the scope row. A modal under a disabled ancestor (`push_layer` passes the bit on) stops the pointer, while Ctrl+S and arrows reach `Main`.
  - **Target:** in `TreeSink::emit`, for the scope's filter alone: `let scope_off = rows.invisible || inert || (rows.disabled && !attrs.blocks_below());`. Focusability and Tab stops keep `keyboard_off`. Dismissal stays live while disabled: `OverlayScope::barrier_clicked` reads the click through a crate-private `Ui::barrier_response(id)` that skips `merge_disabled`, since `Input::response` keeps the interaction and `Ui::response_for` clears it. Tests: a disabled column in `only_pass_through_leaves_the_keyboard_to_the_layers_below` (a blocking overlay still silences `Main`), and in overlay_scope.rs's close table: disabled + Escape → `Dismissed`, disabled + barrier press → `Dismissed` for both `Barrier::Root` and `Barrier::Surface`.
  - **Public API:** behavior only
  - **Decided:** both Escape and a press outside dismiss a disabled overlay whose `ClickOutside` is `Dismiss`; one set to `Block` stays. Refused: neither, which traps a person behind dead buttons.

- [ ] **CI-4: an arrow that moves focus applies in the frame of keys typed before it, which then reach the new holder.**
  - **Where and what:** `None => key != Key::Tab || !self.key_pressed`; the comment gives the reason for Tab, and `Input::traversal` moves focus by an arrow just as Tab does. [Space, Down] on option A of a group: focus moves in `pre_record`, and Space acts on B.
  - **Target:** `None => !self.key_pressed || !moves_focus(key)`, with a private `const fn moves_focus(key: Key) -> bool` true for Tab and the four arrows. Refused: asking `traversal` whether this arrow moves focus, as its scopes are the last pass's. Cost: an arrow in the same batch as a typed letter waits a frame. Tests: rows `[typed ' ', ArrowDown] → [true, false]`, `[ImeCommit, ArrowDown] → [true, false]`, `[typed 'a', Home] → [true, true]`; harness: buttons A, B in an arrow group, focus A, Space and Down before a frame → A clicked once, B not, focus B.
  - **Needs:** land before or with WO4

- [ ] **WO4: the arrow keys do nothing in a menu or list the pointer opened.**
  - **Where and what:** `MenuLanding::land` moves focus only while the ring shows, which is decided and tested. `traversal` then needs a focused widget inside the menu's group; with nothing focused the key does not even wake a frame. A fallback in `traversal` would land a combo on its first row, not its pick, wake nothing by itself, and make a shared routing rule know menus.
  - **Target:**
    1. `Popup` gets a private field `arrow_entry: Option<MenuLanding>`, set by `Menu::dressed` to its landing. In `Popup::show`, inside the layer after the body, while focus is not within the popup: read `shortcut_pressed_as(id, ArrowDown)` and `ArrowUp`, both every frame so both stay watched. Down enters at the landing; Up at the landing when it is `Row(_)`, else at `Last`. `PopupTrigger` panels have none.
    2. Focus entered so shows the ring. `FocusEntry` gains `cause: FocusCause`, which `reconcile` applies, so the ring does not flash on the trigger before the entry lands. Crate-private on `Ui`: `move_focus_by_key(id)` and `enter_focus_by_key(within, end)`; the public `set_focus` and `set_focus_within` stay `Program`.
    3. `traversal`'s `Caret` arm returns `None` while the focused widget's plane is silenced (`self.scopes.silences(plane)`): an arrow group under an open menu no longer walks, and the bar's Left and Right go through its menu's `step`.
    Tests, a table over {menu below its button, context menu with nothing focused, combo A/B/C with pick B, menu bar title}, each opened by the pointer: Down → first row (combo: B) with the ring, Up → last row (combo: B), Escape → focus as before the open. A Y group in `Main` under an open context menu: Down leaves its focus alone. `a_keyboard_open_moves_focus_in_and_a_click_open_does_not` stays. `Menu`'s doc: "opened by the pointer, the first Up or Down enters it".
  - **Public API:** behavior only
  - **Decided:** the first Up or Down enters a menu the pointer opened. Refused: focus on every open, which reverses the tested rule that a click open leaves focus where it was; Tab alone, which leaves a clicked list without arrows.
  - **Needs:** CI-4; with WO1

- [ ] **WO1: focus stays behind when an open menu bar switches menus, and pulls the bar back.**
  - **Where and what:** menu_bar/mod.rs moves focus on `Switch::Open` only when a *title* holds it, and at `step` never. Trace: File open by the keyboard, focus on its row, pointer moves to Edit: File's menu leaves, `reconcile` returns focus to File's title, and the next frame `switch` sees a focused title != open and reopens File.
  - **Target:** a private helper
    ```rust
    /// Whether focus sits on a title of the bar or in the menu of `from`, so it goes along to the next.
    fn carries_focus(ui: &Ui, titles: &[WidgetId], from: WidgetId) -> bool
    ```
    used at the three places a menu gives way to another: `Switch::Open(next)` → `ui.set_focus(next)`; `step` → `ui.move_focus_by_key(titles[to])` (WO4), so the ring shows and the next menu lands its first row as today; `MenuBar::open` over another open menu, when the new title has a rect → `ui.set_focus(title)`. In `switch`, the click branch calls `ui.set_focus(over)` itself before it returns `Switch::Open(over)`: a click focuses the title always, as a press on a closed title does. Without this CI-1 leaves the clicked title unfocused.
    Tests in menu_bar/tests.rs: File open by Enter, focus on its row, hover Edit → Edit stays open for three frames and focus == title(1); the same by click; `MenuBar::open(Edit)` from outside → the same; File open by click, click Edit → focus == title(1). `the_arrows_move_between_menus_and_wrap` keeps its rows.
  - **Needs:** CI-1, WO4

- [ ] **CI-3: a warmup pass runs under default focus and input policies, and policies an app sets in it are lost.**
  - **Where and what:** `Input::warmup_scratch` fills only `arranged` and `focus`; `adopt_warmup` brings back `arranged`, `focus` and closings. `RecordPass::Warmup`'s doc says "An app sets up here what a record needs", so `Ui::set_focus_policy` and `set_input_policy` there are the documented place, and are dropped.
  - **Target:** src/input/mod.rs: `#[derive(Clone, Copy, Debug, Default)] struct Policies { focus: FocusPolicy, input: InputPolicy }` as one field `policies` of `Input`, copied into the scratch and back in `adopt_warmup`. Test beside `a_warmup_takes_the_arranged_frame_and_gives_it_back`: set `PreserveOnMiss` and `Always` before the warmup → the scratch reads both; set them inside it → the real input reads both.
  - **Public API:** behavior only: a policy set in the warmup holds

- [ ] **CI-6: a composition that starts in the frame of a Tab is stamped to the old field and lost.**
  - **Where and what:** `ImePreedit(_) => true` while `ImeCommit` waits for a command key. `compose` stamps the owner at arrival, `pre_record` then moves focus, and `settle` retires the text as owner != focus.
  - **Target:** `InputEvent::ImeCommit(_) | InputEvent::ImePreedit(_) => self.command_key.is_none()`. Tests: row `[Tab, ImePreedit] → [true, false]`; input/tests/ime.rs: [Tab, preedit "n"] in one batch, two fields → after the held frame `ime_preedit()` is "n" with the second field focused.

- [ ] **CI-7: a surface focus loss clears the modifiers a scroll or pinch of the same frame is read under.**
  - **Where and what:** `ModifiersChanged` waits on `pointer_edge`, `SurfaceFocusLost` only on `buttons`, yet `lose_surface` clears the modifiers too. [Ctrl held, Scroll, FocusLost]: the zooming wheel pans instead. `note_capture` sets `pointer_edge` as well, so nothing is loosened.
  - **Target:** `InputEvent::ModifiersChanged(_) | InputEvent::SurfaceFocusLost => !self.pointer_edge`. Row `[Scroll (watched), SurfaceFocusLost] → [true, false]`; the press row stays.

- [ ] **CI-2: a press frame reads the position of a later move, so a text selection anchors where the pointer went, not where it was pressed.**
  - **Where and what:** input_queue `admits` answers `true` for `PointerMoved` and `PointerLeft`. Traces:
    - Mouse, one frame: [P@100, M@108, M@116]. Today the record reads 116, and text_edit/input_pass.rs anchors the selection there. Fixed: frame n reads 100; the moves merge, and `admit_held` applies 116 for n+1, which the press asked for anyway. Later moves find the queue empty, so there is no steady lag. A drag that crosses 4 px in its press's own frame starts one frame later; its travel still counts from the origin.
    - Mouse, one frame: [R@50, M@200]. Today the click frame hovers whatever is at 200; fixed, it hovers what was clicked.
    - Touch lift (translator `TouchPhase::Ended`): [M, R, Left]. Today the click frame has no pointer, so `press_fraction` (response.rs) answers `None` on the release it promises to answer. Fixed: `Left` lands a frame later.
    - One frame, [P, M past 4 px, R]. With the moves held but no edge for the latch, frame 2 takes M and R together: `Started` is overwritten by the stop, and no frame sees the last travel. The same hole exists today for [M latching, R]. So a latch has to be an edge too.
  - **Target:**
    - `admits`: `InputEvent::PointerMoved(_) | InputEvent::PointerLeft => !self.buttons.contains(&true)`. Add the pointer position to the levels the queue's doc lists.
    - src/input/pointer.rs: `move_to` returns the latched buttons, `pub(super) fn move_to(&mut self, p: Vec2) -> [bool; PointerButton::COUNT]`; `on_pointer_moved` calls `self.queue.note_capture(button)` for each, and `settles` is "any". The release then waits a frame after its latch.
    - Refused: the narrow fix (hold `PointerLeft` alone), which leaves the wrong anchor; reading `pointer_local` from the press origin on a fresh press, as the move already applied would owe no later frame. Not extended to `pointer_edge`: a scroll does not hold moves.
    - Tests: admit rows `[P, M] → [true, false]`, `[R, M] → [true, false]`, `[R, Left] → [true, false]`; a press on inert surface, which notes nothing, holds no move. Harness: "abcdef" pressed at the caret x of byte 1, moved to byte 4 before a frame: selection 1..4 (today it is empty at 4). [P, M(+10, 0), R] before a frame: three frames, `held` without drag, `started` with delta (10, 0), `stopped`.
    - Existing tests that need a frame or a new count, found by reading and so possibly not all: input/tests/settle.rs `a_sustained_drag_tallies_one_settle_for_its_latch_and_none_after` (9 → 10 frames); input/tests/trickle.rs `an_evicted_capture_and_a_held_press_never_share_a_frame` (step the scene between press and drag, else the eviction meets a press that never latched); host/harness/tests/input.rs:33-43 (a frame after the release, else the second hover is held and reports a repaint). Tests that end in `frame` or `response_in` deliver held input first and keep their values.
  - **Public API:** behavior only: a move in the frame of a button change arrives a frame later
  - **Decided:** the full fix: a move waits for a press or release of its own frame. Refused: holding `PointerLeft` alone, which keeps the wrong anchor. Price: one frame, once, at the start of a fast drag.

- [ ] **PI-1: a chord is classed as an edit by its letter alone, so a focused field swallows the app's Ctrl+Shift+A, Ctrl+Alt+V and Ctrl+Shift+C.**
  - **Where and what:** key_class.rs `is_edit_chord` compares the character and never the modifiers; `EditAction::shortcut` binds only the six exact chords, so the field takes the rest and does nothing. Redo (Ctrl+Shift+Z) passes today only because of the same looseness.
  - **Target:** in key_class.rs, `const EDIT_CHORDS: [Shortcut; 6]`: Ctrl with Z, X, C, V, A, and Ctrl+Shift+Z; the arm reads `Key::Char(_) if EDIT_CHORDS.iter().any(|chord| chord.matches(press)) => Self::Edit`. `is_edit_chord` and `edit_char` go; `Shortcut::matches` already holds the non-Latin fallback. `KeyClass::Edit`'s doc: "Ctrl+Z/X/C/V/A, Ctrl+Shift+Z, Delete, Backspace". Tests: `every_edit_action_chord_is_edit_class` keeps its six; a table in key_class.rs: Ctrl+Shift+A, Ctrl+Shift+C, Ctrl+Alt+V → `Accel`, Ctrl+Shift+Z → `Edit`, a non-Latin key on physical Z under Ctrl → `Edit`.
  - **Public API:** behavior only: `KeyPress::class` answers `Accel` for those chords, so an app's own reach it past a focused field
  - **Decided:** only the six real chords are edits. Refused: any chord on an edit letter, which a field swallows and does nothing with.

- [ ] **SC-2: two siblings with one `.id_salt` panic when both resolve before either records.**
  - **Where and what:** src/scene/seen_ids/mod.rs, the `Entry::Occupied` arm and `in_step`: an `Explicit` id only reserved is handed out again, and `record_endpoint` then asserts "called twice". `ScopedRecipe::kind` maps a salt to `Explicit`. A claim is always "resolve, then a wrapper under `.id(resolved)`", which is `Verbatim`. `Configure::id_salt` promises the opposite: disambiguated and flagged. Only code that resolves two widgets ahead of recording (public `Widget`) reaches it.
  - **Target:** src/scene/node/id_recipe.rs `pub(crate) enum IdKind { Auto, Salt, Verbatim }`; `ScopedRecipe::kind` gives `Salt` for `Hash`; `Forest::widget_id` passes `Verbatim`. In `resolve_raw` and `in_step` the claim, `prev.index` holder path included, is for `Verbatim` alone; `Salt` and `Verbatim` both queue a `PendingExplicitCollision` and stay in step only at occurrence 0. Two `.id(x)` widgets resolved ahead of both records still panic; the panic text and `Configure::id`'s doc name that cause. Tests: the same mapping in the reference model and in the random test's salt arm; `two_widgets_resolved_before_recording_get_distinct_ids` becomes a table over auto and salted, in both record orders: ids `x`, `x.with(1)`; the salted pair records one collision.
  - **Public API:** behavior only: a panic becomes the documented outline

- [ ] **WO6: a call from inside a popup's, menu's or expander's own body is overwritten when the body returns.**
  - **Where and what:** `TriggerFrame::show` and `Expander::show` read the row, run the body, write their copy back. `Menu::open_at` from a clicked row is dropped by the row's own close. On the opening frame `TriggerRow::close` finds nothing open and returns early. `MenuBar` already guards this ("what it left stands").
  - **Target:**
    - `TriggerFrame`: split the opening rule out of `settle` as `const fn opening(&self, open: Option<Opening>) -> Option<Opening>`. `show` writes the settled opening to the row before the body, only on a change. After the body: the row equals what was written → write the outcome. It differs → the body's `open` stands, and `shown` is the popup just recorded, or `None` when it closed. If the body closed it, withdraw the scope of the popup just recorded, as on an opening frame the row's `shown` is still `None` and `close` released nothing.
    - `Expander`: write `open: now_open` right after the header's activation (minting the row where `start_open` opened it); after the body take the row's `open` as it stands and write `height` and `shown`. `stored.unwrap_or(..)` becomes `unwrap_or_default()`.
    - Tests: one table over `PopupTrigger`, `Menu` and `Expander`, each on its opening frame and a steady one: close from the body → `is_open` false after, and keys reach `Main` on the next frame; `is_open` read in the opening body → true. For `Menu`, `open_at(p)` from a clicked row → open at `p` next frame.
  - **Public API:** behavior only

- [ ] **WO5: an expander over a hugging `Scroll` shrinks its own stored height as it closes, and reopens as a sliver that jumps.**
  - **Where and what:** expander/mod.rs caps the reveal at `openness * full`; `AxisSlot::resolve` takes a hug body to `content.min(available).max(floor)`, and a scroll's floor is 0, so the body measures `openness * full`, is stored as `height`, and multiplies again next frame. Text has a floor, which is all the test uses.
  - **Target:** in the `Some(full)` branch the body takes `min_size((0.0, full))`. `outer_extent` clamps to it, so the scroll is offered the whole height, and the wrapper's `max_size` still clips. Content that shrinks during a tween is measured when it settles. Test: `a_settling_reveal_stores_the_whole_height` over two bodies, text (20 + 8 = 28) and a hugging scroll capped at 200 over 600 px (200 + 8 = 208), asserting the body's height on every frame of both the collapse and the reveal.
  - **Needs:** same file as WO6

- [ ] **WO2: a tooltip read for longer than `warmup` leaves the next one cold.**
  - **Where and what:** tooltip/mod.rs writes `last_visible_at` only on frames the bubble records, and a resting bubble asks for none. Stock theme: shown at 0.5 s, pointer to the next trigger at 3 s: 3.0 − 0.5 ≥ 1.0, cold, though `TooltipTheme::warmup` counts from "a dismissal". With an animation on screen the same gesture is warm.
  - **Target:** the singleton becomes `enum LastTooltip { Shown(WidgetId), HiddenAt(Duration) }`. Turning `Visible` writes `Shown(trigger)`; leaving `Visible` writes `HiddenAt(now)` only while the singleton still names this trigger, so a neighbour recorded first keeps its claim. Warm: `HiddenAt(t)` with `now − t < warmup`; or, for `warmup > 0`, `Shown(other)` whose `TooltipState` row still reads `Visible` (a swept trigger has no row and reads cold). Tests: A visible at 0.5 s, no frame until 3 s, pointer to B → B visible on that frame, with A recorded before B and after it; A left for empty space at 3 s, B reached at 3.9 s → visible, at 4.1 s → not. `tooltip_state_is_swept_with_trigger_while_global_state_persists` keeps its asserts. Showcase tip: "Leave the row for a second and the next one waits again."
  - **Public API:** behavior only, as documented

- [ ] **WO3: a combo list taller than the room on either side runs off the window with no way to reach its last rows.**
  - **Where and what:** the list is a plain vstack, so its floor is its content, and `Anchor::main_pos` ends in the clamp to the window's top. Darkroom's interface_card.rs:322 lists every library type. Not every `Menu`: a menu's body is the app's, and Darkroom's node palette holds a search field above its own `Scroll`; a scroll around every menu would measure that inner scroll whole and scroll the search field away. egui scrolls its `ComboBox` and leaves a menu's body to the app.
  - **Target:** in `ComboBox::show`, the rows record inside `Scroll::vertical().id(list.with("rows")).size((Sizing::FILL, Sizing::HUG)).gap(menu_theme.gap).overlay_bars()`; the popup keeps the panel, padding and minimum width. Row ids are verbatim (`option_id`), so nothing keyed on them moves. A row the keyboard focuses is revealed by `Scroll` already. For a pointer open add a crate-private `Scroll::reveal_first(child)`: pans to `child` once, on the first pass `child` has a rect, marked by a `bool` in `ScrollState`, which is swept with the list; while still owed it calls `ui.request_relayout()`, so the opening frame paints at the pick (an open by click has that second pass already). `Menu`'s doc says long menus wrap their rows in a `Scroll`, and its example does so instead of a bare `max_size`.
    Tests: 40 options on a 400 × 300 surface, trigger at the top: the list's rect is inside the surface and does not cross the trigger's; End → the last row's rect inside the list's; a wheel over the list moves the first row up; pick 30, click open → row 30 inside the list on the opening frame; three options → the list's rect as before the change.
  - **Public API:** behavior only
  - **Decided:** the combo's list alone scrolls. Refused: a scroll around every menu, which nests in a menu's own scroll and carries a search field above it away.

- [ ] **WR-3: a radio group steps onto options disabled by an ancestor, or hidden.**
  - **Where and what:** `RadioOption::record` reads only `authored().disabled()`. An option in a disabled panel is an arrow target and may be the group's one Tab stop, which the cascade then drops: the group cannot be reached by Tab.
  - **Target:** no change to `ToggleFace::settle`. In `RadioOption::record`, before the show:
    ```rust
    let inherited = ui.recording_inherited();
    let own = node.widget.authored();
    let skipped = own.disabled() || !own.visibility().is_visible() || inherited.disabled || inherited.invisible;
    ```
    Both halves are this pass's, so no frame of lag. `GroupMemory::disabled` and `RadioOptions::disabled` become `skipped`, `first_enabled` becomes `first_reachable`; the arrow target, `Pick::arrow` and `tab_stop` read it. Test: `arrows_and_tab_pass_a_disabled_option_by` runs over three ways to take B out: its own flag, a disabled panel around it, hidden: Right from A → C, Left → A; with A and B out and nothing checked, Shift+Tab → C.
  - **Public API:** behavior only
  - **Needs:** `Ui::recording_inherited` from SC-3 (takes that accessor alone if SC-3 is refused)

- [ ] **WR-4: a group whose value an app clears keeps no Tab stop until something else records a frame.**
  - **Where and what:** `entry` is computed from last frame's memory. Value `Some(B)` → `None` by the app: this frame no option is checked and `entry` is `None`, and nothing asks for the next frame, so Tab passes the group by.
  - **Target:** `fn entry(&self) -> Option<u32>` on `GroupMemory` (the first reachable option while no reachable one is checked), read before the body and again after it; when they differ, `ui.request_relayout()`, with the comment that the Tab stop is known only once the body has recorded. It fires on a change alone, never in a steady frame. Test: a primed group on `Some(B)`, one frame with `None` and no input, then Tab → focus == option 0.
  - **Needs:** WR-3 (same lines)

- [ ] **WR-11, WR-12: A toggle row resolves its slot in two places, and a radio option matches on its kind twice to set a label.**
  - **Where and what:** radio_group/mod.rs:302-304 always sets `row.style`; `ToggleFace::slot` is read only where the row has none.
  - **Target:** src/widgets/toggle_row/mod.rs: `pub(crate) struct ToggleRow<'a> { pub(crate) widget: Widget, pub(crate) label: TextInput<'a> }` and `show<F: ToggleFace>(self, ui: &mut Ui, slot: &ToggleTheme, face: F, glyph: impl Glyph)`; delete `ToggleFace::slot`. `Checkbox` and `Switch` hold `style: Option<&'a ToggleTheme>` and take the theme's from `Rc::clone(ui.theme())` without one. `OptionWidget::Pip { row: ToggleRow<'o>, slot: &'o ToggleTheme }`. The label setter: `match &mut self.widget { Pip { row, .. } => row.label = label.into(), Segment(s) => s.label = label.into() }`.
  - **Needs:** WR-3

- [ ] **WS-2: an operation that moves the dock's focused group is undone by the next scan while the old pane holds keyboard focus.**
  - **Where and what:** `scan` (dock_view.rs:265-270) emits `FocusGroup` for the pane that holds keyboard focus whenever it differs from the model. Drop a tab from A onto B: `apply` focuses B, and pass B of the same frame emits `FocusGroup { A }`. Darkroom's `show_tab` re-activates the shown tab after an open, so it keeps its pane, and its document tests drive the model, not the scan.
  - **Target:** a state row under the dock's id, `struct DockFocus { seen: TabGroupId }`, written on a change; with no row, `seen` counts as `state.focused()`. With `held` the group whose pane holds keyboard focus: `seen != focused` and `held` is another group → `ui.set_focus(state.focused().pane_id(dock))`; else `held` is another group → push `FocusGroup { group: held }`. Then `seen = state.focused()`. `held == None` takes nothing, so an operation never steals focus from outside the dock.
    Tests (harness): press in A → `focused() == A`; drag a chip from A to B → B, still B three frames later; a drop that splits → the new pane; `ActivateTab` in B with focus in A → B; then a press in A → A; `ActivateTab` in B with focus outside the dock → focus unmoved.
  - **Public API:** behavior only: keyboard focus follows an operation out of the pane it left

## Batch 8: layout, scroll, tabs and dock

Files: `src/layout/`, `src/primitives/layout/`, `src/widgets/{scroll, tabs, dock}`; WS-9 also `darkroom/src/gui/main_window/dock_panes.rs`, a commit in its own repository

LA2, LA3 and LA8 are one change, as are WS-1 with WS-6, and WS-3 with WS-8.

- [ ] **LA1: A grid's floor leaves out its Fill tracks, so a cramped parent squeezes the grid below its content and the content overlaps the next sibling.**
  - **Where and what:** `GridAxis::floor_non_fill` (src/layout/drivers/grid/grid_axis.rs:75) counts a Fill track as 0, while Stack counts its Fill children's floors (stack/mod.rs:246). Redone: grid Hug at (50, 100) has size 100, driver floor 0, node floor = one 20 px line. VStack of 100: floors 20 + 60 = 80, wants 160, slack 20, range 80, grid = 20 + 20 * 80/80 = 40, sibling at y 40; the row resolves to its own 100 floor and overlaps it by 60. X is unaffected: the intrinsic minimum already counts Fill columns. CSS Grid agrees, `1fr` is `minmax(auto, 1fr)`. Read hug_grid, sharing, tracks and fill_propagation tests: none pins the old floor.
  - **Target:**
    - grid_axis.rs: replace `floor_non_fill` by `pub(super) fn floor(self, content_min: &[f32], sizes: &[f32]) -> f32`: Hug and Fill tracks give `t.content_floor(min)`, Fixed gives `t.min().min(size)`.
    - grid/measure.rs: `floor_w = (cols.floor(..) + col_gaps).min(total_w)`, the same for h. The clamp is needed and its comment says why: spans crossing Fill tracks and the rounding of fraction * weights can put the floors above the shared-fraction extent.
    - Test in grid/tests/tracks.rs, table of `rows: [FILL]` and `rows: [HUG]`: VStack Fixed(50) x Fixed(100); Grid Fill-width Hug-height, cols [FILL], one 20 px mono WrapWithOverflow text "aaaa bbbb cccc dddd eeee" (4 glyphs = 40 px a word, 90 for two, so one word a line, 5 * 20 = 100); then a leaf Fixed 60 high. Both rows: grid y 0 h 100, leaf y 100 h 60.
  - **Public API:** behavior only (a cramped grid with Fill rows overflows its parent instead of overlapping its siblings)

- [ ] **LA2: A row or a grid with Fill tracks, measured at an unbounded main axis, claims finite offers at which it would have come out different.**
  - **Where and what:** stack traced; the grid half is a broken contract only (`desired` differs, no arranged rect found that moves). A plain trigger: a `Scroll` with one id switching axes (both to vertical, a "wrap lines" toggle) changes only its own hash, so its content row hits the snapshot measured at INF.
  - **Target:**
    - `Stack::measure`: `if axis == Axis::X && !main_finite { stable_main = stable_main.max(sum_non_fill_main + total_gap); }`. Fill children already give `AT_OFFER_ONLY`. Hug rows gain no misses, their own content bound is the same sum. Refused: running `share_widths` at INF, which adds intrinsic walks.
    - `GridAxis::fill_share`: return early only for `sizing.is_hug() || !self.has_fill()`; then, for an infinite `avail`, return `FillShare { extent: held, stable_from: offer::AT_OFFER_ONLY }`.
    - Test in src/layout/cache/tests/frames.rs: a same-id Fill-width HStack of two 100 px Ellipsis texts, frame 1 under a horizontal scroll, frame 2 under a 150 px panel; `oracle::assert_layout_matches_cold`, each text 75 wide.
  - **Public API:** behavior only (stale widths after an axis switch are gone)
  - **Needs:** LA8's stack half rides along

- [ ] **LA3: `stable_from` is carried back to the node's own offer in f32 and can land one step above that offer, which panics a debug build.**
  - **Where and what:** simulated in f32: 979 - (-841.3) = 1820.3000488, back 979.0000610 > 979, and the debug assert in `NodeSlot::resolve` fires. The same round trip crosses the offer at three more places when content fits exactly: Stack `shares_from + total_gap` (about 0.4 % of random exact fits), Grid `consumed + shares_from` (0.9 %, e.g. Fixed 232.4 + Hug 763.2 + Fill min 5.2 in 1000.8), padding + margin (0.5 %). Release is not wrong, it only keeps a bound one step high.
  - **Target:**
    - src/primitives/layout/offer.rs: `pub(crate) const fn held_at(from: f32, offer: f32) -> f32 { if from == AT_OFFER_ONLY { from } else { from.min(offer) } }`, doc: an answer measured at an offer holds there, whatever rounding the way back to it took.
    - Called where a bound comes back to a node's offer: the last line of `AxisSlot::stable_from` (`offer::held_at(own.max(inner), self.available)`), `per_axis_hug::measure` (`from + offset` against that axis of the inner offer, only when `from > 0`), `Stack::share_widths` (main offer), `GridTrackStore::resolve_axis` (`total`). WrapStack already does it with `.min(axis.main(inner_avail))`; route it through the helper.
    - Refused: a tolerance in the asserts, as the error scales with the offset, not with the offer.
    - Tests: a Canvas of inner height 979 with a Fill-height row at y -841.3 lays out; a 1000.8 high Fill grid of rows Fixed 232.4, Hug with 763.2 of content, Fill min 5.2 lays out; `held_at(0, 979) = 0`, `(INF, 979) = INF`, `(979.0000610, 979) = 979`, `(500, 979) = 500`.
  - **Note:** touches the lines LA2 touches in Stack; land in one batch

- [ ] **LA8: Two leftovers.**
  - **Where and what:** `cross_min` in stack/mod.rs is the constant 0 where read (lines 342, 369); the import in cache/mod.rs:22-24 nests a brace of one item.
  - **Target:** delete `cross_min` and its two uses; flatten the import.
  - **Needs:** LA2, in the same change

- [ ] **LA4: A translated replay puts the children of a grid with no rows or no columns off by its margin and padding.**
  - **Where and what:** `replay_arranged` (src/layout/pass.rs:314) treats only collapsed nodes, while a cold arrange sends every descendant of a trackless grid to its inner origin through `zero_subtree`. Visible: text is placed by its shaped extent, not by the node's rect, and the encoder does not skip a zero rect, so a text child of a trackless grid is drawn, and jumps by the margin and padding when its panel moves. It takes a grid with children and no tracks, so rare; kept because the fix is a few lines and the frame differs from a cold one.
  - **Target:** `GridDef` (src/primitives/layout/grid_def/mod.rs) gets `pub(crate) const fn is_empty(self) -> bool` (`self.rows.len == 0 || self.cols.len == 0`), used by the grid's measure, arrange and intrinsic in place of their own tests, and by `replay_arranged`: a node that is an empty grid has its descendants set to a zero rect at its replayed inner origin, and the walk skips them; the replayed root included. Refused: arranging the children at `Rect::ZERO`, where a Fixed descendant would spill. Test: a row in `translated_replay_lands_where_a_cold_arrange_does`, a trackless grid with margin 3 and padding 5 holding a text.

- [ ] **LA5: A WrapStack line may run almost 1 px past its container, for a reason that no longer holds.**
  - **Where and what:** both sides of the test go through `canonical_px`, a floor after +1/64, so an overflow up to 63/64 px passes. The stated reason (sub-pixel jitter must not flip a line) only moves the flip to another offer, and `try_lookup` compares offers bit for bit. Flexbox 9.3 and WPF's WrapPanel compare exact extents.
  - **Target:**
    - src/layout/drivers/wrapstack/mod.rs: `LinePacker::budget` is the raw `axis.main(inner)`; `would_wrap`: `line.occupied && line.main + gap + child_main > budget + FIT_TOLERANCE`; `const FIT_TOLERANCE: f32 = 1.0 / 64.0`, doc: a Hug stack is arranged at its own widest line, which comes back through its padding a rounding step short. Drop the two comments on the whole-pixel grid.
    - Tests: two cells of 50.0625 (sum 100.125): surface 100.0 gives two lines (h 40 with 20 px cells), 100.25 gives one (h 20), warm equals cold in both; two 100.2 cells in a Hug stack stay on one line.
  - **Public API:** behavior only (a line that overflowed by under a pixel now wraps)
  - **Decided:** exact extents with the 1/64 tolerance. Refused: the pixel grid, whose stated reason is false, and which both cited models do not have.

- [ ] **LA6: A node that misses the memo is looked up in the snapshot map once per intrinsic slot.**
  - **Where and what:** probes counted by reading: one per intrinsic slot plus one in `try_lookup`. Only a node whose hash matched can gain, so only a resize.
  - **Target:** `MeasureCache::lookup_root_intrinsics(&self, id: WidgetId, hash: ContentHash) -> Option<[f32; SLOT_COUNT]>` in place of `lookup_root_intrinsic`, filling every empty slot of the node's memo on its first miss.
  - **Needs:** M5 confirms it

- [ ] **WS-1: Focus or `reveal` inside a nested scroll pans the outer scroll to where the widget was before the inner scroll moved, hiding it.**
  - **Where and what:** traced. Refused: view rects in the cascade. Side tables are filled only by a full rebuild (`TreeSink::emit`), and a `TreePatch` refresh keeps them, so a stored view rect goes stale on a resize or a pan. They would also assume that the inner scroll pans itself, which is false for an explicit `outer.reveal(child)`. The chain of scrolls is known to the scrolls themselves.
  - **Target:** all in src/widgets/scroll/.
    - Replace the `FocusedScroll` singleton by
      `struct Viewports { frame: u64, cur: Vec<Viewport>, last: Vec<Viewport> }` and
      `#[derive(Clone, Copy)] struct Viewport { id: WidgetId, frame: ScrollFrame, band: PanBand }`, both `pub(super)`, in `viewports.rs`; `ScrollFrame` stands beside `ScrollGeometry` in scroll/mod.rs. A row holds what the scroll authored, never its `ScrollGeometry`: one noted last frame was measured from the layout of the frame before, so it is empty for a scroll on its second frame, and its offset is the one before that frame's pan. `ScrollFrame::measure` is today's `Scroll::measure` with the widget taken out, and `Scroll::show` calls it too, so there is one way to measure.
      Every scroll notes itself before its body, so an outer row stands before its inner ones. The first note of a new render frame swaps `cur` into `last` and clears `cur`; a second pass truncates `cur` at the row with the same id. Two reused Vecs, no allocation when warm.
    - `fn innermost(&self, ui: &Ui) -> Option<WidgetId>`: the last row of `last` with `ui.is_focus_within(row.id)`.
    - Reveal of `child` in `self`: in layout space, as today, walk the rows of `last` that contain `child` and lie strictly inside `self`, innermost first, then `self`. At each level measure the row with `ScrollFrame::measure`, whose offset is what the state holds now, so a second record pass finds the widget in view and pans nothing; then `pos = (rect.min - outer.min - content_origin) * zoom`, `pan = reveal_pan(..)` on the panned axes. An inner level writes its pan into that scroll's `ScrollState` through `apply_wheel_pan`, with its own bounds and band, and hands on `rect = its box origin + pos - new offset`, size * zoom. The last level adds to `self`'s `pan_request`.
    - The inner scroll's own focus reveal then finds the widget in view and pans 0. This is CSSOM View's "scroll into view", innermost ancestor to outermost, for focus and `reveal` alike. An authored transform between two scrolls stays ignored, as today.
    - `Scroll::reveal` doc: pans every scroll between it and the widget as well.
    - Tests, outer 120 high, inner 100 high with ten 30 px rows: Tab to row 7 (210..240): inner offset 140, outer 0. Inner placed at y 150 of the outer content: row lands at 150 + 210 - 140 = 220..250, outer offset 250 - 120 = 130. Explicit `outer.reveal(row 7)`: the same two results. Inner at zoom 2: row 420..480, inner 380, outer 0, and with the inner at y 150, row 190..250, outer 130. An inner scroll first recorded the frame before the focus moves: the same offsets as one that stood for ten frames.
  - **Public API:** behavior only (`reveal` also pans the scrolls between)
  - **Needs:** WS-6 right after it

- [ ] **WS-6: the keys do not scroll a `Scroll` that holds focus itself.**
  - **Where and what:** scroll/mod.rs filters `focused != id` for the reveal and reuses that for the keys, so a `.focusable(true)` scroll of plain text takes focus and answers no key. The doc of `key_pan` says "a scroll with focus within it", and `is_focus_within` is self-inclusive.
  - **Target:** the keys are read where `viewports.innermost(ui) == Some(id)`, which counts a scroll that holds focus itself, as `is_focus_within` includes its own id; `focus`, with its `focused != id` filter, stays for the reveal and `focus_seen`. Test: `the_keys_scroll_a_viewport_with_focus_within` runs a second time with the scroll itself focusable and focused; same offsets.
  - **Public API:** behavior only
  - **Needs:** WS-1

- [ ] **WS-5: A scroll with no measured box clamps its offset to zero, so an offset set before the first frame, or held through a collapse, is lost.**
  - **Where and what:** `apply_input` clamps against bounds taken from a missing or zero box, so the only offset in range is 0.
  - **Target:** the scroll's geometry gives `Option<ScrollBounds>`, `None` with no arranged rect or a zero size on a panned axis. On `None`, `apply_input` keeps the zoom in its range, adds `pan_delta` on the panned axes, and clamps nothing. `ui.request_relayout()` only when `response.layout_rect.is_none()` and the offset is not zero, with the reason at the call: a collapsed scroll would ask every frame and trip the relayout loop check. Limit, stated in the doc: content that shrank while collapsed clamps one frame after it shows.
    Tests, content 800 in a 200 box: 400 set before the first show reads 400 on frame one; 9999 reads 600; 400 held through two collapsed frames reads 400; content of 100 reads 0.
  - **Public API:** behavior only

- [ ] **WS-3: A tab carry outlives its gesture when the chip is disabled or moves to another group mid-drag.**
  - **Where and what:** `end_if_gone` tests only that the tab exists and `release` waits for a stop report that a disabled or re-parented chip never gives (src/widgets/tabs/tab_carry.rs). Both the strip and the dock go through it.
  - **Target:**
    - `pub(crate) fn follow(&mut self, drag: impl FnOnce(K) -> Drag) -> Option<K>` replaces `end_if_gone` and `release`: with a carried key, `Drag::None` ends the carry; `Drag::Stopped` ends it and returns the key; anything live keeps it. Each pass calls `cancel` (Escape) first, then `follow`.
    - Strip: the closure gives `Drag::None` when the item is gone or its response is disabled, else `ui.response_for(chip).left.drag`. Read before the chips record; the caret is computed for the carried or just released key. `ChipHits::drag_stopped` has no reader left, delete it.
    - Dock: the closure reads the chip of the tab's current group, `Drag::None` when `find_tab` finds none. Correct the doc at src/widgets/dock/tab_drag.rs:8.
    - Tests: the `TabCarry` unit test over the three drag states; a disabled-then-released row in `a_carried_tab_that_leaves_the_strip_ends_its_carry`; a dock test that applies `MoveTab` mid-drag and finds no `TabDrag` left.
  - **Public API:** behavior only

- [ ] **WS-8: A tab selected by anything but the strip's own keys or menu can stay out of sight.**
  - **Where and what:** the reveal is tied to the key and menu paths. An unconditional relayout on a changed selection would record every strip twice when it mounts.
  - **Target:** `StripState { carried: TabCarry<..>, shown: Option<TabKey> }`. When the selected key differs from `shown`, reveal its chip; write `shown` only once that chip has a rect of nonzero width. Ask for a relayout only when the selected chip has no `layout_rect`, and not for slot 0 of a strip that has never recorded, whose offset is 0. The special cases of the key and menu paths go. Tests, 120 px strip: slot 2 selected from outside is inside the clip; a fourth tab appended and selected is inside it in that same frame; a wheel away from the selected chip stays; a strip mounted with slot 0 selected asks for no relayout.
  - **Public API:** behavior only
  - **Needs:** with WS-3 (same state struct)

- [ ] **WS-9: The pinned tab shows a close button that does nothing.**
  - **Where and what:** src/widgets/dock/dock_view.rs:563 asks only the viewer; `DockState::pinned()` is public (dock_state.rs:134) and its close is refused. Three viewers repeat the rule by hand.
  - **Target:** `closable: tab != self.state.pinned() && self.tabs.closable(tab)`. Drop the overrides that only repeat it: src/internals/dock_fixture.rs:131, palantir-showcase/src/pages/dock.rs:143, and in the parent repository darkroom/src/gui/main_window/dock_panes.rs:220 (its own commit there). reel/dock.rs:57 refuses every tab, keep it. `DockTabs::closable` doc: not asked for the pinned tab. Test: `Labels` viewer under `CloseShown::Always`, Main's close id has no rect, Prefs' has one.
  - **Public API:** behavior only

- [ ] **WS-10: End stops short of the far end in a zoomed scroll with a content margin.**
  - **Where and what:** src/widgets/scroll/mod.rs:349 adds the margins without the zoom. Zoom 10, content 400, margins 100 + 100, view 400: the range spans 6000 - 400 = 5600; the reach is 400 * 10 + 200 + 400 = 4600, so End from the near end stops 1000 short.
  - **Target:** `(content + margins) * zoom + view` on each axis. Test with those numbers: End lands on the domain's far end, Home on its near end.
  - **Public API:** behavior only

- [ ] **WS-11: The overflow chevron stays after every chip would fit without it.**
  - **Where and what:** the test compares against the band the chevron itself narrowed, so the answer depends on the previous frame.
  - **Target:** in tab_strip.rs, the union of the chips' `layout_rect`s that exist against the room the chips have without the chevron: `union.w > row.layout_rect.w - strip_padding.sums().w + EPS`, `|| Menu::is_open(..)`. All in layout space, no transform. A fold over the present rects, not first and last, so a new chip without a rect does not drop the chevron for a frame. Test: a strip exactly as wide as its chips shows no chevron, reached from half that width and from twice it.
  - **Public API:** behavior only

- [ ] **WS-12: `SplitSize` is the one named-field type of a saved dock layout that accepts unknown fields.**
  - **Where and what:** src/widgets/splitter/split_size.rs:18 has no `deny_unknown_fields`; dock_node, dock_layout, dock_operation, split_side and tab_group all do.
  - **Target:** `#[serde(deny_unknown_fields)]` on `SplitSize`. Test in src/widgets/dock/tests.rs: a saved layout with `size:Fixed(half:Second,px:450.0,extra:1)` fails to parse and the message names `extra`.
  - **Public API:** behavior only (a file with a stray field fails to load)

- [ ] **PI-3: A popup capped to the room below its anchor can fail to fit there by one f32 step and lands over the anchor.**
  - **Where and what:** `Anchor::available` measures to `hi - a` and `main_pos` tests `a + (hi - a) <= hi`, which f32 does not promise. Simulated with the code's own operations: requested Above, rect 438.18182..462.18182, gap 8, surface 1510.9090576: room 1040.7272949, the sum passes the surface by 1.2e-4, both sides fail, and the clamp puts the body at y 0, over its anchor. In random layouts with the lower side roomier: 0 % at scales 1 and 2, 2 to 4 % at 1.1, 1.25, 1.5 and 2.2. With the target: no body above the anchor's lower edge in 240 000 cases.
  - **Target:** `Anchor::main_pos` (src/primitives/layout/anchor/mod.rs): after both `fits` tests fail, `let side = if self.room(self.side.opposite(), bounds) > self.room(self.side, bounds) { self.side.opposite() } else { self.side };` and `self.side_pos(side, extent).clamp(lo, (hi - extent).max(lo))`. Floating UI's `flip` falls back the same way by default (`bestFit`). Docs of `Anchor` and `main_pos`: "else the roomier side, shifted inside the surface". Refused: a tolerance in `fits`, a second rule for the same question. Test: those numbers, `y >= 470.18182 - 1e-3`; and a body of 1200 there, larger than both rooms, also shifts from Below (y 310.909) and not from Above (y 0). `impossible_fit_clamps_inside_bounds` is a tie of rooms and stays.
  - **Public API:** behavior only (a body too long for either side shifts from the roomier side)

## Batch 9: the window's facts and the system watches

Files: `src/host/winit/{mod.rs, native.rs, window, platform}`, `src/ui/`, `src/window/`, `Cargo.toml` (two features of packages already used)

The platform files need one CI run on each system. HW-1's rename is in the renames batch.

- [ ] **HW-1, HW-2, HW-3, HW-4: the window's facts are re-asked at the wrong moments, read in mixed units, and lose the rect to return to.**
  - **Where and what:**
    - HW-1: winit's `WM_WINDOWPOSCHANGED` emits `Moved`, then `WM_SIZE` clears MAXIMIZED and emits `Resized(0, 0)`, both in one call. src/host/winit/mod.rs drops the cache on `Moved`; `Window::frame` (src/host/winit/window/mod.rs:336-339) then reads -32000 and "not maximized" and overwrites `restored`, before the hidden check at :352, so a skipped frame does the damage too.
    - HW-2: `placement` is the live `outer_position`, the maximized or full-screen origin; `restored_size` is physical and is divided by the current scale in `Ui::window_geometry`. Darkroom works around the maximized case only (`track_window_state`, darkroom/src/gui/app/mod.rs:316-338), not full screen or minimized.
    - HW-3: macOS `outer_position` = points x the window's scale (window_delegate.rs:923), creation divides by the main screen's scale, and a monitor's rect is points x its own scale (monitor.rs:241-248): three units in one comparison.
    - HW-4: Wayland sends no `Moved` and no `Occluded`, and `current_monitor` is `None` before the window maps, so the first answer sticks. `CursorEntered` and `Focused(true)` are sent.
    - The same lines, on macOS: winit's `with_position` places the CONTENT's top-left ("the window's 'inner' position. The window title bar will be placed above it", winit src/window.rs:237-241), while palantir saves the FRAME's. Each save and restore moves the window up by its title bar (about 28 pt) until the menu bar stops it. Hand check: open with a saved geometry, quit, open again, compare y.
  - **Target:** one owner of the facts, in a new file src/host/winit/window/system_facts.rs. `Window` loses `maximized_stale`, `restored` and `system_facts: Option<_>`, and holds `facts: SystemFacts`.
    (Declared in the proposal.)
    Rules of `read`:
    1. While `minimized` and something is held: answer the held facts, ask nothing, keep the staleness, leave `normal` alone.
    2. `Fill` re-asks `fill` alone (a resize comes each frame, and `current_monitor` allocates); `All` re-asks everything. While the held `monitor` is `None` it is asked again each frame, which allocates nothing on Wayland. This replaces HW-4's "invalidate after the first present".
    3. When the fill is normal and the window is not minimized: `normal = { pos: live, inner_size: inner / scale }`.
    4. `restored_size = normal.inner_size`. While the window fills its screen the position is `normal`'s, unless that is `None` or its title bar does not reach the monitor the window is on now (`native::title_bar_reaches`); then the live one, so a window maximized on another monitor returns there.
    Callers: `window_event` (src/host/winit/mod.rs) also calls `invalidate` on `CursorEntered { .. }` and `Focused(true)`. `native::create_window` returns `CreatedWindow { window: Arc<WinitWindow>, normal: Option<NormalRect> }` (the accepted position with the config's inner size; `None` with no inner size), and `OpenedWindow::inner_size` becomes `normal`. `WindowFacts::restored_size: Option<Size>`, logical; `Ui::window_geometry` reads `facts.restored_size.unwrap_or(display.system_logical_size())`.
    Units, one function pair in each platform file (macos.rs, windows.rs, linux.rs, other.rs):
    (Declared in the proposal.)
    native.rs divides the window position, the monitor position and size by `desktop_unit` and rounds; `MonitorArea::scale` becomes scale / unit. The macOS title bar height is the height of `NSWindow::frameRectForContentRect_styleMask` less the content's, for the style winit builds: it needs the `NSWindow` feature of objc2-app-kit and `NSGeometry` of objc2-foundation, no new package. Refused: `set_outer_position` after creation, which moves a zoomed window and flashes; saving the inner position, as the public doc says frame.
    Tests, on a fake source that counts its calls:
    - held pos (100, 50), maximized; `invalidate`; the source answers (-32000, -32000), not maximized: `read(minimized = true)` gives (100, 50), maximized, with 0 calls and `normal` unchanged; `read(false)` asks.
    - normal at (200, 100), inner 1600 x 1200, scale 2 gives 800 x 600; then maximized at (-8, -8) on the same monitor gives pos (200, 100), 800 x 600; then on another monitor at scale 1 gives the live pos and still 800 x 600; full screen keeps (200, 100).
    - inner 641 x 361 at scale 2 gives 320.5 x 180.5.
    - monitor `None`, then 144_000 on the next read with no invalidation; `invalidate` then 60_000.
    - native.rs, in points: one monitor of 1512 x 982 at (0, 0), another of 2560 x 1440 at (1512, 0): (1700, 100) reaches only the second.
    - src/ui/tests/frames/window_output.rs:69, :132, :159 state `restored_size` as `Size`: 640 x 360, 320.5 x 180.5, 320.5 x 180.5.
  - **Public API:** behavior only: `window_geometry().placement` is the normal position while the window fills its screen, and on macOS the unit is points. The doc of `WindowPlacement::physical_pos` says so.
  - **Decided:** `desktop_pos` and `with_desktop_pos`, by HW-1R in the renames batch. Darkroom's preference key follows; its lenient load drops the old key, whose value is in the old unit.
  - **Needs:** M10, for the title bar's arm alone

- [ ] **HW-5, SO-02: a foreign `WM_APP` message can panic, misreport or stop the Windows watch.**
  - **Where and what:** the loop at src/host/winit/platform/windows.rs:298-313 matches `message.message` for any window of the thread, with `expect` and an index on its values; the window is top-level, so `HWND_BROADCAST` reaches it; release sets `panic = "abort"`. The SAFETY comment in `Drop` is false after the loop breaks on a failed wait and destroys the window. `rg -i 'RoInitialize|CoInitialize|apartment' src` finds nothing, so the thread enters no single-threaded apartment whose modal loop could eat thread messages.
  - **Target:** the three private messages become thread messages.
    - `SystemWatch { thread_id: Arc<Handoff<u32>>, thread: Option<JoinHandle<()>> }`; `follow_system(held: &Handoff<u32>, ..)` files `GetCurrentThreadId()` after `open_window`, which made the thread's queue.
    - `window_proc` and `Drop` post with `PostThreadMessageW(id, ..)`. The loop matches `WM_SAVER_SETTING`, `WM_DESKTOP_SETTINGS` and `WM_STOP_WATCH` only when `message.hwnd` is null (a broadcast's never is), `WM_QUIT` always, and gives the rest to `DispatchMessageW`.
    - `WindowHandle` and its `unsafe impl Send` go. The held `JoinHandle` keeps the id from reuse; a post to an ended thread fails and is ignored.
    - Refused: checked reads of the message, which stop the panic but still act on a foreign message whose values are in range; this removes the collision, one `unsafe impl` and the false SAFETY claim.
    - Test, in `the_watch_reports_at_each_message_of_a_change`: find the window with `FindWindowExW` over the class, the one whose `GetWindowThreadProcessId` equals the filed id. Post `WM_APP` with lParam 7, then -1, and `WM_APP + 2` to it; each following `WM_SETTINGCHANGE` still reports `first`. Needs one Windows CI run.

- [ ] **HW-6, SO-03: two macOS power reports can arrive in the wrong order and leave the mode stale.**
  - **Where and what:** `PowerSaverObserver::report` (src/host/winit/platform/macos.rs:166-169) reads, then sends, with no lock; the joining thread calls it after `addObserver`, the posting thread at each change. Joining thread reads "off", the mode turns on, the poster sends "on", the joiner sends "off": the app stays on "off" until the next change.
  - **Target:** `ObserverIvars { reporting: Mutex<()>, on_change: .. }`; `report` holds `self.ivars().reporting.lock_unpoisoned()` over the read and the call, with the reason in a comment. The callback only sends an event, so it cannot re-enter. Refused: a separate type, whose test would only test std's `Mutex`. No test.

- [ ] **HW-7: a frame drawn during a maximize animation may keep an in-between size as the normal one.**
  - **Where and what:** macOS `is_maximized` is `isZoomed`, and `drawRect:` runs winit's handler, so a frame can fall inside AppKit's zoom animation. Whether one does cannot be read off the code.
  - **Target:** `SystemFacts` holds a candidate `{ rect: NormalRect, since: Instant }` and adopts it when the window starts to fill its screen, only if it stood for 500 ms or more, longer than AppKit's zoom. Refused: "the same size as the frame before", which also accepts two equal animation frames.
  - **Needs:** M9 confirms it; HW-1

- [ ] **HW-9: the refused-step branch of `both_players_play_each_gesture_alike` never runs.**
  - **Where and what:** every row of the table is `Ok` (src/host/winit/remote/tests.rs:645-690), so the `else` at :724-732 and `last` are dead. `Counter` shows one text, "Press me", as `extra` is false and containers carry no text (:248 reads exactly that list), so `nearest` is exact.
  - **Target:** a fifth row: `Action::click("Missing")` wants `Err(PlayError::Locate(LocateError::NotFound { locator: "Text(\"Missing\")".to_owned(), nearest: vec!["Press me".to_owned()] }))`. The branch then checks that a refused step leaves the gestures alone on both players. Add "a step on a missing text is refused" to the doc.

## Batch 10: the harness and the driver

Files: `src/host/{harness, headless_window.rs}`, `src/driver/`, `src/input/{mod.rs, input_queue}`; AP2 also `darkroom/src/driver/`

HD-4 and HD-8 are one change.

- [ ] **HD-5, HD-6, HD-9: `Harness::on_input` reads a stale pointer, misses a press's time, and keeps a button held after focus loss.**
  - **Where and what:** src/host/harness/mod.rs:402-417. HD-5: `peek_pointer_pos` is the live pointer, while a deferred move waits in the queue. HD-6: `last_press` is written only by `HarnessStage::note_press`, so `click`, frame, played click chains into a double click about 33 ms on. HD-9: `Input` cuts every gesture on `SurfaceFocusLost`, `held` does not, so the next press panics.
  - **Target:**
    ```rust
    /// # Panics
    /// When it presses a button that is held.
    pub fn on_input(&mut self, event: InputEvent<'_>) -> InputDelta {
        match event {
            InputEvent::PointerPressed(button) => {
                assert!(..); // as today
                let at = self.ui().input().pointer_pos_after_held_input();
                self.held[button.idx()] = Some(PressOrigin { at });
                self.last_press = Some(self.time);
            }
            InputEvent::PointerReleased(button) => self.held[button.idx()] = None,
            InputEvent::SurfaceFocusLost => self.held = [None; PointerButton::COUNT],
            _ => {}
        }
        ..
    }
    ```
    `Input::pointer_pos_after_held_input(&self) -> Option<Vec2>`, `pub(crate)`, beside `modifiers_after_held_input` in src/input/mod.rs, over `InputQueue::last_held_pointer(&self) -> Option<Option<Vec2>>`: the last held `PointerMoved` (its point) or `PointerLeft` (`None`), else the live position. `HarnessStage::note_press` gets an empty body and one line why: the door notes each press at the time the queue stamps it. `Remote` keeps its own.
    Tests: in `drag_to_latches_past_the_threshold_and_panics_under_it`: `click(A)`, `press(B)`, then `drag_to(A)` drags, and with a fresh harness `drag_to(B + (1, 0))` panics. In `play_acts_as_a_person`: harness click, frame, played click on "One" leave `one == 2`, `double == 0`. In `surface_focus_loss_ends_every_capture_and_clears_modifiers`: a press after the loss does not panic and is held.
  - **Public API:** behavior only: a `# Panics` section on `on_input`

- [ ] **HD-4: `HarnessSession::shot` can miss its own picture while input is held.**
  - **Where and what:** src/host/harness/harness_session.rs:81-105: `next_frame` first runs one frame for each held event, and `deliver_screenshot` keeps a picture for one frame only, so a copy that lands early is gone when `shot` looks.
  - **Target:** in `shot`, `h.deliver_held_input(self.app);` after the guards and before `request_screenshot`; exactly one frame then follows the ask. Test on `Board`: `h.double_click("One")`, then `shot(None)`: `app.double == 1`, and the picture equals `read_back()` of the settled window.
  - **Needs:** land with HD-8 (same lines)

- [ ] **HD-8: repeated shots on a lost device pile up asks, then report `ScreenshotsFull`.**
  - **Where and what:** harness_session.rs:81-93 asks before it learns of the loss; no frame paints the ask, and `MAX_PENDING_SCREENSHOTS` is 8.
  - **Target:** after the `paints()` guard: `if h.is_device_lost() { return Err(PlayError::DeviceLost); }`. Test, in `a_lost_device_fails_a_shot_and_a_settle_on_one`: nine shots on the lost device all give `DeviceLost`.
  - **Needs:** land with HD-4

- [ ] **HD-7: under a reduced frame rate `Harness::capture` moves the clock it says stands still.**
  - **Where and what:** `capture` calls `drive`, which starts by moving `time` to `earliest_repaint_at`. `FrameRuntime::take_frame_slot` (src/ui/frame_runtime, :238) restarts the grid for a sooner or later frame, so running off the grid is already handled.
  - **Target:** src/host/harness/mod.rs: `fn run_frame(&mut self, app: &mut impl App) -> RecordedFrame` is exactly one frame at `self.time`; `drive` holds the clock to `earliest_repaint_at`, then calls it; `capture` calls `run_frame`. Test, in `a_capture_is_one_frame_at_the_parked_clock`: a GPU harness with `system_reductions(Reductions::ALL)` captures at 0 and at 16 ms, and `h.time == 16 ms`.

- [ ] **HD-2: `Action::Type` past 512 characters after a newline or a tab drops or misdirects text.**
  - **Where and what:** src/driver/play.rs:155-165 sends two events a character with no frame. After a command key they queue, and the queue flushes whole at 1024 (src/input/mod.rs:499-506). The edit pass breaks at Enter, and the check behind it is a `debug_assert!`, so release loses the rest in silence.
  - **Target:**
    - src/driver/play.rs: `const TYPED_AT_ONCE: usize = MAX_HELD / 4;` (256 characters, 512 events). `Type` sends chunks of it and calls `stage.settle()?` before each chunk after the first; one frame is not enough on a remote. The untypable check stays ahead of the first chunk. `MAX_HELD` becomes `pub(crate)`.
    - `Harness::type_text` has no app to run frames with. An assert on the burst's length would refuse long plain text, which never queues and works today. Assert instead, before each key, that the queue is not full: `Input::is_queue_full(&self) -> bool`, `pub(crate)`, beside `has_held_input`. Not in `on_input`: `a_full_queue_applies_every_held_event_at_once` feeds a flush through it on purpose.
    - Tests: `Board`, field focused, `Type("a\n" + "b" x 600)`: `committed == Some("a")` and the text holds all 600 `b`. Two fields, `Type("name\t" + "x" x 600)`: the first holds "name", the second 600 `x`. A `ScriptedStage` row of 300 characters: 256 key pairs, `Settle`, 44 pairs, `Settle`. `type_text("\n" + "b" x 600)` panics; `type_text("b" x 2000)` does not.
  - **Public API:** behavior only: a `# Panics` line on `Harness::type_text`

- [ ] **HD-3: `Harness::resize` away and back before a frame leaves the texture blank.**
  - **Where and what:** `note_target` (src/ui/window_frames/present/mod.rs:94-100) invalidates only when the `TargetKey` moves; after A, B, A the key is equal and the texture is new. `invalidate_target_contents`' own doc says every rebuild at the same key owes the call.
  - **Target:** src/host/harness/mod.rs, `resize`, `Gpu` arm: `self.window.frames.invalidate_target_contents();` after `target.resized`. Test: at the end of `a_new_display_reads_back_the_new_size_and_scale`, read back, resize to (8, 6) and back to (4, 4) with no frame between, one frame, and the read-back equals the first.

- [ ] **HD-10: `Harness::window_commands` shows an open of the harness's own live window.**
  - **Where and what:** `WindowLog::default()` starts with nothing open (src/host/harness/mod.rs:248), while the method's doc leaves out an open of an open window. Every harness opens with `Harness::WINDOW` (harness_builder.rs:202).
  - **Target:** `WindowLog::new()` with `open: vec![Harness::WINDOW]` in place of the derived `Default`; `WindowFrames::token` keeps its `winit` gate. Test, at the head of `each_frame_shows_the_window_commands_it_filed`: `open_window(Harness::WINDOW, ..)` files nothing. The last loop, two closes of token 0, still passes: the second takes the kept `(Close, None)` arm.
  - **Public API:** behavior only, to what the doc says

- [ ] **HD-11: no headless host can report a double-click time, though the module doc says it can.**
  - **Where and what:** `HeadlessWindow` sets the scheme and the reductions only; src/host/system_preferences.rs:1-3 says a headless host takes the settings "from its builder and its setters".
  - **Target:** the doc: "a headless host takes the scheme and the reductions from its builder and its setters, and reports no double-click time". If a caller asks for setters later: `system_double_click(self, interval: Duration) -> Self` on `HarnessBuilder` and `OffscreenHostBuilder`, `set_system_double_click(&mut self, interval: Duration) -> &mut Self` on both hosts, over one `HeadlessWindow::set_system_double_click`; a plain `Duration`, as `apply` keeps the last time on `None`. The clock test (harness/tests/clock.rs:100-137) then uses it.
  - **Public API:** none
  - **Decided:** the doc alone, as no caller asks for a setter.

- [ ] **AP2: `Locate::find_all` makes an app fill a `LocateError` it cannot fill.**
  - **Where and what:** src/driver/locator.rs:54-63, :194-304; src/driver/error.rs:17-60; darkroom/src/driver/locator.rs writes `format!("{self:?}")` for its own place, puts a reason into `nearest`, and copies `nearest` and `NEAREST`.
  - **Target:**
    (Declared in the proposal.)
    `LocateMiss` is data, as `EntryMismatch` is: no `std::error::Error`, and exhaustive, since apps build it. `Locator::find_each` alone turns a miss into a `LocateError` with the whole locator's text; `LocateError` gains `Refused { locator: String, reason: String }`. The text target uses `not_found` too, and darkroom deletes its copy. A `String` reason, as an app's reasons are an open set and the error is `Clone + PartialEq` and crosses threads; refused: an associated error type, which would put a type parameter on `PlayError` and all that hold it. Tests: a missing `App(place).nth(1)` reports exactly that text; a refusal prints its reason and no "nearest".
  - **Public API:** `LocateMiss` added, `Locate::find_all`'s error changed, one `LocateError` case added
  - **Decided:** approved, with the matching darkroom edit.

- [ ] **DU10: Tests build by hand the event that `Harness::insert_text` sends.**
  - **Where and what:** AGENTS.md: "No caller is no reason to remove". `Chrome::with_paint` (src/primitives/paint/chrome.rs:114) is the value setter beside `with_corners`, not a second route. `Harness::insert_text` (src/host/harness/mod.rs:614) matches `Action::InsertText`, and `on_input` is documented as the way "for an event no method below sends", so the tests that build the event by hand take the wrong route.
  - **Target:** both functions stay. src/input/tests/ime.rs:48, :50, :63, :95, :123, :128, src/input/tests/trickle.rs:219 and src/widgets/text_edit/tests/ime.rs:84 call `h.insert_text(..)`; a site that asserts on the `InputDelta` of `on_input` keeps it.

- [ ] **DU8: One test worker sleeps for time to pass; the other is sound.**
  - **Where and what:** src/host/harness/tests/play.rs:466 sleeps so that the harness polls it while busy; only `harness/mod.rs:864` calls `is_busy` in a settle. src/host/winit/frame_log.rs:254: `wait_changed` takes no clock or waker, std shows no parked waiter, and the test is right in either order.
  - **Target:** play.rs `struct Worker { busy: Arc<AtomicBool>, frames: u32, polled: mpsc::Sender<()> }`; `is_busy` reads the flag, does `self.polled.send(()).ok()`, returns what it read; the worker's thread waits on `recv()` where it slept. The `stuck` worker drops its receiver. frame_log.rs stays.

## Batch 11: painting geometry and shaders

Files: `src/renderer/`, `src/gpu/pipeline/`, `src/gpu/backdrop/tests/`, `src/effect/stock/glass.wgsl`, `src/primitives/{wgsl, packed, geometry}`, `src/shape/geometry/`

Goldens of the gradients page, turned icons, text and images, and glass are looked at, then rewritten. RF1 comes before RF2, and PG3 before DU1.

- [ ] **PG1: `Spread::Reflect` paints the ramp backwards.**
  - **Where and what:** src/primitives/wgsl/gradient_fill.wgsl:34 gives 1 at t 0 and 0 at t 1; nothing on the CPU compensates. SVG 2 defines reflect as start-to-end first (https://www.w3.org/TR/SVG2/pservers.html). The same function serves the material fill (src/effect/material.wgsl:34) and a conic, both reversed today.
  - **Target:** `return 1.0 - abs(fract(t * 0.5) - 0.5) * 2.0;`. Test in src/primitives/wgsl/tests.rs, a `QuadPipeline::SHADER.probe` of `palantir_apply_spread` over (t, mode), within 1e-6 (that body holds the function with its constants substituted): Reflect -0.25 -> 0.25, 0 -> 0, 0.25 -> 0.25, 1 -> 1, 1.5 -> 0.5, 2 -> 0; Repeat -0.25 -> 0.75, 1.5 -> 0.5; Pad -0.25 -> 0, 1.5 -> 1; all three give 0.25 at 0.25. Golden showcase_gradients_page: the tile becomes blue at the center, orange at r 0.25.
  - **Public API:** behavior only: every `Reflect` gradient turns around. No use in darkroom.

- [ ] **GP1: A turned shadow's corner tables are planned from its surface-aligned bounds and read in its own frame, so corners go untabled (drawn square) or read texels nobody baked.**
  - **Where and what:** arithmetic redone with `SHADOW_REACH_SIGMAS` 4, half-width 0.5. A 200x20 box, r 8, σ 4, centered (300,300): quad 232x52 = (184,274)..(416,326), reach 16.5. Own frame's top-left region 183.5..224.5 x 273.5..314.5. Turned 90° `shaded_rect` is 273..327 x 183..417, which meets NONE of the four regions, so there is no census entry, `tabled` stays true, and `tabled_cutout` returns 0 for every corner. The missing cutout is up to (1-π/4)·64/(2π·16) = 0.137 of the color. Two limits: (a) one such shadow does not pay for tables at 0° (40.5²·4·12 = 78,732 < 104²·24 = 259,584), so it is `General`, not "four codes"; (b) at 180° with equal radii the corners agree by symmetry; a mismatch needs 90° (span transposed) or unequal radii.
  - **Target:** src/renderer/render_buffer/shape_header.rs:
    - `pub(crate) fn own_shaded_rect(&self) -> Rect`: `shaded_rect()` at rotation 0, else `rect.inflated(AA_HALF_WIDTH)` with no rounding to pixels.
    - `pub(crate) fn to_own_frame(&self, surface: Rect) -> Rect`: `surface` at rotation 0, else `surface.turned_cover(self.rect.center(), -rotation)`.
    - cutout_plan `census_shadow`/`build`: shown area from `own_shaded_rect()` and `to_own_frame(viewport)`; a corner's texels from `own_shaded_rect() ∩ to_own_frame(scissor)`. `shaded_rect()` stays for `reached`, `covered` and `CensusShadow.shaded`, which are surface questions. A cover over-counts under a turn, which bakes more or picks `General`; both are right.
    - Tests in cutout_plan/tests.rs: (1) the 200x20 shadow at 0 and FRAC_PI_2: `General` in both (90° answers `TablesWide` today). Four copies, at 0 (314,928) and at FRAC_PI_2 (41²·4·12·4 = 322,752) against 259,584: `TablesWide`, four equal codes, none NONE, the same key. (2) 200x200, r 26, σ 16, centered (300,300), FRAC_PI_2; it pays (155²·4·12 = 1,153,200 > 98²·24 = 230,496). A full frame, then a partial one under scissor (136,136,64,124): one bake of lo (18,55), hi (98,98), where today gives lo (55,18). (3) one visual test: the long shadow turned 90°, whole and partial, against the shading reference `disable_cutout_tables`.

- [ ] **RF1: A shape thinner than half a pixel rounds to an empty rect, whose scissor cover is one pixel, so it draws a stray pixel or an empty instance.**
  - **Where and what:** `physical_rect` rounds before the scissor is taken; `URect::covering` floors and ceils, so 10.5..10.5 covers 10..11. `drop_shadow` and `halo` read `rect.physical` and build their own grown rect, so a shadow of an empty source is not affected. A clip gets an empty scissor, which is right.
  - **Target:** `ScaledRect::from_physical` (src/renderer/frontend/composer/lowering.rs:29) sets `urect: URect::ZERO` when `physical.is_paint_empty()`, and `turned_rect` does the same. `icon()` takes `turned_cover` only of a non-empty rect. `effect()` returns early on an empty unturned rect, as its halo would divide by a zero length.
    - Test in composer/tests/scaling.rs: a 0.3x16 fill and icon, still, translated (0.5,0.5), and turned π/6: no icon in any; the fill gives none, none, one. A 1x16 pair gives one of each in all three.
  - **Needs:** land with RF2, as both edit `icon()`

- [ ] **RF2: A turned icon or text run orbits a pivot that was not snapped with it.**
  - **Where and what:** traced: icon rect (10.5,10,16,16) at scale 1 rasters at x 11..27, center (19,18), while the pivot stays (18.5,18): an orbit of radius 0.5 through a turn.
  - **Target:** the pivot moves by what the snap moved the box. Icon: `pivot += raster_center - physical_rect(p.rect, EdgeRounding::Exact).center()`, with its bounds the raster rect inflated by `AA_HALF_WIDTH` and then `turned_cover` about the moved pivot. Text: `pivot += snapped.min - exact.min`, the spin taken after `physical_rect`. The unturned path does not change.
    - Tests: that icon turned π/2 -> row pivot (19,18); a text run whose snap moves it by 0.5 in x -> pivot moved by (0.5,0); an owner at x = 10 -> pivots unmoved.
  - **Public API:** behavior only: turned icons and text at fractional positions move by up to half a pixel; their goldens are looked at and rewritten
  - **Needs:** RF1

- [ ] **RF3: A dash pattern that divides a curve exactly can gain one dash of no length at its end, which round caps draw as a dot.**
  - **Where and what:** composer/curve_run.rs `push_dashes`. f32 simulation: a circle of r 3 in 7 periods divides to 7.0000005, so 8 runs; 42 of 1140 circles. Straight lines are not safe: a line 60 px long at x 1000.3 with a 20 px period sums to 60.00006 and gives 4 runs, not 3. The error is absolute, in ulps of the coordinates (0.0009 px at 8000, 0.0019 at 30000), so a relative slack of 4 ulp still fails 12 of 3000 lines at x 1500.
  - **Target:** `/// How far a curve's f32 length may pass a whole number of periods before a dash starts there: under 1/128 px for coordinates below 2^16, as ComposeSession::DECAL_SLACK_PX states.` `const END_SLACK_PX: f32 = 1.0 / 64.0;` and `count = (((total - END_SLACK_PX) / period).ceil().max(0.0) as u32).clamp(1, MAX_DASHES)`. No simulated case fails. Cost: a last dash under 1/64 px is not drawn.
    - Tests, extending `a_dashed_curve_is_a_run_for_each_dash_by_arc_length` (tests/curves.rs:592): circle r 3, on = off = 6π/14, round -> 7 ranges [k/7, (k+0.5)/7]; the line (1000.3,5)..(1060.3,5), 10 on 10 off -> 3 ranges, [0,1/6], [1/3,1/2], [2/3,5/6]. The existing cases keep their counts.

- [ ] **GP2: A cubic whose end handle has no length starts or ends along its chord, not its tangent.**
  - **Where and what:** src/gpu/pipeline/curve_pipeline/shader.wgsl `cubic_pos_tan`; at t = 0 with p1 = p0 the derivative is exactly 0. Skia's `SkEvalCubicAt` handles the same case ("In this case, use the next control point or the end points to compute the tangent", https://raw.githubusercontent.com/google/skia/main/src/core/SkGeometry.cpp). Picking `p2 - p0`/`p3 - p1` by the half is right only at the ends; the first derivative that does not vanish is right everywhere, for one expression.
  - **Target:** in `cubic_pos_tan`, where the derivative is under 1e-8 squared: `let bend = u * (p2 - 2.0 * p1 + p0) + t * (p3 - 2.0 * p2 + p1); out.tan = select(-bend, bend, t < 0.5);` then, if that is under 1e-8 squared too, the chord and then +x as today. At t = 0 with p0 = p1 it is p2 - p0; at t = 1 with p2 = p3 it is p3 - p1; with three equal points it is 0 and the chord is exact; at an interior cusp it is the cusp's axis. The second half's sign makes the end point outward.
    - Test: `CurvePipeline::SHADER.probe` over `cubic_pos_tan`, normalized, within 1e-6: (0,0),(0,0),(100,0),(100,100) at t 0 -> (1,0) (today (0.7071,0.7071)); (100,100),(100,0),(0,0),(0,0) at t 1 -> (-1,0); (0,0)x3,(100,100) at t 0 -> (0.7071,0.7071); the cusp (0,0),(100,100),(0,100),(100,0) at t 0.5 -> (0,1), the way the curve arrives (today (1,0)); an ordinary cubic (0,0),(0,30),(60,30),(60,0) at t 0 -> (0,1).
  - **Public API:** behavior only: such curves' ends turn to the right angle

- [ ] **GP7: The image vertex stage writes the turn out by hand.**
  - **Where and what:** image_pipeline/shader.wgsl `vs` against wgsl/turn.wgsl. `palantir_turned` returns `p` at rotation 0, so it needs no branch.
  - **Target:** the `if (rotation != 0.0)` keeps only the outset of `c`; after it `let at = palantir_turned(rect_min + c * rect_size, rect_min + half, rotation);`. The unturned path is bit-identical. `turned_images_match_golden` is the check; a turned vertex may move by an f32 step.

- [ ] **GP5: Nothing holds `RoundedClip` to the WGSL struct it is read as.**
  - **Where and what:** `PalantirImmediates`, `BlurParams`, `PalantirBackdrop` and `PalantirSpectrumCell` have `assert_struct_layout` tests; `PalantirClip` (primitives/wgsl/frame.wgsl:15) has none. Layer order is no obstacle: rounded_clip/tests.rs already imports `QuadPipeline` and probes its shader.
  - **Target:** one test in src/renderer/render_buffer/rounded_clip/tests.rs: `QuadPipeline::SHADER.assert_struct_layout("PalantirClip", size_of::<RoundedClip>(), &[("min", offset_of!(RoundedClip, mask_rect.min)), ("size", offset_of!(RoundedClip, mask_rect.size)), ("corners", offset_of!(RoundedClip, corners))])`; 24 bytes, offsets 0, 8, 16.

- [ ] **SH-3, PG4: A rect of negative size mirrors a point shape instead of painting nothing.**
  - **Where and what:** `Rect::validate` says a negative size "paints nothing" (src/primitives/geometry/rect/mod.rs:56), and boxes keep that, but `Fit::map` divides the negative size and mirrors. Triangle (0,0) (4,0) (0,4) `Fill` at (8, 0, -6, 10): scale (-1.5, 2.5), corners (8,0) (2,0) (8,10), painted. Contradicts `FitMap`'s "the scale is positive". PG4's clamp in `PointPlacement::map` covers one of the three callers of `geometry::layout_rect`.
  - **Target:** src/shape/geometry/mod.rs `layout_rect` returns the rect with each size axis `.max(0.0)`; its doc: a negative size reads as none. `Rect::validate` doc: "a negative size is not refused: a shape reads it as none". `FitMap` doc: "The scale is zero or above". `Natural` still places by `min`. Tests: in triangle_geometry `the_corners_fit_the_owner_where_placed`, that triangle at (8, 0, -6, 10) is `None` under `Fill` and `Contain`; `PointPlacement::map` with `Fill` of a 4 x 4 extent into (10, 10, -5, 5) has scale (0, 1.25); in bezier_geometry `a_collapsed_curve_paints_its_cap`, a row with a rect of negative width and zero height paints the cap at `min`.
  - **Public API:** behavior only (a negative rect no longer mirrors a triangle, curve, polyline or mesh)

- [ ] **PC-1, PC-5: The stock glass reads its lens uncoerced and raises possibly negative bases to a power, so an index under 1, or a rounding, gives NaN pixels.**
  - **Where and what:** `Lens::coerce` has one caller, src/shape/paint/capture_params.rs:41. src/effect/stock/glass.wgsl:201 `pow((n-1)/(n+1), 2.0)` has a negative base below index 1, and WGSL defines `pow` by `exp2(y * log2(x))`; :94 `sqrt(k)` is NaN at index 0.95 half a pixel in (k = -0.047). `pow(1.0 - cos_in, 5.0)` goes negative where `cos_in` rounds past 1, which WGSL's 2.5 ULP division allows. A CPU-side coercion was weighed and refused: parameters are generic f32 lanes (`MaterialEffect`) that a theme file fills, so only the shader knows they are a lens.
  - **Target:** glass.wgsl: `struct GlassLens { bezel: f32, thickness: f32, index: f32, dispersion: f32, highlight: f32 }`, built once in `effect` by `glass_lens(params)` as `max(bezel, 0)`, `max(thickness, 0)`, `max(refractive_index, 1)`, `saturate(dispersion)`, `saturate(highlight)`, the rules of `Lens::coerce`. It replaces the bare `vec4` in `glass_displacement`, `glass_index`, `glass_ray`, `glass_spectrum` and `glass_glint`. In the glint: `let r = (lens.index - 1.0) / (lens.index + 1.0); let f0 = r * r; let away = max(1.0 - cos_in, 0.0); let away2 = away * away; let fresnel = f0 + (1.0 - f0) * away2 * away2 * away;`. Highlight stays a factor at the call.
    - src/primitives/effect/lens.rs doc: "each coerced into its kind where the glass and its reach read it"; `Lens::coerce` names the shader's copy.
    - Tests in src/gpu/backdrop/tests/dispersion.rs: the two probes pass `GlassLens(16.0, 12.0, .., 1.0)`; `the_glint_fades_...` keeps its values. New: `frame` over a white edge with `Lens { bezel: 16, thickness: 12, refractive_index: 0.95, dispersion: 2.0, highlight: -1.0 }` equals `frame` of the same lens coerced (index 1, dispersion 1, highlight 0), and every channel is finite.
  - **Public API:** behavior only for lenses out of range; one doc line. Glass goldens may move by a rounding

- [ ] **PG3, SO-04: The aarch64 half conversions are inline asm that promises `preserves_flags`, which `fcvtn`/`fcvtl` break, where std has the intrinsics.**
  - **Where and what:** std source (core_arch arm_shared/neon/generated.rs:8601, :8712): `vcvt_f16_f32`, `vcvt_f32_f16` and `float16x4_t` are stable on aarch64 since 1.94, need `neon` alone (not `fp16`), and are tested to emit `fcvtn`/`fcvtl`. The toolchain is pinned at 1.100.1 and no `rust-version` is lower. They are the only `asm!` in src.
  - **Target:** src/primitives/packed/half_simd/aarch64.rs: delete `widen`, `narrow` and the `asm` import; call the two intrinsics, transmuting `[u16; 4]` to and from `float16x4_t`. The `unsafe` blocks stay (a transmute, and a `target_feature` call); their SAFETY text says NEON is in the aarch64 baseline. The module doc keeps why `half`'s slice path is not used. `inline_conversions_match_the_scalar_kernel` (all 65536 decodes, NaN payloads) stays as it is and is the check.
  - **Needs:** M2

- [ ] **DU1: The F16C path is chosen by two mechanisms, and its scalar fallback is compiled out of static builds.**
  - **Where and what:** README.md:173-203 documents baseline x86-64 as supported, so the run-time detection stays. `is_x86_feature_detected!("f16c")` already expands to `cfg!(target_feature = "f16c") || <runtime>` (std_detect `detect/macros.rs`, `detect_feature`), so the hand-written `cfg` pairs repeat it.
  - **Target:** src/primitives/packed/half_simd/x86_64.rs: `to_f32x4`, `from_f32x4` and `scaled` each become `if std::arch::is_x86_feature_detected!("f16c") { unsafe { ..._f16c(..) } } else { ..._scalar(..) }`, and `from_f32x4_scalar`, `to_f32x4_scalar` lose their `cfg`. A static build folds to the instruction, and every x86 build type-checks the fallback, so no extra CI lane. tests.rs: the reference is `f16::from_bits(b).to_f32_const()` and `f16::from_f32_const(x).to_bits()`, as `half`'s `to_f32` and `from_f32` take the hardware path too. The magnitude sweep, the 12 edge values of aarch64.rs:79-125 and the mixed-lane decode `[bits, bits ^ 0x3C00, !bits, 0]` move there; both per-arch test mods go, as the shared tests run on each arch.
  - **Needs:** PG3/SO-04 first: it names `inline_conversions_match_the_scalar_kernel` in aarch64.rs as its check, which this then folds into the shared test over the same 65536 patterns

- [ ] **RF4: One node's shapes outside the damage are all encoded.**
  - **Where and what:** the encoder culls per subtree in `encode_node`, and the composer by viewport and clip, not by damage. One canvas node of thousands of wires encodes all of them on a partial frame.
  - **Target:** skip a shape whose `Paint::screen` misses the damage inflated by `damage_cull_margin`, while still advancing the text-run cursor, `paint_animation_cursor.sample` and the backdrop tickets.
  - **Needs:** M7 confirms it

- [ ] **GF4: The canvas's size class can be nearly the whole surface for a third of its damage.**
  - **Where and what:** arithmetic redone: bounds 1088x576 are 30.2 % of 1920x1080, and their class 1920x1024 is 94.8 %. Only devices whose passes move the whole target (`WholeTarget`) pay for the class.
  - **Target:** the class takes a finer step, so a canvas covers little more than its bounds. If M8 refutes it, record the number in .notes/PERF.md and close.
  - **Needs:** M8 confirms it

## Batch 12: values checked at the door

Files: `src/shape/`, `src/animation/`, `src/clipboard/`, `src/effect/`, `src/primitives/`, `src/text/{run.rs, icons}`, `src/widget_core/`, `src/icons/`

PI-2 and PI-5 are one edit. `cargo drive surface` after PC-3, AP6 and AP7.

- [ ] **SH-2: `EffectPaint::fallback` stores its brush unchecked, so a bad brush panics later, away from the setter.**
  - **Where and what:** src/shape/effect_paint.rs:117 stores as is; siblings `outside` and `backdrop_blur` check through `domain::length`; `sealed::DrawWith::check` runs only `check_effect`. `Brush::validate` (src/primitives/brush/mod.rs:42, `pub(crate) const`, track_caller) exists.
  - **Target:** `#[track_caller] pub fn fallback(mut self, fallback: impl Into<Brush>) -> Self` converts, calls `fallback.validate()`, stores. `# Panics`: "Unless `fallback` holds its kinds, as a [`Paint`](crate::Paint)'s fill does." Tests in `builders_refuse_what_they_check` (src/shape/tests/builders.rs:33): `RgbaF32::new(f32::INFINITY, 0.0, 0.0, 1.0)` panics with `color::CHANNEL_RULE`; `Gradient::linear(f32::NAN, [WHITE, BLACK])` with `domain::ANGLE_RULE` (the gradient's constructor does not check its angle, so the setter is where it fails).
  - **Public API:** behavior only (panics at the setter, documented)

- [ ] **PI-5: a non-finite target is accepted on first touch and on the steady path.**
  - **Where and what:** animation_map_typed.rs: the Vacant arm returns before the assert, and `inf == inf` takes the steady path; `Ui::animate` documents "When an animated target is not finite" (src/ui/mod.rs, `# Panics`).
  - **Target:** private `#[track_caller] fn assert_finite<T: Animatable>(id: WidgetId, slot: AnimationSlot, target: &T)` with the present test, `target.sub(target).magnitude_squared().is_finite()`, and message; called in the Vacant arm and where the assert stands. An infinite target can then never be stored, so the steady path needs no check. An instant spec checks nothing, and `# Panics` says so. `Size::INF` still passes, as `Size::sub` answers 0 for a non-finite axis (size.rs:217). Extend `a_non_finite_target_is_refused` (src/animation/tests/duration.rs:326) with first touches at NaN and INFINITY.
  - **Public API:** behavior only (the documented panic now holds on first touch)
  - **Needs:** PI-2

- [ ] **PI-2: a row created and retargeted in one frame starts a motion from a value no frame showed.**
  - **Where and what:** src/animation/animation_map_typed.rs `tick`: the Vacant arm inserts at rest, and a later pass of the same `render_frame_idx` (warm-up, first, second: src/ui/window_frames/mod.rs:290-334, :416-425; the index moves once a frame, tests/frames/passes.rs:198) retargets it as a change. The row's present fields cannot tell this from a row shown earlier, so a field is needed.
  - **Target:** `AnimationRow` (src/animation/animation_row.rs:256) gains `pub(super) shown: bool`, "whether a frame before this one showed the row", false on insert. In `tick`, after `already_advanced` is computed and before the steady path: `row.shown |= !already_advanced;`. After the finite check, before retargeting: `if !row.shown { row.target = target.clone(); row.key = key; return true; }`. Tests beside `second_tick_in_same_frame_does_not_double_advance` (src/animation/tests/spring.rs:236): same frame, target 0 then 1 gives value 1, settled, no repaint; next frame, target 2 gives value 1, unsettled. Harness: an autofocused `TextEdit` wears the focused look in its first frame.
  - **Public API:** behavior only (no motion on a widget's first frame)
  - **Needs:** PI-5 (same function, one edit)

- [ ] **PI-7: four animation tests repeat one property in words of a removed API.**
  - **Where and what:** src/animation/tests/ui_animate.rs `animate_with_snap_spec_snaps_and_skips_repaint`, `animate_some_then_none_drops_stale_row`, `widget_look_animate_resolves_components_and_falls_back`; duration.rs `instant_duration_is_noop_and_drops_row`. They name `Some(spec)`, `None` and `WidgetLook::animate`, none of which exist.
  - **Target:** one test in ui_animate.rs over `[AnimationSpec::SNAP, AnimationSpec::duration(Duration::ZERO, Easing::Linear)]`: the first call gives 1.0, no repaint, 0 rows; `FAST` 0 to 1 gives 1 row; the instant spec then gives 1.0 and 0 rows; `FAST` at 5.0 starts fresh at 5.0. Delete the three it covers. The look test becomes pure asserts on `WidgetLook::to_animated` beside `WidgetLook`: chrome equal, text equal to the ambient style with no overrides, each named axis wins.
  - **Needs:** PI-2, PI-5 first, so the rows are asserted once

- [ ] **PI-4: after a refused read the clipboard answers its own old text as if it were current.**
  - **Where and what:** src/clipboard/clipboard_state.rs: `mirror_cur` stays true past another process's write, so a refused `text()` answers the old copy as `Ok`, while `image()` in the same state errs. Pinned by `unreadable_primary_answers_from_a_current_fallback` (src/clipboard/tests.rs), so that test changes.
  - **Target:** `clipboard_state.rs`, all crate-private:
    (Declared in the proposal.)
    `held` is `Some` after a refused write or any write with no primary; an accepted write sets `None`. `text()`: no primary, the held text or `""`; `held` is `None`, the primary's answer, error included; `held` is `Some`, read the primary: text that differs from a known `primary_then` drops `held` and is returned; with `primary_then: None` the text read becomes the reference; otherwise the held text (`""` for an image). `image()` follows the same order. Delete src/clipboard/memory_backend.rs, `Authority` and `mirror_cur`; `internals::buffer_has_image` reads `held`. Tests: read "A", the primary moves to "B" and refuses: `Err(ClipboardError)`; an accepted `set_text("copied")`, then a refusing primary: `Err`; the refused-write tests stay as they are.
  - **Public API:** behavior only (`Clipboard::text` errs where it answered an old copy)
  - **Decided:** the error, as `image` answers already. Refused: the mirror, which may no longer be what was copied. Price: that paste does nothing and is repeated.

- [ ] **PC-2: a small PNG can make palantir allocate gigabytes.**
  - **Where and what:** src/primitives/paint/image/png_rgba.rs:16-27 resizes to `output_buffer_size`, which png 0.18.1 refuses only past `isize::MAX`. Callers: `Image::from_png` and src/text/cosmic/bitmap_raster.rs:96.
  - **Target:** `pub(crate) fn decode(bytes: &[u8], out: &mut Vec<u8>, max_bytes: usize) -> Result<UVec2, png::DecodingError>`; it compares `width * height * 4` in `u64`, the size after widening to RGBA, with `max_bytes` before any resize and answers `DecodingError::LimitsExceeded`. `Image::from_png` passes 512 MiB, the `image` crate's default `max_alloc` (https://docs.rs/image/latest/image/struct.Limits.html), stated under `# Errors`. bitmap_raster.rs passes `const MAX_STRIKE_BYTES: usize = 4 * 2048 * 2048`, 16 MiB, a value of our own. Refused: lazily zeroed pages alone, which a compressed bomb still fills. Test: a hand-made header of 60000 x 60000 with no data is `Err(LimitsExceeded)` and `out` stays empty.
  - **Public API:** behavior only (a documented limit)

- [ ] **PC-3: an effect's WGSL may declare an `override`, which nothing can set and which panics at pipeline build.**
  - **Where and what:** naga validates uninitialized overrides only once they are resolved; the pipeline build then reports `MissingValue` as an uncaptured error, which src/gpu device health panics on. In src/effect/contract.rs `check`, the first pass is the app's text, `CONTRACT`, `TURN`, `BACKDROP` and the image declarations. The only `override`s of palantir's WGSL are in wrapper.wgsl, atlas_pages.wgsl, frame.wgsl, quad.wgsl, shadow.wgsl and blur.wgsl, none of them in that pass. No showcase or darkroom effect declares one (grep over src, showcase, examples, darkroom, app).
  - **Target:** refuse every `override`, not only those without a value: none can be set, so `const` says the same, and one with a value can still fail at pipeline build when its expression does. After `check_bindings` on the first pass's module: `if let Some((_, own)) = app.module.overrides.iter().next() { return Err(EffectError::Override { name: own.name.clone().unwrap_or_default() }); }`. src/effect/error.rs: `Override { name: String }`, displayed "the effect's WGSL declares override `gain`, which nothing sets; declare it a `const`". Document it on `EffectSource`. Two rows in `each_refusal_is_its_own_case` (src/effect/tests/loading.rs): `override gain: f32;` and `override gain: f32 = 1.0;`.
  - **Public API:** one case more on `EffectError`
  - **Decided:** approved. Refused: an existing case for it, which would name another fault.

- [ ] **PC-4: `ColorCoords::from_color` takes a non-finite color and fails later, in debug only.**
  - **Where and what:** src/primitives/color/color_coords/mod.rs:40; the first check is a `debug_assert` in okhsv's peak scale. The color picker (src/widgets/color_picker/mod.rs:321, :635) passes the app's bound color, so in release a NaN color now panics there, as `RgbaF32` does wherever else it enters.
  - **Target:** `#[track_caller] pub fn from_color(..)` opens with `color.validate()`; `# Panics`: "Unless `color` is a [color](crate::widget::domain::is_color)." The picker's docs state the same. Test: NaN and INFINITY for each `ColorModel::ALL` panic with `CHANNEL_RULE`.
  - **Public API:** behavior only (documented panic)

- [ ] **AP1: `Rect::clamp_to` checks its operands in debug alone.**
  - **Where and what:** src/primitives/geometry/rect/mod.rs:308-325, a public fn with a `debug_assert`, and its test (rect/tests.rs:179) is ignored in release. AGENTS.md: "One behavior in every build". About ten internal callers, some per paint row (cascade/paint_rect.rs:48, compose_session.rs, clip_stack.rs:70, damage/region/mod.rs).
  - **Target:** `#[track_caller] pub const fn clamp_to(self, bounds: Self) -> Self` with one release `assert!` per operand; `# Panics`; delete the sentence on silently wrong results; un-ignore the test and probe each operand's message.
  - **Public API:** behavior only (panics in release as in debug)
  - **Needs:** M4. Only if the numbers show the checks, a `pub(crate)` twin keeps the debug check for the internal callers

- [ ] **TX-7: an icon with an SVG filter or a blend mode is surveyed as tintable and loses its colors.**
  - **Where and what:** svg_facts.rs:46 recurses into a group and reads neither `filters()` nor `blend_mode()` (both public on `usvg::Group`, tree/mod.rs). The rasterizer then keeps alpha alone. Blend modes count too: `multiply` over one color makes a second one. Masks, clips and opacity change alpha only. No icon in the repository uses either.
  - **Target:** in `Survey::walk`, on `Node::Group(child)`: `if !child.filters().is_empty() || child.blend_mode() != usvg::BlendMode::Normal { self.tintable = false; }`, then recurse, commented "a filter or a blend can make a color no paint names". Conservative by choice: a plain blur also stops an icon from tinting, and then draws its own artwork, never a wrong color. Tests in `survey_reads_viewbox_and_tintability`: a one-color rect in a group with `feDropShadow flood-color="#f00"` and one in a group with `mix-blend-mode:multiply` are not tintable.
  - **Public API:** behavior only: `IconTable::from_svgs` marks such an icon as not tintable; add "no filter or blend mode" to `IconDefinition::tintable`'s doc. A baked set keeps its generated flag until generated again.

- [ ] **TX-8: a baked icon whose SVG does not parse draws nothing and says nothing.**
  - **Where and what:** icon_rasterizer/mod.rs:81 `.ok()`. `from_svgs` refuses such an icon with `IconTableError::Unreadable`, so only `IconTable::baked`, which "parses nothing", reaches it. The other raster drops log (raster_pass.rs:257, :284, :306).
  - **Target:** in the `or_insert_with`, `match svg_facts::parse(…)`: `Ok(tree) => Some(tree)`, `Err(error) => { log::warn!("icon {:?} is not a readable SVG: {error}", def.name); None }`. It runs once per parse, so it repeats only after `MAX_PARSED_TREES` retires the entry. `unparseable_icon_fails_once_and_is_not_retried` already pins the once; no new test.

- [ ] **PI-6: `Shortcut::from_str` builds control characters as keys and misreads a spaced `+`.**
  - **Where and what:** src/primitives/input/shortcut/mod.rs `parse_key` builds `Key::Char(c)` past `Key::from_char` (key/mod.rs:70, `None` for a control character); `strip_suffix("++")` reads untrimmed text. Low severity.
  - **Target:** `(Some(c), None) => Key::from_char(c.to_ascii_lowercase()).ok_or(ParseShortcutError::Key)`. In `FromStr`: trim the text; if it ends in `+`, strip it and `trim_end` the rest: an empty rest is the bare `+` key; a rest that ends in `+` gives the modifiers before that `+` and the key `+`; any other rest is `NoKey`. Rows in `shortcuts_parse_from_text` (tests.rs:291): `"ctrl+\u{1}"` is `Err(Key)`; `"ctrl++ "` and `"ctrl + +"` are `ctrl('+')`; `"ctrl+"` stays `NoKey`.
  - **Public API:** behavior only (parsing)

- [ ] **PG2: `Size` animates below zero, against the contract of `Lerp` and `Animatable`.**
  - **Where and what:** src/primitives/geometry/size.rs floors nothing; `Border`, `Shadow`, `Material` and `Lens` coerce with `domain::raised_to` (src/primitives/math/domain/mod.rs, keeps NaN) under the same contracts (lerp.rs, animatable.rs).
  - **Target:** in size.rs, the blended arm of `Lerp for Size` returns each axis through `domain::raised_to(f32::lerp(..), 0.0)`; the exact ends stay exact. `Animatable for Size` overrides `fn from_motion(motion: Self) -> Self` with both axes raised to 0. `sub`, `add`, `scale` stay signed, as velocity needs. INF and NaN pass through. Tests: `(100, 50)` to `(0, 100)` at t = 1.1 gives w = max(0, 100 - 110) = 0 and h = 50 + 55 = 105 within f32 rounding; `from_motion((-10, 5)) == (0, 5)`; an INF axis stays INF.
  - **Public API:** behavior only (an overshooting `Size` stops at 0)

- [ ] **PC-6: `Animatable for Option<Material>` settles by one distance for blur and lanes.**
  - **Where and what:** src/primitives/paint/material/mod.rs:392 lacks `settle_distance_squared`, which its siblings with px fields override. The impl has no caller today; it stays ("No caller is no reason to remove").
  - **Target:** `fn settle_distance_squared(&self) -> f32`: `None` is 0; `Some` is `(backdrop_blur / PX_SETTLE_EPS)²` plus the sum of `(lane / EPS)²`, as the derive spells `settle_eps`. Extend `a_material_springs_its_blur_and_lanes`: a step of `PX_SETTLE_EPS` in the blur alone gives exactly 1.0.
  - **Public API:** behavior only (when a material's spring settles)

- [ ] **PG5: `file::lane_length` is a second spelling of `file::length`.**
  - **Where and what:** src/primitives/file/mod.rs:112-116; `MAX_FILE_LENGTH` 8192 is under the lane bound 65504, so its second rule never fires; `length`'s own doc (:83) says it serves a length lane. One user: src/primitives/paint/material/mod.rs:121.
  - **Target:** delete `lane_length`; the material field reads `deserialize_with = "crate::primitives::file::length"`. The `LANE` rule stays for `optional_lane_factor`. No new test; `theme_file_values` covers the field.

- [ ] **PC-11: a ramp's zero-width guard is unreachable.**
  - **Where and what:** src/primitives/brush/gradient/color_ramp.rs:160: offsets are bytes over 255, so two that differ are at least 1/255 apart, above `EPS`, and the loop leaves `lower < t <= upper`.
  - **Target:** delete the branch, add `debug_assert!(lower_offset < t)`, and drop the `domain` import if it is unused. Present ramp tests hold the values.

- [ ] **PC-10: the `-0.0` stop test compares a value with itself.**
  - **Where and what:** src/primitives/brush/tests.rs:62-65: both sides build the same ramp.
  - **Target:** one side `[Stop::new(-0.0, BLACK), Stop::new(1.0, WHITE)]`, the other `[Stop::new(0.0, BLACK), Stop::new(1.0, WHITE)]`; assert equal value and equal hash.

- [ ] **AP4, PC-8: exported functions that panic without a `# Panics` section.**
  - **Where and what:** a text scan of public functions for `#[track_caller]` or an assert with no `# Panics` confirms every listed site and adds the `Configurator` methods.
  - **Target:** a `# Panics` section, naming the kind, on `Image::blank`, `RgbaF32::hex`, `Track::fixed`, `Track::fill`, `ColorRamp::new`, `Gradient::new` and its seven kinds ("As [`ColorRamp::new`]"), `DockPath::first`, `DockPath::second`, `Harness::on_input`, `Ui::intern`. On the `Configurator` type, one line for all its setters (src/widget_core/configurator.rs): "Each setter panics as the [`Configure`] method of its name does." `#[track_caller]` on `Image::blank`, `DockPath::{first, second, child}` and `Harness::on_input`; `Image::blank` turns its `unwrap_or_else(|e| panic!(..))` closure into a `match`, as a closure reports its own line.

- [ ] **PC-9: `Image::magnified` multiplies its size unchecked.**
  - **Where and what:** src/primitives/paint/image/mod.rs: `Self::blank(self.size * factor)` wraps in release: 3 x 1_431_655_766 = 4_294_967_298, which is 2 in `u32`. Tiny, but one line in a file AP4 edits.
  - **Target:** `self.size.checked_mul(UVec2::splat(factor))`, panicking with `ImageDataError::LengthOverflow`'s message; `# Panics` says so. Test: a 3 x 1 image at that factor panics.
  - **Public API:** behavior only
  - **Needs:** AP4/PC-8

- [ ] **AP5: per-frame calls whose documented panic points inside palantir.**
  - **Where and what:** the reverse scan (a `# Panics` section, no `#[track_caller]`) gives the list below, with `Ui::text` (src/ui/mod.rs:924) and `Ui::intern`.
  - **Target:** `#[track_caller]` on each and on the private functions between it and the assert: `ImageHandle::update`; `Mesh::append` with `checked_vertex_idx` and `checked_rebased_idx`; `RadioOption::{show, show_with, record}`; `Widget::grid_tracks` with `Node::set_mode` (src/scene/node/mod.rs:279); `TabMove::apply`; `Image::{row_mut, repeat_row}`, whose `debug_assert` becomes `assert`, as release already panics one line later with a worse message; `Ui::{text, intern}` with `TextStore::{text, intern, intern_input, record, assert_cur}` (src/shape/record_store/text_store.rs). Cold calls (host builders, `scale_text`, `with_max_depth`) stay. Test: extend the existing caller-location test, if there is one, with `Ui::text`; add no new fixture.
  - **Needs:** AP4/PC-8 (same items)

- [ ] **AP6: `TextRun` has no constructor, so each probe spells out three defaults.**
  - **Where and what:** src/text/run.rs:19-36, five public fields; both app call sites (darkroom/src/gui/widgets/support.rs:76, pane_header.rs:528) write `SingleLine`, `LEFT`, `None`.
  - **Target:** the public fields stay, and `impl<'a> TextRun<'a>` gains
    (Declared in the proposal.)
    The two call sites use `new`. Test: `new` probes to the size the five-field literal does.
  - **Public API:** four functions added
  - **Decided:** approved.

- [ ] **AP7: no `Rect` from a center, so the box around a point is written by hand in six places.**
  - **Where and what:** color_field/mod.rs:166, spinner/mod.rs:109, showcase strokes.rs:262, deck.rs:640, motion.rs:486, darkroom support.rs:89 (`around`). There is also the private `Rect::square_about(center, half)` (rect/mod.rs:197, used by `spun_cover` and damage/tests/shapes.rs:363), which would become a second route.
  - **Target:** `pub const fn from_center_size(center: Vec2, size: Size) -> Self` in rect/mod.rs, egui's name for it (`Rect::from_center_size`), its min at `center - size / 2`. Delete `square_about`; its users pass `Size::new(2.0 * r, 2.0 * r)`, whose half is `r` exactly. All sites above call it, and darkroom deletes `around`. Test: center (10, 20), size 4 x 6 gives min (8, 17) and size (4, 6).
  - **Public API:** one function added
  - **Decided:** approved.

## Batch 13: the theme's promises

Files: `src/theme/`, `src/scene/tree/`, `src/renderer/frontend/encoder/`, `src/widget_core/press_list.rs`

TH-10 first. TH-2 and TH-3 are one change. TH-9 last: it takes in the test rows of the others.

- [ ] **TH-10, DU11: `ThemeWalk`'s empty bodies are written out three times.**
  - **Where and what:** src/theme/mod.rs:244-376; `each_press` and `each_material` already have empty defaults. The compile-time guarantee comes from requiring an `impl` at all, and the derive (palantir-derive/src/theme_walk.rs) writes all five methods.
  - **Target:** empty `#[inline]` default bodies for `each_text`, `each_text_mut` and `zip_text_mut` on the crate-private trait; `no_theme_walk!` expands to `$(impl ThemeWalk for $ty {})*`; the impls of `Option<Material>` and `Option<PressEffect>` keep their one method. `TextStyle` and `TextStyleOverrides` are the only hand-written impls that hold text, and tests cover both.
  - **Needs:** land before TH-2, which adds a type to the macro's list

- [ ] **TH-2, TH-6: the one-color focus ring is invisible on an accent fill, and takes `accent` instead of the palette's focus color.**
  - **Where and what:** src/theme/focus_ring.rs `color: p.accent`; the ring lies inside the node's rect (`Ui::open_node`, src/ui/mod.rs:988; src/renderer/frontend/encoder/plane_ctx.rs:625-637), so on `ButtonTheme::accent` and over the segmented pill (src/theme/segmented.rs, a clear segment over `p.accent`) it is 1:1. `on_accent` on `accent` is 15.80 dark and 4.68 light, so a band of it always shows there. `Palette::border_focused` is documented as the ring's color and is the one the floors test holds; both stock palettes set the two equal, so TH-6 shows only in a palette that parts them, as the visual rig's does.
  - **Target:** two bands, as WCAG technique C40 (https://www.w3.org/WAI/WCAG22/Techniques/css/C40) and WinUI's focus visual, an outer border and an inner one 1 px thick by default (https://learn.microsoft.com/uwp/api/windows.ui.xaml.frameworkelement.focusvisualsecondarythickness).
    (Declared in the proposal.)
    The inner band is the hairline, not C40's 2 px: a segment's vertical padding is 2 px, and two 2 px bands would run 2 px into its label's line box. So it meets WCAG 1.4.11 and 2.4.7, and does not claim C40's any-background guarantee, which also asks 9:1 between the bands, where light has 4.68. `Border` joins `no_theme_walk!`. `NodeChrome::ring` (src/scene/tree/mod.rs:109) and `Tree::focus_ring` become one `Copy` pair, outer and inner; `RecordStore::lower_chrome` hashes both, so damage follows a change of either. The encoder draws two closed borders, the second at the rect inset by `width`, its corners through `Corners::inner`. No allocation. Refused: a ring color per widget slot. Tests: `the_focus_ring_shows_only_for_keyboard_focus` also reads the inner band; a palette with `border_focused` and `accent` apart gives `focus_ring.color == p.border_focused`; in floors.rs, on each of `window_bg`, `surround`, `element_mid` and `accent`, the better of the two bands holds 3:1. The showcase's `Appearance::ring` takes `border_focused` and the inner band.
  - **Public API:** field `FocusRingTheme::inner`; the stock ring gains a band
  - **Decided:** 2 px and a 1 px inner band. Refused: 2 px each, as C40 asks, which runs into a segment's label and still misses C40's 9:1 in light; the ring color alone (TH-6), which leaves the bug.
  - **Needs:** TH-3 in the same change; both redraw the ring's goldens

- [ ] **TH-3: a child that fills its node paints over the node's focus ring.**
  - **Where and what:** plane_ctx.rs draws the ring with the node's own chrome, before the clip and the children. src/widgets/toggle_row/mod.rs: the row has no padding and its box is a child with an opaque chrome, so a checkbox with no label covers its own ring but for corner slivers. Only the encoder, `lower_chrome` and `ChromeRow::is_invisible` read the flag; damage reads the row's hash and the node's rect, which do not depend on the draw order, and a damaged child redraws its ancestors' rows, the ring included.
  - **Target:** in `encode_node`, draw the ring last: after the children, after `pop_transform` and `pop_clip`, with the geometry it has today. CSS 2.1 Appendix E draws outlines above the content likewise. Test in encoder tests: a focused checkbox with no label records the ring's draw after the box's; one golden of it.
  - **Public API:** behavior only (the ring lies over content that reaches a node's edge)
  - **Needs:** TH-2

- [ ] **TH-1: the picked row's accent label reads under 4.5:1 in the light menu, hovered and through the frost.**
  - **Where and what:** recomputed for `LIGHT.accent` #a66509: 4.680 on `element`, 3.740 on `element_mid` (hovered), 3.785 at rest over the frost at the darkest composite the muted ink's floor allows (Y 0.7991). Dark: 8.226. #945a08 does clear 4.505 on `element_mid` and 5.637 against white, but its Y 0.1363 is still over `text_muted`'s 0.1357, so the frost bound would still have to change. A darker accent also leaves any app accent that holds only the 3:1 graphic floor under 4.5:1: the showcase's `holds_floors` (palantir-showcase/src/appearance.rs:143) asks 3:1 on `element_mid`, and binding the frost to such an ink refuses it, which drops the frost in `from_parts` and panics in `dress_floats`.
  - **Target:** `MenuItemTheme::from_parts` (src/theme/menu/menu_item.rs:65) paints the pick in the row's ordinary ink: `selected: unselected.clone()`. The pick is already marked by the gutter tick (src/widgets/menu/menu_item.rs, `ticked = self.checked || self.selection == Selected`), as Fluent's list option does: its `selected` style is empty and its check icon turns visible (https://github.com/microsoft/fluentui/blob/master/packages/react-components/react-combobox/library/src/components/Option/useOptionStyles.styles.ts). `text_muted` is then the dimmest ink a menu paints, so `shortcut_ink`, the `dress_floats` promise and the palette's doc are all true as written, for every palette. The `selected` slot stays for an app that wants a colored pick. Doc: "The pick keeps the row's looks; its tick marks it." Test: in floors.rs, for both schemes, each live state's `selected` ink over `TextStyle::from_parts` reads at least 4.5:1 on that state's ground (`element` at rest, `element_mid` hovered and pressed). The tests that read the picked look hold: src/widgets/menu/tests/theming.rs:481 sets both inks itself, and darkroom/src/gui/theme/tests.rs:164 reads font sizes.
  - **Public API:** behavior only (the stock look of a picked row)
  - **Decided:** the row's ordinary ink, marked by its tick. Refused: a darker light accent, which moves every accent and leaves an app's own to its luck; the promise reworded, which leaves the label hard to read.

- [ ] **TH-4: the dark drag value's range fill takes its figures to 2.28:1.**
  - **Where and what:** recomputed for 89/255 of the accent under `text`: dark 2.284 on `element_mid`, 2.192 on `element_strong` (the hovered and pressed fill, src/theme/button.rs); light 6.031 and 5.510. The fill is drawn under the figures (src/widgets/drag_value/mod.rs, `record_range_fill`). `selection_wash` (src/theme/text_edit.rs) solves the same problem with a search, 27/255 on `element_mid` alone.
  - **Target:** src/theme/palette.rs: `pub(crate) fn accent_wash(&self, grounds: &[RgbaF32], most: u8) -> RgbaF32`, the accent at the largest alpha in 255ths up to `most` at which `text` holds 4.5:1 on every ground, 0 where none does; it is `selection_wash`'s search over several grounds. `selection_wash` becomes `p.accent_wash(&[p.element_mid], 61)`, still 27 dark and 61 light. The range fill becomes `p.accent_wash(&[p.element_mid, p.element_strong], 89)`: 20/255 dark, where text reads 5.134 and 4.529 and the fill stands 1.57:1 off the bare chip; 89 light, unchanged. The disabled fill stays. Tests: floors pairs "text on the range fill" on both grounds; the alphas are exactly 20 and 89.
  - **Public API:** behavior only (a stock color)
  - **Decided:** the wash. Refused: keeping 89/255, at 2.28:1; a thin bar under the figures, a new look in light too. Look at a shot before it lands. darkroom's own chip has the same fault (0.3 of the accent, 2.54 on `element_mid`, darkroom/src/gui/theme/const_editor_theme.rs:38), which its own issue log holds.

- [ ] **TH-5: the stock float shadow is twice as soft as the Fluent shadow it cites.**
  - **Where and what:** src/theme/metrics.rs:251-256 has `blur: 16.0`, and the field is a Gaussian σ, "half CSS's `blur-radius`". Read at the source: Fluent's `shadow16` is `0 0 2px ambient, 0 8px 16px key` (https://github.com/microsoft/fluentui/blob/master/packages/tokens/src/utils/shadows.ts), so its key layer is σ 8.
  - **Target:** `blur: 8.0`, with the comment "Fluent's `shadow16` key layer, 8 px down and 16 px of CSS blur, which is σ 8". No new test; the float goldens change.
  - **Public API:** behavior only (the stock float look)
  - **Decided:** σ 8, as its comment promises. Refused: keeping 16 under a reworded comment, a blur that matches no step of the system it is taken from. Compare a shot before it lands.

- [ ] **TH-11: `Theme::from_parts` drops a malformed `float_material` in silence.**
  - **Where and what:** `.try_dress(..).ok()` in src/theme/menu/mod.rs:74, popup.rs:48, tooltip.rs:74, modal.rs:66 and color_picker.rs:181 is there for an ink the material cannot hold, and also swallows `InkBound::FillNotTranslucent`, so a `fill_alpha` of 1.5 or NaN gives opaque floats. `FloatMaterial::validate` (src/theme/metrics.rs) checks the material alone. `domain::fraction` clamps, so it is not the check.
  - **Target:** `FloatMaterial::validate` also does `assert!(domain::is_fraction(self.fill_alpha), ..)` with the fraction rule's text; `Theme::from_parts` opens with `if let Some(float) = &m.float_material { float.validate(); }`; its `# Panics` adds "or when `m`'s float material does not hold its kinds". 1.0 stays valid there, as the field's doc gives it a meaning. Tests: 1.5 and NaN panic; 1.0 leaves all five floats without a material.
  - **Public API:** behavior only (a documented panic)

- [ ] **TH-7: a press effect's times can load from a file and overflow on the first release.**
  - **Where and what:** src/widget_core/press_list.rs:34-37 adds three `Duration`s with `+`, which panics on overflow; `seconds` accepts any representable value, so `enter: 1e19, exit: 1e19` loads. The tooltip's and spinner's times are read with saturating math.
  - **Target:** only the sum changes: `released.max(self.pressed_at.saturating_add(effect.enter)).saturating_add(effect.exit)`. Every duration is then valid, from a file or from code, and a press that would end past the clock's range does not end; the list already holds at most `MAX_PRESSES`. Refused: a `MAX_FILE_DURATION`, a new limit that would guard files alone. Test in press_list.rs: `enter` and `exit` of `Duration::MAX`, released, `ends_at` is `Some(Duration::MAX)`.

- [ ] **TH-8: a spinner period of zero is valid in code and refused in a file.**
  - **Where and what:** src/theme/spinner.rs:29 documents "A zero period holds the arc still"; `duration_codec::period` refuses it, so a theme an app saves fails its own load, against AGENTS.md's "checked on load by the same predicates as a call site".
  - **Target:** `period` takes `duration_codec::seconds`; delete the `period` module. In src/theme/tests/tooltip.rs `durations_read_back_exactly_and_a_period_refuses_zero` drops its refusals and round-trips a period of zero. The `0.0` of `theme_file_values`' sweep then renders a still spinner.
  - **Public API:** behavior only (one more file loads)

- [ ] **TH-9: the contrast test keeps its own list of pairs, so a new recipe escapes it.**
  - **Where and what:** src/theme/tests/floors.rs:35-127 is written by hand from palette fields and missed TH-1, TH-2 and TH-4.
  - **Target:** build the text pairs from `Theme::from_parts(p, &Metrics { float_material: None, ..Metrics::DEFAULT })`: for each `StatefulLook` slot with its ground (buttons and chips on `window_bg`, menu rows on `element`, tabs and bar titles on `surround`, segments on the track, the checked one on the pill), each live state's ink, resolved over the theme's text, against its fill composited on that ground, at 4.5. A shared list of slots and grounds, destructured from `Theme` so a new slot fails to compile. The hand list stays for graphics, rungs, washes and the ring. `a_palette_under_a_floor_fails_on_that_pair` stays, its expected names updated.
  - **Needs:** TH-1, TH-2, TH-4 first, whose own test rows it absorbs

- [ ] **WR-5, WR-6, WR-7: The chip, the checkerboard and the area markers are placed by last frame's size; the chip also ignores its corners, and the checker draws an unbounded number of shapes.**
  - **Where and what:** all three traced. Refused: one texture a `Ui` keyed by its two colors, which a second style of the same frame refills, so both show the last colors, and whose repeat count needs the size at record time. One color over the checker is enough: source-over is associative and every blend is linear (`RgbaF32` doc), so veil over (color over checker) = (veil over color) over checker. A drop shadow is clipped inside its box (shadow.wgsl, CSS Backgrounds 3), so a translucent chip does not show it.
  - **Target:**
    - Tile by size. `ImagePlacement` (src/primitives/paint/image/image_placement.rs) gets `TileOf { size: Vec2 }`: one repeat covers `size` logical px from the rect's top left, as CSS `background-size` with `background-repeat`. `resolve`: `FitRect { rect: base, uv_min: ZERO, uv_size: base.size / size }`. `ImagePaint` gets `pub(crate) const fn tile_of(self, size: Vec2) -> Self`, each axis positive. The record hash, `has_nan` and the encoder's `TILED` flag take the variant. The rect is known at encode, so no size is read from last frame.
    - Checkerboard (src/widgets/checkerboard.rs): `Chip`, `paint_chip` and `paint` go; `pub(crate) fn paint(&self, ui: &mut Ui, shape: RectShape)` draws `shape` filled `light`, then `shape` with `ImagePaint::new(mask).tile_of(Vec2::splat(2.0 * cell)).min_filter(Nearest).mag_filter(Nearest).tint(dark)`. `mask` is one constant 2 x 2 image a `Ui`: white, transparent / transparent, white (dark at the top left, as today), held by `ui.with_singleton::<ColorSurface<()>, _>`, which also writes it again after a device loss. Two shapes at any size.
    - Color: `pub(crate) const fn over(self, under: Self) -> Self` on `RgbaF32`: `a = 1 - (1 - s.a)(1 - u.a)` (exactly 1 over an opaque color, where `s.a + u.a (1 - s.a)` may round under it), each channel `(s.c s.a + u.c u.a (1 - s.a)) / a`, `TRANSPARENT` at a = 0.
    - Chip (color_swatch/mod.rs): `color = if disabled { theme.disabled_veil.over(color) } else { color }`; the node records with no chrome; its body is `checker.paint(ui, Shape::rect().corners(c))` when the folded `color.a < 1`, then `Shape::rect().corners(c)` painted with `look.chrome.paint.clone().with_fill(color)`, `c = look.chrome.corners`. Fill reaches under the border in one draw, and the border stays clear of the veil. No `.at(..)`, no `layout_rect`.
    - Areas (value_area.rs): the node becomes a ZStack. In order: `underlay(ui, theme)` (its `size` goes), the image, the handle's nodes, the veil shape when disabled. `AreaValue::marker` becomes `fn handle_at(&self) -> HandleAt` and `fn handle(ui: &mut Ui, theme: &ColorPickerTheme)`, with `enum HandleAt { Across(f32), Point(Vec2) }` (`pub(crate)`, fractions from the top left). `ValueArea::show` places it with `Sizing::split`, as ProgressBar and the segment pill do. `Across(x)`: an hstack FILL x FILL of [spacer, leaf Fixed 0 x FILL, spacer], 4 nodes. `Point(p)`: a vstack of [spacer, hstack FILL x Fixed 0 of [spacer, leaf 0 x 0, spacer], spacer], 7 nodes. Ids are `id.with(..)`.
    - Handles draw around their leaf: the strip `Shape::line(Vec2::ZERO, Vec2::Y).fit(Fit::Fill)` with the two strokes of today (a zero-wide axis centers), the field `Shape::circle().at(Rect::new(-r, -r, 2r, 2r))` with its two rings. A shape outside a zero-size owner still paints: rows are culled by their own screen rect.
    - `size` in `ValueArea::show` stays for the texture's resolution alone.
    - Refused: asking for a relayout on the first record, which leaves the resize wrong; capping the count of squares, which still draws hundreds.
    - Tests: opaque chip 1 shape, translucent 3 at 24 px and at 8192 px; the state test reads the border off the chip's last shape, one shape disabled too, its fill `veil.over(color)`; a look with corners 6 gives every shape corners 6 and no rect of its own; `over`: half white over opaque black = (0.5, 0.5, 0.5, 1), half white over half black = (2/3, 2/3, 2/3, 0.75), transparent over c = c; `TileOf` of 12 in a 162 x 14 rect resolves to uv size (13.5, 7/6); a hue strip at 0.9 in a 162 px FILL bar has its handle at x = 145.8 on its first frame, and at 270 on the frame the bar becomes 300; `value_area::check` keeps "enabled + 1" for the veil.
    - Goldens of the alpha bar and of translucent swatches may move: the pattern now starts at the box's edge, under the border.
  - **Public API:** none (behavior only: rounded chips, no frame of lag)
  - **Needs:** before WR-8's rows for `chip_size: 8192`

## Batch 14: one structure once

Files: `src/common/`, `src/gpu/`, `src/shape/`, `src/scene/node/`, `src/widget_core/`, `palantir-derive/`

- [ ] **DU2: The map-plus-slab of a pool tenant is written three times.**
  - **Where and what:** raster_atlas/mod.rs, cutout_placements/mod.rs and backdrops/mod.rs each keep `FxHashMap<K, SlabKey>` beside a `GenSlab` whose entry repeats `K`, with the same eviction drain and about ten `expect`s for one invariant. A lookup stays one hash and one index, so the glyph path does the same work. It is worth it: the invariant gets one owner.
  - **Target:** src/common/keyed_slab.rs:
    (Declared in the proposal.)
    `RasterAtlas<K>` holds `KeyedSlab<K, AtlasSlot>` (its `RasterEntry` and `Slab` go; `retire_unplaced` becomes a free fn over the slab, borrowed apart from the wheel); `CutoutPlacements` holds `KeyedSlab<CutoutKey, PlacedTable>` with `key` gone from the entry; `Backdrops` holds `KeyedSlab<ResultKey, Kept>`, whose `file` is `get_mut` else `insert`, as `RasterAtlas::insert_unplaced` is an `insert`: neither's value names its slot. `retain`'s closure releases the pool's item before it answers false, as today. Trap: `remove_slot_if` must compare the handle, not only the slot, as a slot is reused before the drain.
    - Test once: a value replaced in its slot is left alone by an eviction that names the old one; a removed key's slot is taken by the next insert, and the old key finds nothing. The owners' eviction tests stay; tests that read `cache` use `contains`/`len`.
  - **Needs:** M3

- [ ] **DU7: The color-only pass descriptor is spelled out in six places.**
  - **Where and what:** blit_pipeline/mod.rs:76, staging_target.rs:65, backdrop_blur/mod.rs:1034, cutout_tables/mod.rs:165, move_draw.rs:211 and `begin_load_pass` (wgpu_backend/mod.rs:1329), which sits last in `gpu`'s order. They differ in label, view and load op. The main pass (:974) takes timestamp writes and stays.
  - **Target:** src/gpu/resource/color_pass.rs, before every caller in the order (`texel` is geometry, so not there): `/// Begin a pass over `view` alone that stores what it draws.` `pub(crate) fn begin<'e>(encoder: &'e mut wgpu::CommandEncoder, label: &str, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'e>`, called `color_pass::begin`. Delete `begin_load_pass`; the test clear in test_gpu.rs:101 and the passes without timestamps in tests take it too. The blit's comment on why it clears stays at its call. No new test.

- [ ] **SH-4: `CurvePath` keeps an authored form only its lowering reads, with a second test for "no length".**
  - **Where and what:** `record_curve` (src/shape/record_store/mod.rs:209) is the one reader, of `bezier()` and `point().is_some()`; `BezierGeometry::place` repeats the four-point test on the mapped points. No test names `CurvePath`. `vec2::approx_eq` is already const.
  - **Target:** `pub struct CurveShape { pub(crate) bezier: CubicBezier, pub(crate) placement: PointPlacement }`; delete `CurvePath`. In src/primitives/geometry/cubic_bezier/mod.rs: `pub(crate) const fn of_line(a: Vec2, b: Vec2) -> Self` (per axis `third = (b - a) / 3.0`, `a + third`, `b - third`), `pub(crate) const fn of_quadratic(q: QuadraticBezier) -> Self` (the `2.0 / 3.0` formula per axis; `From` calls it), `pub(crate) const fn is_point(self) -> bool`. `record_curve` tests `bezier.is_point()`, and `place` tests the mapped cubic by it: two calls stay, as a fit can shrink a curve to a point. The three constructors stay `const fn` and validate the authored points first. Same operations in the same order, so no bit moves; `curves_lower_to_a_cubic_and_its_tight_bbox` holds it. Add to it `is_point`: true for four points within EPS, false with one pull 2·EPS off.

- [ ] **CM-2: The derived `Soa::insert` has no caller that ships, and it is unsafe code.**
  - **Where and what:** read every `.insert(` receiver in shipped code; none is a Soa type (mesh, effect, quad and image draw rows, `NodeRecord`).
  - **Target:** delete `insert` from palantir-derive/src/soa.rs:207-229 and its name in the SAFETY comments. Tests: src/renderer/render_buffer/mesh_draw_row.rs pushes `row(2)` then `row(3)` where it inserted; its growth test does 500 pushes, a clone (500), an extend by rows 2000..2500 (1000), a push on the clone (501), and compares the first 500 of both; `an_insert_past_the_last_row_is_refused` goes. src/gpu/pipeline/quad_pipeline/cutout_plan/tests.rs:350 builds the first shadow's stream, pushes `fill()`, extends with the other two shadows.

- [ ] **SC-5: `default_id` is split over two functions that each test the id.**
  - **Where and what:** src/widget_core/configurator.rs:51,296; `Widget::fill_id` (widget/mod.rs:451) has that one caller. `has_auto_id` is also read at radio_group/mod.rs:397, so it stays.
  - **Target:** delete `fill_id`; `pub const fn default_id(&mut self, id: WidgetId) -> &mut Self { if self.has_auto_id() { self.id(id); } self }`, with the parameter type it has today.
  - **Public API:** none (same signature and behavior)

- [ ] **SC-6: `at_most` repeats `Size::min`.**
  - **Where and what:** src/scene/node/mod.rs:371, one use at :153. The only difference could be a NaN, and `check_min_size` asserts `is_length` first. `Size::min` is `const` (primitives/geometry/size.rs:87).
  - **Target:** `Some(max) => value.min(max)` at :153; delete `at_most`. `themed_bounds_yield_to_authored_ones` (node/tests.rs:212) covers it unchanged.

## Batch 15: tests and lints

Files: `clippy.toml`, `src/golden/`, `src/common/sync.rs`, `src/widgets/tests/`, the test files named, `ps/tests/`

SW3 waits for M11. CM-4 asks for one `UPDATE_GOLDEN=1` run after it.

- [ ] **SW3: 59 of the visual suite's 116 tests need no golden, and no gate or CI lane runs them.**
  - **Where and what:** counted again by script: 116 tests, 56 golden fixtures and the golden-name check, 59 others. Neither `gate-test` nor ci.yml names `visual`. AGENTS.md:236 gives the reason, "Goldens are local to an adapter", which does not cover the 59, the damage oracle among them.
  - **Target:** `#[ignore = "its golden is local to an adapter: cargo visual"]` on the 56 golden tests and the golden-name check; `--test visual` in `gate-test`; the `visual` alias ends in `-- --include-ignored`, after which a filter still works. `an_offscreen_frame_records_its_window_commands` reads no pixel and moves to src/host/offscreen/tests/mod.rs. AGENTS.md:236 says which half the gate runs. A test that M11 shows failing on a software adapter joins the ignored.
  - **Decided:** the gate takes them on where M11 shows that they fit in 30 s: the suite holds the only check that a partial repaint equals a full one, pixel for pixel.
  - **Needs:** M11; SW8, so what the gate gains is a sound oracle

- [ ] **SW11: the visual suite repeats small helpers.**
  - **Where and what:** the 2 x 2 image stands three times in ps/tests/visual/fixtures/turn.rs; the tolerance block in shadow.rs:498, :901 and in shapes.rs:509-519; `settled_frame(0, ..)` is `frame(..)`; `size(X)` after `new(X)` changes nothing, also at ps/tests/visual/main.rs:64.
  - **Target:** `fn four_colors(h: &VisualRig) -> ImageHandle` in turn.rs. In goldens.rs `#[track_caller] pub(crate) fn assert_within(name: &str, actual: &Image, expected: &Image, levels: u8)`: `assert_same` when the largest channel difference is over `levels`, which always fails then and writes the diff; each of the three sites passes the bound it asserts today, and `channel_deltas` moves to goldens.rs as its private helper. Drop the no-op `size` calls; `frame` for `settled_frame(0, ..)`.

- [ ] **CM-3: The float bans miss glam's `sin`, `cos`, `sin_cos` and `to_scale_angle_translation`, and the lock bans `RwLock::try_*`.**
  - **Where and what:** glam 0.34.3 `f32/vec2.rs:819,826,833` call `math::{cos,sin,sin_cos}`, and `f32/affine2.rs:263` calls `math::atan2`. No caller in `src` today.
  - **Target:** clippy.toml `disallowed-methods` adds `glam::Vec2::sin`, `glam::Vec2::cos`, `glam::Vec2::sin_cos`, `glam::Affine2::to_scale_angle_translation` with the reason text of the entries beside them, and `std::sync::RwLock::try_read`, `std::sync::RwLock::try_write` with that of `RwLock::read`.

- [ ] **CM-4: One adapter record covers a whole golden folder, but an update rewrites it for the goldens it touched alone.**
  - **Where and what:** src/golden/mod.rs:270-303. Users: ps/tests/visual/{goldens.rs:20,golden_name.rs:117} only; the goldens are gitignored.
  - **Target:** a record per golden, `golden/<name>.adapter`, written by a plain `fs::write` beside the image. `fn check_adapter(&self, name: &str, on_mismatch: OnMismatch)`: with an adapter set, a golden that exists with a record that is missing or differs panics under `Fail`, naming the stored adapter or that none is stored, and under `Rewrite` writes the record; a new golden writes both. Delete `ADAPTER_FILE`, the staging in `write_sidecar` and the race half of its test, as one file has one writer. `orphans` also lists an `.adapter` no golden claims. Test `goldens_record_and_hold_their_adapter`: write `a` and `b` on "GPU A"; on "GPU B" rewrite `a` alone; `a` then passes on B, and `b` still panics with `written on adapter "GPU A"`.
  - **Public API:** behavior only: `Goldens::with_adapter` holds each golden to its own adapter (its doc says so)
  - **Needs:** one `UPDATE_GOLDEN=1` run of the visual suite after it lands

- [ ] **CM-6: The poisoned-lock test claims every call and checks one.**
  - **Where and what:** src/common/sync.rs:59-93; `panic_probe::{caught, assert_panics_with}` already do what its `panic_message` does.
  - **Target:** drop `panic_message`. The wait case needs no sleep: the main thread holds the guard; a `common::thread::spawn` thread runs `panic_probe::caught(|| { let _held = lock; wake.notify_all(); panic!() })`, which can take the lock only once the main thread's wait has released it; the main thread asserts `assert_panics_with(POISONED, || drop(wake.wait_timeout_while_unpoisoned(guard, Duration::from_secs(30), |_| true)))`, then that `lock_unpoisoned` panics with `POISONED` too.

- [ ] **CM-7: The `ThemeWalk` derive test leaves out two of its five walks.**
  - **Where and what:** palantir-derive/src/theme_walk.rs:91.
  - **Target:** add `"each_press ("` and `"each_material ("` to its list.

- [ ] **SC-4: The setter tests leave out four settings, and the node bit-packing table three.**
  - **Where and what:** src/widget_core/widget/tests.rs:72,136 never set `tab_stop`, `arrow_focus`, `tab_idx`, `input_scope` (getters widget/mod.rs:574-594, setters configure.rs:294-330). src/scene/node/tests.rs:11 packs flags but not `set_arrow_focus`, `set_key_filter`, `set_blocks_below` (scope bits 10-19, NOT_TAB_STOP 20, arrow 21-22, blocks 23).
  - **Target:** the setter test adds `.tab_stop(false).arrow_focus(Axis::Y).tab_idx(-3).input_scope(KeyFilter::TEXT_FIELD).disabled(true)`, sets the transform by `.transform(transform)`, not by `widget.node.transform =`, and takes `ClipMode::Rect` for the clip, so each differs from its default; it reads each back. The defaults test adds `tab_stop() == true`, `arrow_focus() == None`, `tab_idx() == 0`, `input_scope() == KeyFilter::NONE`. The node table gets three columns, read back by `arrow_focus()`, `key_filter()`, `blocks_below()`; the all-set row uses `Some(Axis::Y)`, `KeyFilter::ALL`, `true`, and every other row their defaults, so a bit that leaks into a neighbor shows.

- [ ] **DU3: Tests copy the sRGB transfer, the seeded generator and seven fixtures.**
  - **Where and what:** the seed changes, replayed: fill_item gives 1135 mixed cases (needs > 200) and no order mismatch in 4000; pruning keeps 73 of 400 (needs < 350).
  - **Target:**
    - `srgb_reference::decode` loses its clamp, and src/primitives/paint/material/tests.rs:472 clamps its argument to 0..=1. src/gpu/backdrop/tests/mod.rs:71-88 uses `srgb_reference`, the x255 and its clamp kept there. srgb_transfer/tests.rs:5 `reference` is `srgb_reference::decode(c) as f32`, and its threshold test uses `srgb_reference::encode(t) * 255.0`.
    - Hand-written generators become `SeededRng`: src/scene/seen_ids/tests/mod.rs:251 (same sequence), src/layout/fill_item/tests.rs:122 (seed 0x5DEE_CE66_D1CE), src/renderer/frontend/composer/tests/pruning.rs:531 (seed 0x2545_f491), and src/primitives/paint/image/tests.rs:326 (`next() as u32` for its bytes).
    - `ctrl_press`, `ctrl_shift_press` (text_edit/tests/mod.rs:105) replace the literals at word_nav.rs:120-128 and apply_key.rs:125.
    - `BackdropKey::fixture(i: u32)` (owner "backdrop", shape `i`) in backdrop_key.rs's test internals serves backdrop_captures/tests.rs:34, backdrops/tests.rs:34 and `BackdropRow::fixture` (backdrop_row.rs:110). damage/tests/backdrops.rs:95 keys by owner and stays.
    - `CutoutPlan::code_at(page, x, y, side)`, `#[cfg(test)]`, in cutout_plan/mod.rs's internals (:682) serves cutout_placements/tests.rs:21 and cutout_plan/tests.rs:66.
    - `pub(super) fn hue_gap` in src/primitives/color/tests.rs replaces okhsv/tests.rs:79 and color_coords/tests.rs:103.

- [ ] **DU4: Tests that repeat another test's case.**
  - **Where and what:** each pair read side by side.
  - **Target:** in src/widgets/scroll/tests/bars delete presence.rs:170 `both_axes_overflow_emits_two_thumbs` and gutter.rs:17 `vertical_overflow_reserves_bar_thickness_on_inner`, whose cases :192 and gutter.rs:100 hold. src/gpu/backdrop/tests/mod.rs:272,323 become one host and one table: `(max 0.1 -> white 0.14998779296875, black 0.1)`, `(min 0.3 -> 0.6, 0.2500244140625)`, `(neither -> 0.6, 0.1)`. src/widgets/text_edit/tests/theme.rs:12,124: one table over text font 22 at 2.0 and a field override of 24 at 3.0, `(22, 44)`, `(22, 44)`, `(24, 72)`. src/scene/tree/tests: delete `child_hash_does_not_affect_parent_hash` from node_hash.rs, and subtree_hash.rs:42 asserts `.node` equal and `.subtree` different.

- [ ] **DU5: Tests that cannot fail, or compare with a range.**
  - **Where and what:** the thumb's offset is rounded to whole pixels, half away from zero (scrollbars_def.rs `thumb`, `.fast_round()`), so they are whole numbers.
  - **Target:** (hand-derived):
    - src/widgets/scroll/tests/bars/geometry.rs:259: the thumbs' y is `[13.0, 25.0, 38.0, 50.0]` at height 50.
    - Delete the test at src/layout/tests/no_overlap.rs:239 with its `chrome_section` and the imports only it uses (`ContentHash`, `RgbaF32`, `Corners`, `Border`, `Chrome`, `Paint`, `Shadow`); its two grids are held to exact values at :68, :120 and :183.
    - Delete the tests mod of src/layout/counters.rs. src/damage/tests/transforms.rs:59: drop the inequality.
    - src/damage/tests/shapes.rs:150: region `== [Rect::new(0.0, 0.0, 50.0, 50.0)]`; :575 `== [snap_rect]`.
    - src/widgets/color_picker/tests.rs:236: `(r, g, b) == (30, 0, 255)`.
  - **Needs:** a value that fails on the first run is derived again, not pasted

- [ ] **DU6: The scroll-bar tests build one scene by hand in each file.**
  - **Where and what:** src/widgets/scroll/tests/bars/*.rs.
  - **Target:** `pub(super) fn boxed(ui: &mut Ui, scroll: Scroll<'_>, content: Size)` in bars/support.rs: a root vstack, `scroll` with id "scroll" at 200 x 200, one leaf of `content`.
  - **Needs:** DU4

- [ ] **WR-8: The theme-file sweep draws no segment, menu bar, translucent picker or disabled swatch.**
  - **Where and what:** theme_file_values.rs's scene; `disabled_veil` is drawn only for a disabled swatch or value area.
  - **Target:** the scene adds a second `RadioGroup` with `.look(RadioLook::Segment(None))`, `MenuBar::new().id_salt(..).show(ui, |bar| { bar.menu("File", |_| {}); })`, a `ColorPicker` with `.alpha(true)` over a color of alpha 0.5, and a `ColorSwatch` with `.disabled(true)`.
  - **Needs:** WR-6 first: `chip_size: 8192` draws about 930 000 squares today. Watch the test's time against the one second a test may take.

- [ ] **WR-9: Which constructors take the call site as their id is checked for a few widgets.**
  - **Where and what:** a macro that expands each constructor twice would prove nothing: an expression expanded twice has one `Location`.
  - **Target:** in src/widgets/tests/widget_core.rs, a table of one expression a row: take the recipe, `let IdRecipe::Scoped(ScopedRecipe::Auto(at)) = w.configure().widget.ident.recipe() else { panic!() }`, assert `at.file() == file!()`; without `#[track_caller]` it names the widget's own file. Rows: `Block`, `Button`, `Checkbox`, `ColorButton`, `ColorField`, `ColorPicker`, `ColorStrip::{hue,alpha}`, `ColorSwatch`, `ComboBox::{new,labeled}`, `DragValue`, `EditableLabel`, `Expander`, `GpuView`, `Grid`, `MenuItem`, `MenuSeparator`, `MenuBar`, `Modal`, `Panel::{hstack,vstack,stack,wrap_hstack,wrap_vstack,wrap_stack,zstack,canvas}`, `Popup`, `ProgressBar`, `RadioGroup`, `Scroll::{vertical,horizontal,both}`, `Separator::{horizontal,vertical,along}`, `Slider`, `Spinner`, `Splitter::{row,col,along}`, `Switch`, `TabStrip`, `TabbedView::{new,labeled}`, `Text`, `TextEdit::{new,buffered}`; `Menu::at` too if its recipe is `Auto`. Those that derive their id from an argument stay out: `DockView`, `PopupTrigger::on`, `Tooltip::on`, `Menu::{for_id,context,below}`. Delete color_button/tests.rs:292; `auto_id_redirects_to_call_site` keeps the `auto_id` case alone.

- [ ] **WO8: the tooltip and popup placement tests repeat their fixtures.**
  - **Where and what:** `popup_near_bottom_flips_upward`, `popup_flip_reaches_cascade_not_just_layout` and `popup_placement_is_stable_across_frames` build one scene, 120 × 200 at (20, 280) on 400 × 300. dismissal.rs imports `Layer` at :10 and :127. The hovered `Response` literal is in six places in tooltip/tests.rs, not seven; `record_at_secs` in three.
  - **Target:** one placement test asserting on one scene: layout rect (20, 80, 120, 200), cascade rect min (20, 80), the same rect after a hover and a frame. `fn hovered(id: WidgetId, rect: Rect) -> Response` for the six. Leave `record_at_secs`: its three scenes differ. Drop the inner import.
  - **Needs:** WO2 first, as it adds tests to the same file

## Batch 16: the showcase

Files: `palantir-showcase/`

- [ ] **SW2: `--shot --against DIR` into the same folder compares each picture with itself and overwrites the baseline.**
  - **Where and what:** `play` (ps/src/shot/mod.rs:277-291) writes `out/<name>.png`, then reads `against/<name>.png`; the default `out` is `target/shot`, and nothing compares the two folders.
  - **Target:** `ShotError::SameFolder(PathBuf)`, displayed as "the pictures would replace the ones they compare with in {path}; name another folder with --out". At the top of `play`, before the harness opens: `create_dir_all(out)`, then refuse when `against` canonicalizes to the same path as `out`; an `against` that does not exist is not the same folder. Test, in `a_shot_compares_with_an_earlier_run`: play with `out` and `against` both `first`: `SameFolder`, and `first/view.png` keeps its bytes.

- [ ] **SW4: closing a chip left of the selected one selects another layer.**
  - **Where and what:** ps/src/pages/tabs.rs:178-182 only clamps `picked`. Open [0,1,2,3], picked 1; close slot 0: [1,2,3], picked 1 is layer 2, though layer 1 is open. `TabbedView` handles it through `reindex::after_removal`, which is `pub(crate)`.
  - **Target:** `fn close_layer(&mut self, slot: usize)` on the page's `State`, beside `apply`: return if one is open; remove; `if slot < self.picked || self.picked == self.open.len() { self.picked -= 1; }`, the same answers as `after_removal`. Test from `[0,1,2,3]`: picked 1, close 0: slot 0, layer 1; picked 3, close 3: slot 2, layer 2; picked 1, close 2: slot 1, layer 1; picked 1, close 1: slot 1, layer 2; the last chip stays.

- [ ] **SW5: the Shapes meshes and the roomy menu keep the colors of the scheme that showed first.**
  - **Where and what:** `retained_mesh` (ps/src/pages/shapes.rs:92-105) builds once with `k.swatch.*` in the vertices; swatches differ per scheme. `roomy` (ps/src/pages/overlays.rs:322) clones the theme once. The Materials page builds a `MenuTheme` from `ui.theme().menu.clone()` every frame inside the strict-zero allocation gate, so that clone allocates nothing.
  - **Target:**
    - overlays.rs: `let roomy = roomy_menu_theme(ui);` each frame; `State::roomy` goes. No held `Rc<Theme>`.
    - shapes.rs: `#[derive(Debug, Default)] struct HeldMesh { of: Option<Swatches>, mesh: Mesh }`; `fn retained_mesh(ui: &mut Ui, k: Kit, key: &'static str, build: impl FnOnce(&mut Mesh))` rebuilds into a new `Mesh` when `held.of != Some(k.swatch)`, then draws. A settled frame allocates nothing.
    - Test: a harness draws `retained_mesh` with the dark kit, then the light, then the light: `build` ran 1, 2 and 2 times.

- [ ] **SW6: the cross on the Materials page turns about a point 8 px off its own center.**
  - **Where and what:** `DemoCell` pads its body by `CELL_PADDING` (8), so the canvas is 204 wide; both callers pass `Vec2::splat(CELL)`, 220 (ps/src/pages/materials.rs:207, :231). The cross centers on 110 while `Spin::about_owner` turns about 102. effects/mod.rs:249 and :279 subtract the padding.
  - **Target:** `const INNER: f32 = CELL - 2.0 * CELL_PADDING;`; pass `Vec2::splat(INNER)` at both sites; `LIVE_BOX = Rect::new(22.0, 52.0, 160.0, 100.0)`, centered in 204. The local golden `ShowcaseMaterialsPage` is written again.

- [ ] **SW1: `bench-perf.sh` and three documented commands cannot build the bench.**
  - **Where and what:** ps/Cargo.toml:31-34 requires the package's own `internals`, which no default turns on; the dev-dependency turns on `palantir/internals`, another feature. A search for `--bench palantir` finds exactly four commands without it: ps/benches/bench-perf.sh:91, ps/benches/AGENTS.md:50 and :92, ps/benches/profiling.md:114. Every alias passes it.
  - **Target:** script: `--features "internals${FEATURES:+,$FEATURES}"`, which its own echo already prints. The three documented commands gain `--features internals`.

- [ ] **SW10: wrong words on four showcase pages and docs.**
  - **Where and what:** all four opened. "Jabackdropse" (ps/src/pages/text_input.rs:357); `Widget::key_pressed` listed where the code calls `shortcut_pressed` (ps/src/pages/custom_widget.rs:67, :163, against :262-265); "zero-blur" and "σ = 0" over blur 2.0 (ps/src/pages/shadows.rs); the sentence of `card` on `page_body` (ps/src/shell.rs:607).
  - **Target:** "Japanese"; ``api!(Widget::shortcut_pressed as fn(&mut Widget, &mut Ui, Key) -> bool)`` at both sites, as the setter takes `impl Into<Shortcut>`; `sharp` drops at blur 0.0 with the caption "sharp — no blur"; move "The page, on the window's ground: its header, a rule, then the active page's body." to `card`.

## Batch 17: comments and documents

Files: comments, doc comments, `AGENTS.md`, `.notes/PERF.md`; no code but CI-10's two braces

- [ ] **SH-5, AP8, PC-7: eight public or design comments say what the code does not do.**
  - **Where and what:** each site opened. Eight comment edits of one kind.
  - **Target:**
    1. src/shape/triangle.rs: the list of paints adds `EffectPaint` (its `PaintedBy` impl is in effect_paint.rs).
    2. src/effect/effect_source.rs:20-24: delete the first of the two copies of the paragraph; :25-29 stays.
    3. src/effect/contract.rs:24-25: "It follows the app's text, so a parse error's position reads in the app's text; WGSL declarations hold in any order." (the code is `format!("{wgsl}\n{contract}")`).
    4. src/shape/paint/lowered_material/mod.rs:79-81: a theme transition clamps its phase to 0..1 (src/ui/theme_transition.rs:175), so name "an app's own blend or spring, which may carry a lane past its range".
    5. src/primitives/input/interaction/input_delta.rs:3: "returned by `Harness::on_input` and `OffscreenHost::on_input`"; no `Ui::on_input` exists.
    6. src/widgets/grid.rs:59: as `Panel::chrome`: "Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses that."
    7. src/theme/menu/mod.rs:39: "[`Self::padding`] carves the gutter to the rows"; the padding is the theme's, not the chrome's.
    8. src/widgets/AGENTS.md:3-4: the cited section is titled "Public API", not "Public API design".

- [ ] **PG6: four comments state contracts the code no longer has.**
  - **Where and what:** all four opened: `Rect::from_min_max` is total, `Rect::intersect` answers `None` on NaN, `Corners` refuses an authored radius past the lane and saturates a derived one.
  - **Target:** src/primitives/geometry/urect/mod.rs:43-44 "A rect from two corners, the max exclusive; an inverted pair is the empty rect at `min`."; urect/tests.rs:151 drops the comparison with the float rect; rect/tests.rs:86 "`intersect` and `intersects` read a NaN as no overlap."; corners/mod.rs:15-16 "a radius past the lane's range is refused, a derived one saturates at 65504".

- [ ] **AP3: `padding`, `margin` and `content_margin` document a wider kind than they accept.**
  - **Where and what:** src/widget_core/configure.rs:123, :137, :414, :428 and src/widgets/scroll/mod.rs:283 say "length" or "offset"; `Spacing` refuses past 65504. `domain::is_length_lane` and `is_lane` are exported.
  - **Target:** padding, default_padding, content_margin: "Unless every edge is a [length lane](crate::widget::domain::is_length_lane)."; margin, default_margin: "Unless every edge is a [lane](crate::widget::domain::is_lane)." Add 70000.0 for each to the panic table test.

- [ ] **AP9: which errors are `#[non_exhaustive]` follows no stated rule.**
  - **Where and what:** marked: src/gpu/error.rs:11, :65, :130, src/host/winit/error/mod.rs:31, src/driver/error.rs:16, :111. The present marks do fit one rule, so no attribute has to move.
  - **Target:** one bullet in AGENTS.md, "Kinds of type", under Error: "An error whose cases the device, the system or a host adds to is `#[non_exhaustive]`; one that says which of palantir's own rules an input breaks is exhaustive, so a caller's match shows a new rule." One reason line on the four unexplained marks (`DeviceRequirementsError`, `GpuRequestError`, `SurfaceError`, `WinitHostError`).
  - **Decided:** state this rule; no attribute moves. Refused: marking the two driver errors alone, or none, where each new device or host failure breaks every caller's build. Price: darkroom's `DriverError::played` keeps its `other =>` arm.

- [ ] **TH-12: `Ui::set_scheme_theme` documents two different moments.**
  - **Where and what:** src/ui/mod.rs, third paragraph: "It applies at once to the widgets recorded after the call". Under a moving transition `WindowTheme::set` starts a run from the old theme and `shown` returns that blend, so this holds only where transitions snap.
  - **Target:** open the paragraph with "Where transitions snap, it applies at once to the widgets recorded after the call, and asks for a frame that records the rest under it." The list of when they snap follows unchanged.

- [ ] **GP8: Comments name things that do not exist.**
  - **Where and what:** each site read; `WORDS_GROUP` = 3 (src/effect/contract.rs:95) and the gradient rows are in the frame group; `vs_shadow` calls `palantir_template_vertex`.
  - **Target:** quad_pipeline/shadow.wgsl: delete the repeated line at :172; `ShadowQuad` -> `ShadowInstance`; "the inverse of `turned`" -> `palantir_turned` (:276). curve_pipeline/shader.wgsl:39: `gradient.wgsl` -> `gradient_lut.wgsl`. pass_recorder/mod.rs: slot 3 is "an effect's parameter words". composer/template_shape.rs `drop_shadow`: delete "A shadow draws through the blurred-box family, not the template."

- [ ] **GF5: Notes and comments still describe wgpu 30.**
  - **Where and what:** `Queue::present_with_damage` is public in wgpu 31 and "the texture must still contain the whole frame". `Buffer::map` (wgpu-core resource.rs:1118) holds the `map_state` lock across the whole map, which closes the race the test's comment names. In 31 a debug group still copies its label and pushes two commands (render.rs:4364); `as_hal_mut` still sets `EncodingApi::Raw`; `get_order` is unchanged.
  - **Target:** .notes/PERF.md "The partial frame's copy-out": "only buffer age, which wgpu does not expose, would let it write less; its `present_with_damage` still asks for the whole frame". map_state.rs: `headless_test_gpu()`, and the comment's second paragraph deleted. Drop "30" from device/gpu.rs:173, device/power_preference.rs:18, debug_marker.rs:4 and frame/gpu_timings/mod.rs:28; the claims stand.

- [ ] **DU12: Two comments say something untrue.**
  - **Where and what:** src/gpu/atlas/page_list/mod.rs:319, a doc line left from an earlier sentence; src/primitives/input/keyboard/key_text.rs:127 against `CAPACITY = 14` at :9.
  - **Target:** delete "/// insert needs."; "three fit in 14 bytes".

- [ ] **HW-10: a module doc does not say what the errors are of.**
  - **Where and what:** src/host/winit/error/mod.rs, line 1.
  - **Target:** ``//! What running a [`WinitHost`](crate::WinitHost) and reaching it through a handle report.``

- [ ] **HD-13: two host doc lines are out of date.**
  - **Where and what:** src/host/host_options.rs:1 says "both host builders"; the winit builder and, through the headless settings, the offscreen and harness builders take it. `OffscreenHost::wait_for_wake` (src/host/offscreen/mod.rs) does not say what its `bool` means.
  - **Target:** "the settings every host builder takes, so they read and apply them alike"; and on the method: "real time; whether a wake waits for the next frame."

- [ ] **LA7: Four comments contradict the code.**
  - **Where and what:** each opened and compared.
  - **Target:** grid/arrange.rs:25 `track_state.total_used` becomes `TrackSlot::total`; tests/fill_propagation.rs:64 and :163 say a Hug axis passes INF, but ZStack offers its inner extent on a Hug axis too, so say that; counters.rs:26, `kept_runs` accumulates and is not reset; cache/bench.rs:240 `refresh_snapshots` becomes `refresh_desc_by_id`.

- [ ] **WS-14: Dock and scroll comments that state what no longer holds.**
  - **Where and what:** `DockState::load` checks a `DockLayout`, nothing deserializes a `DockState`; `check_canonical` tests depth against `DockPath::CAPACITY` (7), not against `with_max_depth` (default 4), and `a_layout_deeper_than_the_default_cap_loads` holds it; in scroll_state.rs near :306 the anchor is set only on `drag.started()`, so nothing re-anchors within the drag.
  - **Target:** dock/error.rs:1 "What loading a `DockLayout` into a `DockState` refuses"; :8 "found in a dock layout as it loads"; `SplitNesting` doc "A chain of splits is deeper than a `DockPath` addresses, seven levels", its Display "splits nest deeper than seven levels", from the constant; scroll_state.rs "drop it: the bar moves again on the next press".
  - **Public API:** behavior only (one error message)

- [ ] **TX-11: `shape_truncated`'s doc names a result it no longer returns.**
  - **Where and what:** cosmic/mod.rs, doc above `fn shape_truncated(…) -> TextExtent`; `TextExtent` is `size` and `ink` only.
  - **Target:** delete "`intrinsic_min` is 0."

- [ ] **CM-8: Comments state what the code does not.**
  - **Where and what:** all sites read.
  - **Target:** clippy.toml:136 the comment names `Scale`, which lives in src/bench/kind.rs: move it to the criterion entries it explains. src/internals/hot_struct_sizes.rs:228: delete (`Chrome` is corners and a `Paint` of fill, border and shadow). src/common/executor.rs:47: "at least twice". palantir-derive/src/lib.rs:5 and palantir-derive/README.md:37: "text, press and material slots".

- [ ] **WT18: A test's doc sits on its neighbor.**
  - **Where and what:** tests/multiline.rs:95-97 describes `soft_wrapped_motions_move_by_visual_row`, which has no doc, on top of `vertical_moves_keep_a_goal_column`'s.
  - **Target:** move those three lines above `soft_wrapped_motions_move_by_visual_row`. The `steps_to` comment goes with WT2.

- [ ] **CI-10: a second bare block around the body of `narrowest_side`.**
  - **Where and what:** src/cascade/plane_cascade.rs:174-198, confirmed: the braces scope nothing.
  - **Target:** remove the braces and one indent.

## Batch 18: file moves only

One commit an item, `git mv` first, so each reads as a move. No behavior changes, and every exported
name stays but AP10's path. New files are declared private from the start.

- [ ] **MG1, HW-11: `window` and `window_set` import each other over `FramePresent` and `Paced`.**
  - **Where and what:** window/mod.rs:31,517-535,544-605; window_set/mod.rs:3; mod.rs:97.
  - **Target:** src/host/winit/frame_present.rs, `mod frame_present;` in winit/mod.rs, with `pub(super) enum FramePresent` and the methods UI-1 leaves it, `resolve` and `held_until`. `impl Paced for Window` goes to window_set/mod.rs beside the trait; `Window::earliest_redraw_at` (:104) becomes `pub(super)`. Then `window_set -> window -> frame_present`. The test `due_deadlines_resolve_to_immediate_and_future_ones_stand` moves into frame_present.rs. `use` lines: window/mod.rs, window/tests.rs:6, window_set/mod.rs:3, window_set/tests.rs:4, winit/mod.rs:97.
  - **Needs:** UI-1 with HW-8, which take the follow out of `FramePresent` and its tests out of window/tests.rs

- [ ] **MG2: Every platform file imports the type built on top of the platform.**
  - **Where and what:** `DesktopSettings` and `SystemReport` stand in system_follow.rs:24,34, which imports `platform`.
  - **Target:** src/host/winit/system_report.rs with both types, their docs and visibility unchanged; `mod system_report;`. `SystemFollow`, `Started`, `started`, `folded` and all tests stay. Sites: runtime.rs:16, user_event.rs:12, system_follow.rs (the import and its test import at :145), platform/{macos.rs:20, windows.rs:39, linux.rs:20, other.rs:9, desktop_watch.rs:24, desktop_portal.rs:11,97}.
  - **Needs:** HW-5/SO-02 and HW-6/SO-03 first, which edit the same platform files; the CI lanes of all three systems

- [ ] **MG3: `effect_pipeline` and its store import each other over `EffectDevice`.**
  - **Where and what:** effect_pipeline/mod.rs:41-259 before the file's own `EffectPipeline` at :266; no user of `EffectDevice` or `EffectTarget` outside this folder.
  - **Target:** src/gpu/pipeline/effect_pipeline/effect_device.rs, `mod effect_device;`, with `EffectDevice` (its two `impl`s joined), `EffectTarget`, `BLEND`, `INSTANCE_ATTRS`, `INSTANCE_LAYOUT`, the offset asserts, and the tests mod at :416, which tests this type alone. Sites: wgpu_effect_store/mod.rs:8, effect_pipeline/mod.rs's imports.

- [ ] **HW-12: `WinitHostBuilder` out of `winit/mod.rs`.**
  - **Where and what:** winit/mod.rs:164-283; the file's doc says it holds only what winit's lifecycle dictates. `WinitHost::builder` makes the builder from its fields.
  - **Target:** src/host/winit/winit_host_builder.rs, `pub(crate) mod winit_host_builder;`, with the struct, its `Debug` and its setters and `build`; the fields become `pub(super)` for `WinitHost::builder`. `AppFactory`, `Bootstrap`, `HostPhase` stay, visible to the child. The tests `builder_setters_override_the_defaults` and `the_later_of_title_and_window_wins`, with their `Inert` app, which nothing else uses, move with it. Sites: lib.rs:268, config.rs:3,15 (`super::winit_host_builder::WinitHostBuilder`).
  - **Public API:** none (same exported name)

- [ ] **NEW-1: `OffscreenHostBuilder` stands in `offscreen/mod.rs`, as HW-12's builder in its host's file.**
  - **Where and what:** src/host/offscreen/mod.rs:80-203, 122 of 504 lines; the third host has harness/harness_builder.rs. The rule: one major type per file.
  - **Target:** src/host/offscreen/offscreen_host_builder.rs, `pub(crate) mod offscreen_host_builder;`, with the struct, its `impl` and the gated `swapchain_present` (internals, :380); its fields become `pub(super)` for `OffscreenHost::builder`. `OffscreenTime` and `HostTime` stay, as the host runs on them. Sites: lib.rs:265, offscreen/mod.rs:367.
  - **Public API:** none (same exported name)
  - **Needs:** HD-11, if its setters are chosen

- [ ] **MG9: `gpu/spectrum_tables` serves `gpu/backdrop` alone.**
  - **Where and what:** the one import is backdrop/backdrops/mod.rs:35. effect/backdrop.wgsl:31 and effect/stock/glass.wgsl:28 name `spectrum_tables::SpectrumTables`, which stays true.
  - **Target:** src/gpu/backdrop/spectrum_tables/{mod.rs, tests.rs}, `mod spectrum_tables;` in gpu/backdrop/mod.rs. Sites: gpu/mod.rs:29, backdrop/backdrops/mod.rs:35, spectrum_tables/tests.rs:1, internals/module_order.rs:52 (out of `GPU_ORDER`), gpu/AGENTS.md:13.

- [ ] **PC-12: `BackdropReach` sits under the material paint, which never names it.**
  - **Where and what:** it holds `effect::lens::Lens` alone.
  - **Target:** src/primitives/effect/backdrop_reach.rs. Sites: primitives/paint/material/mod.rs:74 to primitives/effect/mod.rs, lib.rs:354, effect/{effect_source.rs:13, effect_registry.rs:22, stock/mod.rs:14, tests/mod.rs:46}, shape/paint/{capture_params.rs:10,115, lowered_material/tests.rs:11}, shape/record_store/tests/lowering.rs:18.
  - **Public API:** none (same exported name)

- [ ] **MG8: `GridDef` lives in `primitives` though only `scene::tree` holds it.**
  - **Where and what:** its doc calls it spans into a `Tree`'s arena; users are scene/tree/mod.rs:31 and scene/tree/rollup_inputs.rs:7 alone.
  - **Target:** src/scene/tree/grid_def/{mod.rs, tests.rs}, `mod grid_def;`. Sites: primitives/layout/mod.rs:10, scene/tree/mod.rs:31, scene/tree/rollup_inputs.rs:7, grid_def/tests.rs:2, the doc link at layout/drivers/grid/mod.rs:78. `GridDefId` stays in layout_mode.rs, which holds it.

- [ ] **SC-8: `id_recipe` sits under `scene::node`, whose doc says a node has no identity.**
  - **Where and what:** nothing in `scene::node` reads it.
  - **Target:** src/scene/id_recipe.rs, the `mod` line from scene/node/mod.rs:8 to scene/mod.rs. Sites: scene/node/id_recipe.rs:65, scene/forest.rs:13, scene/seen_ids/mod.rs:28,535, scene/seen_ids/tests/reference.rs:6, ui/mod.rs:80, ui/frame_stats_readout.rs:14, ui/window_frames/mod.rs:30, internals/layout_rig.rs:22, widget_core/configurator.rs:18, widget_core/widget/mod.rs:33,654, widget_core/widget/tests.rs:17.
  - **Needs:** not in one commit with SC-2

- [ ] **SC-7: `BarGeometry` has a file of its own though only `ScrollbarsDef::thumb` makes it.**
  - **Where and what:** src/scene/bar_geometry.rs, 19 lines, built at scrollbars_def.rs:74 only.
  - **Target:** into src/scene/scrollbars_def.rs; delete bar_geometry.rs. Sites: scene/mod.rs:5, scene/scrollbars_def.rs:13,52,74, widgets/scroll/mod.rs:26,82, widgets/scroll/scroll_state.rs:14,119,321.

- [ ] **MG6: `ThemeWalk` and its parts out of `theme/mod.rs`.**
  - **Where and what:** theme/mod.rs:191-400 stands between `Theme`'s fields and its methods.
  - **Target:** src/theme/theme_walk.rs, `mod theme_walk;`, with `ThemeText`, `ThemeTextRef`, `ThemeWalk`, `no_theme_walk!` and the impls. The derive's paths become `crate::theme::theme_walk::...`: palantir-derive/src/theme_walk.rs:17,21,24,31,34,41,44,54,64 (:51 and :61 name `PressEffect` and `Material`, which stay), the doc at palantir-derive/src/lib.rs:75; `use` lines: theme/mod.rs, theme/tests/state_looks.rs:349, theme/tests/lerp.rs:25.
  - **Needs:** TH-10/DU11 first, which cuts the block to about 90 lines; then the move is still right by the one-type rule

- [ ] **MG7: `FloatMaterial` out of `theme/metrics.rs`.**
  - **Where and what:** metrics.rs:131-215; five themes use it and read no metric through it.
  - **Target:** src/theme/float_material.rs, `pub(crate) mod float_material;`, with `FloatMaterial` and `MaterialRefusal`. Sites: lib.rs:416, theme/{mod.rs:66, color_picker.rs:13, menu/mod.rs:10, modal.rs:7, popup.rs:8, tooltip.rs:9}, theme/metrics.rs (its own `use`), theme/tests/{floors.rs:13, metrics.rs:14}. Darkroom imports it from the root (darkroom/src/gui/theme/mod.rs:31): unchanged.
  - **Public API:** none (same exported name)
  - **Needs:** TH-11 before or after, not with it

- [ ] **WT19: `text_edit/action.rs` holds `EditAction`.**
  - **Where and what:** its siblings are edit_end.rs and edit_state.rs. Five `use` paths name it.
  - **Target:** src/widgets/text_edit/edit_action.rs. Sites: text_edit/mod.rs:3 (doc), :8, input_pass.rs:11, editor.rs:12, tests/mod.rs:2, tests/response.rs:238.
  - **Needs:** batches 5 and 6, which edit the same files

- [ ] **NEW-2: Two more files are not named after their type.**
  - **Where and what:** src/input/scope.rs holds `Scopes`; src/widgets/label_glyph.rs holds the trait `Glyph` and no "label glyph".
  - **Target:** src/input/scopes.rs (sites: input/mod.rs:17,31, its own test import at scope.rs:244); src/widgets/glyph.rs (sites: widgets/mod.rs:28, radio_group/mod.rs:28, radio_group/segment_option.rs:24, toggle_row/mod.rs:19).

- [ ] **MG10: `text/render.rs` holds four types and is named for none.**
  - **Where and what:** `RunPlacement`, `PlacedGlyph`, `GlyphRasterKey`, `SubpixelOrigin`; the crate has a `renderer`, which `render` reads as.
  - **Target:** text/placed_glyph.rs (`PlacedGlyph`, `GlyphRasterKey`, whose doc already says why no cosmic type crosses), text/run_placement.rs, text/subpixel_origin.rs. Sites: lib.rs:393, text/mod.rs:47 and its doc's two `[`render`]` links, text/cosmic/mod.rs:29, text/glyphs/mod.rs:12, text/tests/geometry.rs:6, internals/hot_struct_sizes.rs:75, gpu/raster/text_backend/{mod.rs:29, encode/mod.rs:11 and the doc at :26, encode/encoder.rs:13, encode/cache/mod.rs:22}.
  - **Public API:** none (same exported names)

- [ ] **AP10: `AnimatedLook` sits in `palantir::widget` though a root type's method returns it.**
  - **Where and what:** src/lib.rs:182; `WidgetLook::to_animated` (src/theme/look/mod.rs:76), and `WidgetLook` is at the root. AGENTS.md: an item sits in `widget` "only when no root-exported method takes or returns it".
  - **Target:** export `AnimatedLook` at the root and update its importers and API_SURFACE.md. `Configurator` and `Widget` break the same words and stay: extend the rule's exception with "or only a root trait's methods name it, for the trait's implementors".
  - **Public API:** the path `widget::AnimatedLook` becomes `AnimatedLook`
  - **Decided:** approved.

## Batch 19: visibility only

Files: about 40 `mod.rs` and source files, one word a line

After the moves. The compiler proves the list: a wrong entry does not resolve.

- [ ] **MG4: Modules are `pub(crate)` where only their parent's tree names them.**
  - **Where and what:** each confirmed by two resolvers (aliases, relative paths, `lib.rs` exports, serde strings, tests, benches). Doc links into private modules exist already (host_cpu.rs:19, text/mono.rs:40), and no `redundant_pub_crate` is on.
  - **Target:** `mod <name>;` for each of these 58:
    - `cascade::counters`, `damage::counters`, `layout::counters`, `common::flag_set` (its `#[macro_use]` stays)
    - gpu: `debug_marker`, `flag_names`, `spectrum_tables` (by MG9), `device::device_health`, `pipeline::runs`, `raster::raster_atlas::atlas_slot`, `wgpu_backend::display_frames`
    - host: `realtime_clock`, `winit::{config, frame_summary, owned_input_event, user_event}`
    - icons: `svg_facts`
    - input: `arranged`, `event_outcome`, `focus`, `input_queue`, `scope` (`scopes` after NEW-2), `watches`
    - layout: `depth_scratch`, `layout_scratch`, `measured`, `pass`, `plane_input`, `drivers::scrollbars`, `intrinsic::intrinsic_walk`
    - primitives: `color::{hsv, okhsv}`
    - renderer: `frontend::composer::compose_session`
    - scene: `node::{authored_gaps, gaps}`, `tree::{subtree_end, subtree_rollups, tree_fingerprint}`
    - shape: `closed_shape`, `record_store::text_store`
    - text: `root`; from `pub(super)`: `cosmic::{cache_entry, ellipsis_memo, geometry, glyph_ink, shape_store}`
    - ui: `frame_runtime`, `overlay_stack`, `state`, `resources::shared_device`
    - widgets: `axis_keys`, `checkerboard`, `color_surface`, `label_glyph` (`glyph` after NEW-2), `press_start`, `toggle_row`, `value_area`, `dock::dock_node`

    lib.rs's own `pub(crate) mod` lines stay, as at the root they equal `mod`.
  - **Needs:** the moves, whose new files are declared private from the start

- [ ] **MG5: Items wider than the one file that names them.**
  - **Where and what:** each is named only by its own file, or by that file and its child modules (tests, benches), which see private items. Every entry was searched.
  - **Target:** drop the visibility on each:
    - types: `cutout_plan/mod.rs:170` `CutoutMode`; `primitives/color/hsv.rs:52` `HsvColumn` (MG11 renames it); `gpu/backdrop/backdrop_blur/mod.rs:38` `ResidualLoop`, with `with_loop`. Moot: `RasterEntry` (DU2 deletes it) and `SystemFacts` (HW-1..4 moves it to its own file). If either of those does not land, drop its visibility too.
    - constants: `theme/button.rs:21,23` `ACCENT_HOVER`, `ACCENT_PRESS`; `widgets/dock/dock_state.rs:34` `RATIO_MAX`; `gpu/pipeline/atlas_binding.rs:18` `ATLAS_LISTS`; `backdrop_blur/mod.rs:30` `LEVEL_FORMAT`; `cascade/blur_plan/mod.rs:55,57,59` `MAX_LEVEL_SIGMA`, `MAX_RADIUS`, `MAX_LEVELS`; `renderer/row_table/mod.rs:44,51,55,62` `FIRST_ROWS`, `DEFAULT_MAX_ROWS`, `MAX_ROWS`, `MERGE_GAP_ROWS`; `renderer/render_buffer/clip_chain.rs:17` `DEPTH_BITS`; `renderer/repaint_scissors/mod.rs:15` `AA_PADDING_PX`; `composer/quad_runs/mod.rs:52` `LOOKBACK`; `gpu/resource/effect_image_groups.rs:48` `MAX_GROUPS`; `gpu/resource/decaying_texture.rs:9` `GROWTH_GRANULE`; `gpu/device/device_requirements.rs:37` `PREFERRED_FEATURES`; `text/cosmic/glyph_face.rs:18` `WGHT_AXIS`; `ui/frame_runtime/mod.rs:69` `MAX_WAKES`. `gpu/atlas/page_list/move_budget.rs:28` `DRAWN`; `damage/mod.rs:58` `FULL_REPAINT_THRESHOLD`; `primitives/math/domain/mod.rs:46` `MAX_FILE_LENGTH`; `common/typed_stores.rs:9` `DOWNCAST_ERROR`; `common/sync.rs:11` `POISONED`; `common/non_max.rs:21` `LAST`
    - functions: `backdrop_blur/mod.rs:460` `with_loop`; `gpu/resource/gpu_ctx.rs:140` `write_view`; `theme/mod.rs:546` `faces_valid`; `text_edit/editor.rs:424` `select_range`; `host/winit/window/mod.rs:248` `effective_scale`; `layout/drivers/grid/grid_axis.rs:34,59` `fill_fraction`, `sum_fill`; `animation/spring.rs:55` `velocity_reach`; `primitives/paint/material/mod.rs:234,266` `max_luminance_for`, `min_luminance_for`; `primitives/geometry/rect/mod.rs:212` `spun_radius`; `shape/record_store/mod.rs:591,629` `stage_effect_images`, `stage_mesh`; `ui/frame_runtime/mod.rs:215` `advance_clock`. `domain/mod.rs:273` `is_power_of_two_in`; `backdrop_blur/mod.rs:136` `dest_rect`; `device_requirements.rs:69` `downlevel_against`; `input/scope.rs:184` `grant`; `input/capture.rs:286` `ended_drag`; `primitives/packed/half_simd/mod.rs:75,101` `lane_bits`, `any_lane_above`
    - gated, `pub` to `pub(crate)`: `gpu/test_gpu.rs:77,160` `TestGpu::uncopied_target`, `TestGpu::read_texture` (their callers are the crate's tests alone; `ps/` and Darkroom have none)

    Left as they are: `BackdropFallback::is_theme_surface` (a serde string names it from another module); `ReplayCounters` (made by a macro); single fields of a struct whose other fields are wide (`first_rows`, `soft_rows`, `color_format`, `Watches::shortcuts`, `last_caret_change`, `snapshot_rebuilds`), where one private field would read as an invariant that is not there; a type a wider function returns (`MeshSpans`, `PolylineSpans`, `ResolvedEffect`, `ChipHits`, `Pill`, `FillShare`, `RanFrame` and the like), which `private_interfaces` refuses; an item a child module that ships uses.
  - **Needs:** one commit with MG4

## Batch 20: renames only

Last, so no other batch meets a moved name. One commit an item. The public ones run
`cargo drive surface`; the renames are approved.

- [ ] **HW-1R: `physical_pos` holds points on macOS.**
  - **Where and what:** `WindowPlacement::physical_pos` and `with_physical_pos`, once HW-1 gives a place the unit the desktop uses. `AGENTS.md` keeps `physical` for device pixels.
  - **Target:** `desktop_pos` and `with_desktop_pos`, with its doc: "in the unit the desktop places windows in: points on macOS, pixels elsewhere". Darkroom's preference key follows; its lenient load drops the old key, whose value is in the old unit.
  - **Public API:** two renames
  - **Decided:** approved. Refused: the old name with a corrected doc, as `physical` means device pixels.
  - **Needs:** HW-1

- [ ] **AP11: `ScreenshotRefusal` is an error not named `*Error`.**
  - **Where and what:** src/window/error.rs:10, with an `impl error::Error`; the only exported one outside the pattern; no `ScreenshotError` exists. 31 mentions in 8 files, over both repositories.
  - **Target:** rename to `ScreenshotError`, cases unchanged.
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **AP12: `Harness::at` and `OffscreenHost::at` set a clock under the placement preposition.**
  - **Where and what:** src/host/harness/mod.rs:323, src/host/offscreen/mod.rs:256; AGENTS.md: "placement alone is a preposition"; the siblings are `set_system_scale` and `set_refresh_millihertz`.
  - **Target:** `set_time(time: Duration)` on both; `advance(dt)` stays.
  - **Public API:** two renames
  - **Decided:** approved, over at least 122 test calls. Refused: an exception for a preposition that sets a clock.

- [ ] **AP13: a scheme's built-in value is `stock` on two types and `for_scheme` on the third.**
  - **Where and what:** src/theme/palette.rs:100, against `Theme::stock` and `TextStyle::stock`; 23 mentions in 10 files.
  - **Target:** `pub const fn stock(scheme: ColorScheme) -> &'static Self`; the test becomes `stock_picks_each_built_in_palette`.
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **AP14: `Harness::scroll_lines` sends notches.**
  - **Where and what:** src/host/harness/mod.rs:529 plays `WheelDelta::notches`; lines and notches are separate lanes, and a zoom reads notches alone.
  - **Target:** `scroll_notches`, "A wheel turned by `delta` notches at a line each"; three callers (harness/tests/input.rs:165, :172, scroll/tests/zooming.rs:443).
  - **Public API:** a rename
  - **Decided:** approved.

- [ ] **LA9: A field's name says something else.**
  - **Where and what:** `hug_offsets` in src/layout/cache/mod.rs holds the offsets of every track, not of the Hug ones alone.
  - **Target:** `MeasureCache::hug_offsets` to `track_offsets`, with its doc. (The test `text_layouts_full_showcase_drawtext_dump`, whose name is wrong too, is deleted by DU5.)

- [ ] **MG11: Names spell out a fixed short form.**
  - **Where and what:** an identifier scan split by word over all three trees, comments and strings cut. It covers the benches, the derive's generated names, the showcase, the tests and WGSL.
  - **Target:** prose, strings and test function names keep whole words. Edit by name in the files given, not by a crate-wide replace.
    - direction -> dir: `TabDirection` -> `TabDir`, and the `direction` params, fields and locals: cascade/mod.rs:80,257,264-277; input/mod.rs:21,99,142,149,163-185; damage/tests/shapes.rs:207. `DockPath::directions` -> `dirs`: widgets/dock/{dock_path.rs:53, dock_state.rs:312, tests.rs:460,465}. `directions` -> `dirs`: composer/polyline_scratch.rs:20,92-161,211-224, composer/tests/curves.rs:120. `OkhsvSlice::from_direction` -> `from_dir`: okhsv/mod.rs:30,41,66.
    - previous -> prev: gpu/atlas/atlas_textures/mod.rs:109,110,144,204.
    - position -> pos: damage/backdrop_walk.rs (field, params, `position`, `node_position`, `gone_position` -> `pos`, `node_pos`, `gone_pos`; :33-220, :323-402), damage/engine.rs:127,235, damage/plane_walk.rs:86,227, damage/row_matcher.rs:22,26 (`gone_position` too), damage/bench/mod.rs:528,539. In damage/bench/sweep `position`, `positions`, `per_position`, `position_time` -> `pos`, `poss`, `per_pos`, `pos_time`: player.rs:182-184, report.rs:162-169,384-400,573,575, score.rs:67-147, tests.rs:424,451,453,466. The CSV's header is a string and stays.
    - current -> cur: common/bit_set.rs:93,119-132; widgets/text_edit/mod.rs:73,156,157,316,328-347 and the doc's two `current` at :151,153; text_edit/tests/response.rs:391-418; ps/src/shell.rs:689,690,702; ps/src/scaffold/rail.rs:174,185,200,215,226,273,308,311; effect/stock/sparkle.wgsl:45-47.
    - execute -> exec: `EditAction::execute`: text_edit/{action.rs:106 (edit_action.rs by WT19), editor.rs:97,126, input_pass.rs:144, tests/mod.rs:65}.
    - column -> col: `GoalColumn` -> `GoalCol` (text_edit/edit_state.rs:22,38, editor.rs:13,156). `HsvColumn` -> `HsvCol` and its `column` locals (color/hsv.rs:17,52,60,125-153). `OkhsvColumn` -> `OkhsvCol`, `OkhsvSlice::column` -> `col`, its locals and doc links (color/okhsv/mod.rs:89-143,209-216). `MeasureColumns` -> `MeasureCols` with its file measure_columns.rs -> measure_cols.rs (layout/mod.rs:33, layout_scratch.rs:10,53,113, cache/{mod.rs:22,23,43,70, node_arenas.rs:4,14, measure_snapshot.rs:7,51, tests/reuse.rs:586}). `RecordedColumns` -> `RecordedCols` (scene/tree/mod.rs:53,178, rollup_inputs.rs:42,54,55). `columns` (widgets/color_field/mod.rs:187,188,192; gpu/pipeline/quad_pipeline/shadow.wgsl:561,564). The derive's method `columns_mut` -> `cols_mut`, its locals and `columns_name` -> `cols_name` (palantir-derive/src/soa.rs) and the callers occlusion_pruner.rs:77, paint_order.rs:396, mesh_draw_row.rs:84-87, scene/tree/mod.rs:560,578. Tests: `column`, `columns`, `column_reads` in gpu/backdrop/tests/mod.rs:109-121, backdrop_blur/tests.rs:85-92, shelf_packer/tests.rs:576-580, layout/cache/tests/frames.rs:909-915, and the `column` vstacks of layout/drivers/{stack,wrapstack}/tests and layout/tests (convergence.rs:89, fill_propagation.rs:149, no_overlap.rs:123, stretch_semantics.rs:43, text_wrap/wrapping.rs:25,136,163). Showcase: ps/src/shell.rs:41,635 `COLUMN` -> `COL`; ps/examples/reel/deck.rs `COLUMNS` -> `COLS` (:28,44,59,60), `fn column` -> `col` (:297-300,680); reel/downscale.rs:46,85,95 `columns` -> `cols`.
    - index -> idx, for a number that names a place: `TemplateIndices` -> `TemplateIdxs`, `Indices` -> `Idxs`, `INDICES` -> `IDXS`, `fn indices` -> `idxs`, `BOX_INDEX_COUNT`, `TRIANGLE_INDEX_COUNT` -> `BOX_IDX_COUNT`, `TRIANGLE_IDX_COUNT` (gpu/pipeline/shape_template/{mod.rs, tests.rs}), and the `indices` fields and params that carry them: format_pipelines.rs:18,55, effect_pipeline/mod.rs:23,286,363,401, image_pipeline/mod.rs:15,41,159,172, quad_pipeline/mod.rs:24,203-239,414-429, frame/debug_overlay.rs:11,43,55, wgpu_backend/mod.rs:88,354,388,935,1048,1060,1079,1122,1143. pass_recorder/mod.rs `index: u32` of `set_bind_group`, `group`, `group_once` and `indices` of `draw_indexed` (:20,26,39,40,63,64,132-145,182,186), tests.rs:31,32,67,138-140 (`mesh_indices` -> `mesh_idxs`, as `Mesh::idxs`). common/non_max.rs:41,74-76,94,103 (`index_overflow` -> `idx_overflow`). text/cosmic: glyph_face.rs:50,51,106,113,114 (`palette_idx`), mod.rs:509,510, glyph_raster.rs:219,220, tests.rs:149,209. host/winit/platform/windows.rs:519.
    - background -> bg, a background color: gpu/backdrop/tests/clear.rs:35-95. description -> desc: layout/tests/no_overlap.rs:226-232.
    - Kept, another meaning or a foreign name: an *index* that is a lookup (`TileIndex`, `GradientIndex`, `RowTable::index`, `IdTable::index`, `index_exact_matches`); the index of refraction (`LensOptics::index`, `violet_index`, `refractive_index`); wgpu's index buffer (`PassRecorder::index`, `IndexBinding`, the public `GpuPassStats::index_buffers`); `background_wait` (work off the thread, not a color); `Menu::context` (a context menu); `context` in macos.rs and desktop_watch.rs; WGSL `position` and `index` where they pass a builtin on.
  - **Public API:** the parameter name of `TextEdit::buffered(current)`, which .notes/API_SURFACE.md:2951 prints; no caller can break
  - **Decided:** the parameter reads `cur` too, as the rule covers every name and no call names a parameter.
  - **Needs:** every batch before it

- [ ] **MG12: Abbreviations outside the allowed list.**
  - **Where and what:** the scan finds about 40 more abbreviations in shipped code than the list allows, most of them used over 30 times and some public (`EffectParams`, `LineCap`).
  - **Target:** rename the rare ones:
    - `btn` -> `button`: input/mod.rs:605,606,677-737,950,951. text_edit/tests/theme.rs:23,54,135,166 `btn_node`, `txt_node`, `ed_node` -> `button_node`, `text_node`, `edit_node`.
    - `cfg` -> `config`: gpu/surface/surface_manager/mod.rs:51,80,94,99,130,143-149,224, host/winit/native.rs:52-72, widgets/scroll/mod.rs:375,381,443,444, widgets/scroll/tests/zooming.rs:458,459; the closure param at ui/tests/frames/cascade_skip.rs:71 -> `configure`, which is what it does.
    - `resp` -> `response`: widgets/menu/mod.rs:169-174,249-254, popup/popup_trigger/mod.rs:96-98, popup/trigger_state.rs:165,175,180 (then the field shorthand), widget_core/menu_landing.rs:26-35, menu/tests/interaction.rs:386,389, ui/tests/frames/{passes.rs:67-85 (`probe_response`), recorder_state.rs:29,31}, ps/src/pages/{focus.rs:358,378, gpu_view.rs:92,96}. combo_box/mod.rs:206,225 -> `menu`, as `response` is the trigger's there. `resp_state` -> `response`: text_edit/input_pass.rs:46,60,85,96,97,109,115, text_edit/mod.rs:437.
    - `pts`, `pt` -> `points`, `point`: composer/polyline_scratch.rs:120-170, combo_box/mod.rs:191,193, composer/tests/curves.rs:86-316, shape/record/tests/hash_coverage.rs:60-1042, primitives/geometry/mesh/tests.rs:105,111, ps/src/pages/strokes.rs:105-192, ps/tests/visual/fixtures/shapes.rs:79-218; curve_pipeline/shader.wgsl:231-233.
    - `val` -> `value`: color_field/mod.rs:114,116,140,143, color_picker/mod.rs:442,492,494, color/hsv.rs:85-95,144,153, color/okhsv/mod.rs:153-155,205,216 and the doc at :150, cubic_bezier/mod.rs:60-68, color_field/tests.rs:30-135, color_strip/tests.rs:41,51.
    - `sat` -> `saturation`: color/hsv.rs:68-75, color/okhsv/mod.rs:94-98, color_field/mod.rs:114,116,137,143, color_picker/mod.rs:441,523,525, color_field/tests.rs, color_strip/tests.rs:41.
    - `lbl` -> `label`, `opt` -> `option`: combo_box/mod.rs:213-219. `seg` -> `segment`: text_edit/unicode.rs:66-125. `best_dist` -> `best_distance`: text/mono.rs:26-32.
    - tests only: `img` -> `image`: ps/tests/visual, src/ui/resources/tests.rs, src/golden/tests.rs, src/primitives/paint/image/tests.rs.
  - **Decided:** the list calls itself closed, but the code also uses `params`, `attrs`, `args`, `buf`, `len`, `rec`, `avail`, `op(s)`, `src`, `dst`, `lo`, `hi`, `def(s)`, `ident`, `init`, `iter`, `req`, `seq`, `num`, `ty`, `str`, `info`, `ref`, `sub`, `coords`, `win`, `acc`, `dim`, `vis`, `mag`, `pre`, `dx` `dy`, `cx` `cy`, `tl` `tr` `bl` `br`, `cmds`. They join the list. Refused: renaming them all, some 4000 sites, public names and std's own among them; a rule that allows any word std uses, which a reader must look up.
  - **Needs:** every batch before it

## Looked at and refused

So that nobody raises them again without new evidence:

- **Keeping the pass counters out of shipping builds** saves a few integer adds a pass, for `cfg`
  fields across a public type and four files.
- **A helper for the mono shaper in the offscreen tests**: 23 one-line calls that read plainly.
- **Removing `Chrome::with_paint` and `Harness::insert_text`**: no caller is no reason. The tests that
  write the second by hand call it instead (DU10).
- **A clock for the sleep in `frame_log`'s test**: std shows no parked waiter, and either order passes.
- **Arrow keys by visual order in right-to-left text**: `README.md` lists it as not yet there.
- **Wide types that a wider function returns, and single fields of wide structs**: a private one would
  not compile, or would read as an invariant that is not there.
