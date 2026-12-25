# Review: palantir

The whole crate, its derive crate and its showcase, at `3a5d6f936`. A defect marked **seen** was reproduced at
that commit by a throwaway test, and the number beside it is what the test printed. An unmarked one comes from
reading and a trace, and its test is written first and must fail before the fix. An expected value is derived by
hand: a test that disagrees on its first run means the value is derived again, not pasted.

A path that starts at a module (`widgets/…`, `gpu/…`) is under `src/`; `ps/` is `palantir-showcase/`. A name such
as `UI-1` is an item of the plan and has one entry there. **PUBLIC** marks a change to the public API or its
documented behavior.

- [Part 1: Proposal](#part-1-proposal): the causes, the target, the decisions
- [Part 2: Plan](#part-2-plan): 20 batches, 100 items

# Part 1: Proposal

The crate's shape is right and stays: no import runs against the stated module order, no counted pointer forms a
cycle, one frame path serves every host, and no shared handle has to go. What is wrong are single facts read
where they no longer hold. No decision is open: those of the
owner are marked so under [Decisions](#decisions), and the target is drawn for them.

## Root causes

Ordered by what they cost a person using an app.

1. **An end is taken for done before it is.** The loop calls `exit()` and still waits by the old control flow; a
   device that attached counts as one that held; a surface the platform refused counts as a caller's bug.
   (WINIT-1, DEV-1, DEV-2, DEV-3, DEV-4)
2. **A bool says that a frame was asked for, and not why.** A loop's own ask and an ask from outside look alike,
   so the guard against loops stops real frames and lets a real loop run. Focus has the same fault: it is compared
   with the wrong moment. (UI-1, UI-2, FLOW-3)
3. **A duty of every window sits on one host**, so the headless hosts skip it. (H-1, FLOW-1)
4. **A gesture keeps what it latched while the thing it was measured on changes**: its scale, its extent, its
   disabled flag, its split. (FLOW-1, FLOW-2, TW-3, SPL-1, DCK-2)
5. **A key or a click is read against the wrong state.** A repeat counts as a press, a key behind a click goes to
   the old focus, and on macOS the character Option composed counts as the key. (OVL-1, IN-1, IN-3, IN-4, IN-5,
   PRM-1, TAB-1)
6. **Text is kept by age where the question is presence.** The shapes of text that stands still on screen expire
   under it, and the next whole repaint shapes the page from source. (COST-1)
7. **A px tolerance is applied to values that are not px**: a scale, and points no fit has mapped yet. A moved
   shape hashes alike and is not repainted. (SCN-1, S1, S2)
8. **Damage under a backdrop trusts this frame's paint order** for what lay under it last frame. (DMG-1, DMG-2;
   DMG-3 is why no test saw it)
9. **One fold is written twice**: a grid's measure against its intrinsic size, a stack's size against its floor,
   a line's width against the width cosmic wraps by. (LAY-2, LAY-4, TXT-1)
10. **"One corner a quadrant" holds only up to half a side**, which the CSS fit of the radii does not promise.
    (PIPE-1, PIPE-2)
11. **A field, a picker, a scroll or a tooltip keeps state past what it was true for**: an untouched draft, a
    followed caret, an offset on an axis that no longer pans, a bubble that is gone. (TW-1, TW-2, TW-4, REC-1,
    SCR-1, SCR-2, DCK-1, DCK-3, OVL-2, OVL-5)
12. **A limit is filled past, or answered with a part as the whole.** (ATL-1, ATL-3, TXT-3, DEV-5)

What is left is local: a wrong value at one site, a comment that states what the code no longer does, a bench or a
test that does not reach what its name says.

## Data structures

Each type the target adds or changes, by the root cause it removes. Types named without a declaration stay.

### The end of the loop and the device

```rust
// host/winit/loop_next.rs (new)
/// What the event loop does after `about_to_wait`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoopNext { Exit, Again, Until(Instant), Wait }

impl LoopNext {
    /// `Exit` polls: winit's Windows loop waits by the control flow once more before it reads the exit.
    pub(super) const fn control_flow(self) -> ControlFlow;
    /// Sets the control flow, then calls `exit()` for `Exit`.
    pub(super) fn apply(self, event_loop: &ActiveEventLoop);
}

// host/winit/runtime.rs
pub(super) fn schedule(&self, now: Instant) -> LoopNext;   // Until or Wait; no event loop
```

```rust
// host/winit/mod.rs
enum HostPhase<T: 'static> {
    Bootstrap(Bootstrap<T>),
    Running(Box<WinitRuntime<T>>),
    /// The loop ends with this: a failure, or a quit before the first window.
    Ended(Result<(), WinitHostError>),          // was Failed(WinitHostError)
}
```

*`LoopNext::apply` is the one caller of `ActiveEventLoop::exit`*, which `clippy.toml` refuses elsewhere, so an exit
that leaves a blocking control flow cannot be written. A failure and a quit before the first window set
`HostPhase::Ended` and call nothing. `about_to_wait` computes one value: `Ended` and no windows give `Exit`,
windows drained in this call `Again`, `Bootstrap` `Wait`, else `schedule`.

```rust
// host/winit/recovery_backoff.rs
/// New devices the host attaches inside [`RECOVERY_SPAN`]: with the loss that ends the last, 4 resets, below the
/// 5 in 60 s after which Windows crashes the computer (`TdrLimitCount`, `TdrLimitTime`).
const RECOVERIES_MAX: usize = 3;
const RECOVERY_SPAN: Duration = Duration::from_secs(60);

pub(super) struct RecoveryBackoff {
    failing: Option<Failing>,
    /// When the last devices were attached, the oldest first.
    attached: [Option<Instant>; RECOVERIES_MAX],
}
impl RecoveryBackoff {
    /// Note a device attached at `now`, whether it holds or is lost again at once: each loss is a reset.
    pub(super) fn note_attached(&mut self, now: Instant);
    /// Whether as many devices as a span may take were all attached inside it.
    pub(super) fn keeps_losing(&self, now: Instant) -> bool;
    /// `Any` on the attempt that ends the wait, `Gpu` before it.
    pub(super) fn floor(&self, now: Instant) -> DeviceFloor;
}

// gpu/device/device_floor.rs (new)
/// The least device a search may settle on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeviceFloor { Gpu, Any }

// gpu/device/gpu.rs
impl Gpu {
    /// Run `call`, and give back the validation error it raised, which else is a caller's bug and panics: for a
    /// call the platform may refuse. `None` on a lost device.
    pub(crate) fn refusal_of(&self, call: impl FnOnce()) -> Option<wgpu::Error>;
}

// host/realtime_clock.rs
pub(crate) fn at(&self, now: Instant) -> Duration;   // `now()` delegates to it
```

*`RecoveryBackoff` bounds the devices a minute takes*, not only the failed attaches; the array's length is the
bound. `succeeded` stays as it is and ends the failures alone.
*`refusal_of` is the one place a platform's refusal is not a panic.*

### Why a frame runs

```rust
// ui/frame_runtime/frame_cause.rs (new)
/// What asks for a frame, the weaker first. No ask is `None` of an `Option`, which orders below both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FrameCause {
    /// A frame before it left a relayout or a hover unsettled.
    Carried,
    /// Anything else: input, a wake, a resize, an animation, the app.
    Driven,
}

// ui/frame_runtime/mod.rs: FrameRuntime
asked: Option<FrameCause>,      // was `repaint_requested: bool`
followed: Option<FrameCause>,   // was `follow_requested: bool`
pub(super) const fn request_repaint(&mut self);                 // asked = Some(Driven)
fn carry(&mut self);                                            // asked = asked.max(Some(Carried))
pub(crate) fn request_follow(&mut self, cause: FrameCause);     // keeps the stronger
pub(super) const fn repaint_requested(&self) -> bool;           // asked.is_some()

// FramePlan::FullRecord, RecordedFrame
leads: Option<FrameCause>,      // was `bool`; None: no window follows. `RanFrame::leads` too

// host/winit/window_set/mod.rs
trait Paced { fn follow(&mut self, cause: FrameCause); /* the rest as it is */ }
pub(super) fn run(&mut self, slot: WindowSlot, frame: impl FnOnce(&mut W) -> Option<FrameCause>);
```

*An ask carries its cause to the frame it brings and to the windows that follow that frame.* `driven` is set by a
`Driven` ask or follow, input, a close, a due record wake, or a display that changed; `comes_anyway` is
`driven || asked == Some(Driven)`. `carry_relayout` and `carry_hover` call `carry` themselves, so their callers no
longer ask. A frame leads with its own cause, or with `Driven` where neither an ask nor a follow brought it; one that only
follows leads `None`, one that moved an image `Driven`. A follow of a carried frame is `Carried` and resets no
count, so two windows cannot keep each other running.

```rust
// input/focus.rs
struct Focus {
    /// The focus the pass recording now found, and whether its ring was up.
    read: Option<(WidgetId, bool)>,
    ..
}
pub(super) fn begin_pass(&mut self);                                // at the end of `Input::pre_record`
pub(super) fn reconcile(&mut self, cascade: &Cascade) -> bool;      // shown() != read

// host/headless_window.rs
/// Ask for a frame where the one that ran loaded a font or an effect, as `WinitRuntime::repaint_on_shared_change`
/// does for every window.
fn follow_loads(&mut self, before: LoadEpochs, recorded: &mut RecordedFrame);
```

*`Focus::read` is the twin of `Input::hover_read`.* `LoadEpochs` and `load_epochs` lose their `cfg` gates.

### Keys and clicks

```rust
// input/mod.rs, in place of `class_pressed_at`; `Ui::class_pressed_as` becomes `class_struck_as`
/// Whether a key of `class` went down this frame, OS repeats left out, granted to `reader`.
pub(crate) fn class_struck_at(&mut self, reader: KeyReader, class: KeyClass) -> bool;

// input/input_queue/mod.rs: InputQueue
/// A click or a drag's end landed this frame: the app may move the focus as it answers, so keys wait.
acted: bool,
pub(super) const fn note_action(&mut self);
/// Presses no move has taken past their drag threshold yet, held presses among them, each where it came in.
open: [Option<PressOrigin>; PointerButton::COUNT],
/// Note `event` as it arrives, applied or held: a press opens its button at the pointer's place, and a release, a
/// cancel, a lost surface or a move past the threshold closes it. Whether `event` is such a move.
pub(super) fn note_arrival(&mut self, event: &InputEvent<'_>, live: Option<Vec2>) -> bool;
/// HeldEvent: the move took a press past its threshold, so a later move does not replace it.
crossed: bool,

// input/input_queue/mod.rs
#[derive(Clone, Copy, Debug)]
struct PressOrigin { pos: Vec2, threshold: f32 }

// host/winit/input/mod.rs: KeyDownFacts
/// The layout's key with no modifier applied (`KeyEventExtModifierSupplement::key_without_modifiers`).
unmodified: &'a WinitKey,
fn key_down(facts: KeyDownFacts<'_>, modifiers: ModifiersState, platform: Platform) -> Option<Press<'_>>;

// input/mod.rs
enum TraversalMove { Step(TabDir), End(TabEnd) }
struct Traversal { domain: TabDomain, to: TraversalMove }
```

*`acted` holds later keys a frame*, as `command_key` does for a command; `next_frame` clears it. *`open` is told at
arrival alone*, once an event, so a press that is itself held behind a click keeps its crossing move too. The queue
keeps at most one more event a press, so `MAX_HELD`'s reasoning stands.

### Gestures

```rust
// cascade
pub(crate) fn shows(&self, id: WidgetId) -> bool;   // recorded, and in no hidden or collapsed subtree
// EntryRow gains `invisible: bool` beside `disabled`; the row stays 32 bytes

// input/mod.rs, input/capture.rs
impl Input {
    /// The arranged layout went from `from` to `to` physical px a logical one: every position kept in logical px
    /// is said again in the new ones.
    pub(crate) fn restate_scale(&mut self, from: f32, to: f32);
    /// The scale the arranged layout and every kept position are in; `None` before the first layout, which restates
    /// nothing. In place of `WindowFrames::laid_out_scale`.
    pub(crate) fn arranged_scale(&self) -> Option<f32>;
}
impl Capture {
    /// A press not latched yet, and the press run, move with the pointer: no travel was made.
    fn restate(&mut self, ratio: f32);
}

// widgets/drag_value/mod.rs
struct Scrub {
    origin: Num,
    speed: f64,
    travel: f32,
    /// What the drag's own travel lacks after a change of scale in mid-drag.
    carried: f32,
    /// The scale `travel` was read at.
    scale: f32,
}

// widgets/splitter/mod.rs
struct SplitterState {
    /// The split this records, for an owner whose ids can pass to another one.
    of: Option<ContentHash>,
    drag: Option<SeamDrag>,
    sync: Option<PendingSync>,
}
pub(crate) fn split_key(self, key: ContentHash) -> Self;    // Splitter; a row kept under another key reads as none
```

*A kept position is always in the arranged layout's px*: `WindowFrames::post_record` calls `restate_scale` right
after `cascade.run`, on every host, where the scale of the cascade's key moved. `Window` loses `PointerAnchor`,
`note_pointer` and `resync_pointer`, and the translator its `PointerTrace`. A latched drag's origin is not
restated. *A gesture ends when its widget is hidden*, as focus does.
`press_fraction` answers `None` where the widget's rect is empty on an axis, not where the knob leaves no travel: a
slider's knob is as tall as the slider, so its `y` never has any.

### Text kept by presence

```rust
// text/cosmic/shaped_buffer_cache.rs: ShapedBufferCache
/// How many reuse rows answer through each key.
held: FxHashMap<TextShapeKey, u32>,
pub(super) fn hold(&mut self, key: TextShapeKey);        // a row begins to answer through `key`
pub(super) fn supersede(&mut self, key: TextShapeKey);   // a row moved on: one holder less, demoted at none
pub(super) fn release(&mut self, key: TextShapeKey);     // the widget left: one holder less, the window as today

// text/cosmic/cache_entry.rs: CacheEntry
/// Read since it was inserted, as a run that painted is.
rendered: bool,
```

*A shaped buffer that painted and that a recorded widget still answers through does not expire*: `tick_frame` files
a due entry again while it is `rendered` and held. The age windows serve only what no row holds. A `TextSystem`
row holds at most three keys (root, `natural`, `wrap`) and gives one up where it moves; `sync_fonts` releases
the keys of each row it drops, as a dropped `TextSystem` does its own: the count is over every window's rows, so no
window clears it. A debug check that `held` is empty once every
`TextSystem` is gone enforces the pairing.

```rust
// text/cosmic/raster_limits.rs (new)
/// The largest raster each format's holder takes, px an edge.
pub(crate) struct RasterEdgeMax { mask: u32, color: u32 }
pub(crate) enum RasterOutcome<'a> { Image(RasterImage<'a>), Nothing, Oversized(UVec2) }
fn rasterize_glyph(&mut self, key: GlyphRasterKey, edge_max: RasterEdgeMax) -> RasterOutcome<'_>;   // CosmicMeasure
```

*The size is refused before the fill*, by the limit of whoever holds the pixels. The public
`TextGlyphs::rasterize` passes `MAX_MASK_EDGE` for both and keeps its signature.

### Fields and the picker

```rust
// widgets/text_edit: TextEditState
/// A buffered field's draft holds an edit of this session; until it does, it follows the current value.
draft_edited: bool,
/// One run of typed presses, joined before it is inserted.
typed: String,
/// Whether the session the field `id` held in its last pass is over and its commit is due.
pub(crate) fn session_ending(ui: &Ui, id: WidgetId) -> bool;    // TextEdit<'static>

// widgets/text_edit/view_state.rs: `last_followed_caret` becomes `followed: Option<Followed>`
/// Where the view last brought the caret into sight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Followed {
    caret: TextPos,
    viewport: Size,
    /// The offset it left, after the clamp: another one now is the wheel's, which stands.
    offset: Vec2,
}

// widgets/color_picker/mod.rs: PickerState
/// What a live gesture has written and no commit settled yet.
working: Option<Settled>,
```

### Damage, hashes, layout

```rust
// damage/backdrop_walk.rs: BackdropWalk
/// Paint order moved this frame, so no rect's place says what it was under before.
reordered: bool,
pub(super) const fn note_reorder(&mut self);        // cleared in `next_keys`
/// The farthest a backdrop of this frame reads past its rect, screen px; 0 with none.
pub(super) const fn reach(&self) -> f32;

// damage/inverted_overlaps/mod.rs
pub(crate) fn is_inverted(matched: &[Option<NonMaxU32>]) -> bool;   // from RowMatcher::has_order_inversion
pub(crate) fn push(&mut self, out: &mut Vec<Rect>, matched: &[Option<NonMaxU32>], reach: f32);
// damage/root_order.rs
pub(super) fn diff(&mut self, ..) -> bool;          // whether two roots flipped

// layout/drivers/grid
impl GridAxis<'_> {
    /// Raise track `i` to hold `need`, no further than its `max`; a Fixed track holds its own.
    fn raise(self, i: usize, need: f32, extents: &mut [f32]);
    /// Raise each track's most to its least, as the solve does.
    fn settle(self, min: &[f32], max: &mut [f32]);
}

// primitives/math/domain
/// `v` radians wrapped into one turn, `0..=2π`, through f64, so many turns do not add up f32 τ's error.
pub(crate) fn one_turn(v: f32) -> f32;
```

*Once paint order moved, each raw rect counts as before every backdrop*, so a stale capture cannot survive: the
cost is one capture more on that frame. *`GridAxis` holds the one fold of a cell into its track's range*; measure
and intrinsic both call it.

### Rounded shapes

```wgsl
// primitives/wgsl/sdf.wgsl, in place of palantir_sdf_rounded_box_centered
fn palantir_sdf_rounded_rect(p: vec2<f32>, size: vec2<f32>, radius: vec4<f32>) -> f32 {
    let far = size - p;
    let qx = radius - vec4<f32>(p.x, far.x, far.x, p.x);
    let qy = radius - vec4<f32>(p.y, p.y, far.y, far.y);
    let edge = max(max(-p.x, -far.x), max(-p.y, -far.y));
    let arcs = select(vec4<f32>(edge), sqrt(qx * qx + qy * qy) - radius, min(qx, qy) > vec4<f32>(0.0));
    return max(edge, max(max(arcs.x, arcs.y), max(arcs.z, arcs.w)));
}

// primitives/wgsl/shape_template.wgsl
/// The deep point of corner `j`: where the offsets of its two edges meet the offset arcs beside it.
fn palantir_corner_deep(s: PalantirShape, j: u32, depth: f32) -> vec2<f32>
```

```rust
// renderer/render_buffer/shape_header.rs
/// The deepest any point lies inside a box of `size` with `radii` fitted: inside its edges and its arcs.
pub(crate) fn box_inradius(size: Size, radii: Corners) -> f32;      // was the edges alone
```

*A corner's arc counts where the point lies in its square, and the distance is the largest of the edges' and the
arcs'.* Two opposite squares may overlap, so it is a maximum and not a pick. `RoundedClip::distance` takes the same
steps in the same order, which `the_cpu_distance_follows_the_shader` holds. In the template, for a sharp corner `j`
beside a corner `i` with `r_i >= depth`, `r_j < depth` and `r_i + depth > side`: `R = r_i - depth`,
`f = side_ij - r_i - depth`, `sag = R - sqrt(max(R² - f², 0))`, and `deep(j)` is today's point less
`sag · normal(ij)`, summed over both neighbours. The end of `i`'s inner chain that faces `j` *is* `deep(j)`, so ring,
band and interior share their vertices.

*Here `depth` is `min(border_width + AA_HALF_WIDTH, inradius)` for every point of the inner outline*, taken once at the
top of `palantir_template_vertex`: past half the shorter side `f² > R²`, and the point would be no number. The inradius
counts the arcs, else a border wider than it draws the interior inside out. For a box it is the least of
`min(w, h) / 2`; for each corner of radius `r`, with `a = w - r`, `b = h - r`, `s = a + b - r`, the root
`s + sqrt(s² - (a² + b² - r²))` where its circle's center lies in the corner's square; and for two opposite corners
whose squares overlap, `(r₁ + r₂ - |c₁c₂|) / 2`. A box with no radius past half its shorter side skips the last two.

### Containers and overlays

```rust
// widgets/dock/dock_view.rs
/// The body of `tab` in the dock `dock`; its widgets' state is the tab's own.
fn body_id(dock: WidgetId, tab: impl DockTab) -> WidgetId;
// widgets/dock/dock_state.rs
/// [`Self::can_split`] as `tab` leaves its pane: a lone tab's pane goes, and the split over it.
pub(crate) fn can_split_with(&self, tab: T, group: TabGroupId) -> bool;
fn depth_below(&self, idx: NodeIdx, id: TabGroupId, gone: Option<TabGroupId>) -> Option<u32>;

// scene/scrollbars_def.rs: ScrollBounds
/// Whether an offset leaves content that has a size wholly out of view on an axis.
pub(crate) fn strands(self, offset: Vec2, zoom: f32) -> bool;
// widgets/scroll/scroll_state.rs
pub(super) fn coerce_axes(&mut self, axes: ScrollAxes);             // an axis not panned holds no offset
pub(super) fn recover_stranded(&mut self, bounds: ScrollBounds);    // into zoom_rubber_band_bounds
// ui/layout_reads.rs: ScrollHold
pub(crate) band: ZoomBand,      // what the offset may pass its bounds by; the settled scroll's is none

// widgets/tooltip/mod.rs
enum LastTooltip { Shown(WidgetId /* the bubble */), .. }
```

### GPU memory and timing

```rust
// gpu/resource/wgpu_image_store.rs: AttachedStore
/// Bytes handed to the queue since a submit; wgpu keeps their staging until one.
unsubmitted_bytes: u64,
/// After a frame's submit, which took the writes with it.
pub(crate) fn note_submitted(&self);                // WgpuImageStore
// image_registry/image_store.rs: ImageStore
fn open_frame(&self, frame: u64);                   // was advance_streams

// gpu/raster/raster_pass.rs
pub(crate) fn purge(&mut self);                     // RasterPass: drops the upload buffer's capacity

// gpu/frame/gpu_timings/query_tracer/mod.rs: FrameRecord
/// The breaks whose times publish; `None` when the frame had more than `MAX_TIMED_BREAKS`.
const fn backdrop_breaks(&self) -> Option<u32>;
```

*What a frame staged is submitted by the next display frame, whoever wrote it.* The submit comes before the streams
are pumped, so a band goes with the frame's own submit and a streaming app that paints makes no second one.

### Public surface

```rust
// shape/paint_animation/mod.rs
pub enum PaintRepeat {
    Forever { started_at: Duration },       // the default, at zero
    Once { started_at: Duration },
    Settle { started_at: Duration, after: Duration },
    Held,
}
pub struct PaintTiming { pub period: Duration, pub repeat: PaintRepeat, pub steps: PaintSteps }

// primitives/brush/gradient
pub struct RadialGeometry { pub center: Vec2, pub radius: Vec2, pub spread: Spread }
pub struct Gradient { pub geometry: GradientGeometry, pub ramp: ColorRamp }
impl RadialGeometry { pub const fn with_spread(self, spread: Spread) -> Self; }

// driver/error.rs; both enums are #[non_exhaustive]
LocateError::NotFinite { locator: String }
PlayError::NotFinite

// window/window_geometry.rs, window/window_placement.rs
#[derive(Serialize, Deserialize)]           // deny_unknown_fields; WindowGeometry through a mirror
pub struct WindowGeometry { .. }            // that refuses a size not positive on both axes
```

*A repeat that needs a start holds it, and a spread sits on the one kind that has an outside.*

## Ownership graph

One thread owns every frame, and no lock is taken in it. `(new)` marks what the target adds, `(gone)` what it
removes, `(changed)` a type declared above. A line without a mark is as it stands.

```text
main thread
WinitHost<T>
├─ owns EventLoop<UserEvent<T>>
└─ owns HostDriver<T>                            each `about_to_wait` ends in one LoopNext (new), a value
   ├─ handle HostHandle<T>
   │  ├─ channel EventLoopProxy → main thread    winit's queue; Repaint held to one a window by WakeLatch
   │  └─ shared Arc<FrameLog { Mutex, Condvar }>
   └─ owns HostPhase<T> = Bootstrap | Running(Box<WinitRuntime<T>>) | Ended(Result) (changed)
      └─ WinitRuntime<T>
         ├─ owns T, the app
         ├─ owns SurfaceManager ─ shared Arc<dyn InstanceDisplay>; owns the wgpu instance and adapter
         ├─ owns HostCore
         │  ├─ owns HostCpu
         │  │  ├─ shared UiResources = Rc<SharedResources>         the other holders: each window's Ui
         │  │  │  ├─ owns TextShaper ─ shared Rc<{ RefCell<ShaperInner>, Cell epoch }>
         │  │  │  │  └─ CosmicMeasure
         │  │  │  │     ├─ owns FontSystem, GlyphRaster; shared FamilyKeys
         │  │  │  │     └─ owns ShapedBufferCache (changed) { entries, held (new), ShapeStore, wheel, pool }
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
         │        ├─ owns CutoutPlacements, Backdrops            handle AtlasHandle → AtlasPool
         │        ├─ owns TextBackend, IconBackend { RasterPass (changed) }
         │        ├─ owns UploadStaging, DisplayFrames, FramePasses, pipelines, WgpuEffectStore, GpuViewTargets
         │        └─ shared Rc<WgpuImageStore { RefCell<Option<AttachedStore (changed)>> }>
         ├─ owns RecoveryBackoff (changed), WindowCommands, LoadEpochs
         ├─ owns WindowSet(Vec<Window>)
         │  └─ Window
         │     ├─ shared Arc<WinitWindow>                        the wgpu surface is the other holder
         │     ├─ owns WindowSurface, FramePace, PresentSchedule, Visibility, SystemFacts, AppliedLevels
         │     ├─ owns Translator, RealtimeClock, RemoteEnd
         │     ├─ owns PointerAnchor (gone)
         │     └─ owns WindowFrames
         │        ├─ owns Ui
         │        │  ├─ owns Forest { a Tree a plane, RecordStore ─ shared FamilyKeys, SeenIds }
         │        │  ├─ owns WindowTheme { ThemePair, ThemeTransition } ─ shared Rc<Theme>
         │        │  ├─ owns Memory { StateMap, AnimationMap, GpuViews ─ shared GpuPaintRef }
         │        │  │  └─ StateMap rows (changed): TextEditState, PickerState, DragValueState { Scrub },
         │        │  │     SplitterState, ScrollState, LastTooltip
         │        │  ├─ owns Input { Arranged { Layout, Cascade }, Pointer { [Capture; 3] }, Keyboard, Ime,
         │        │  │              Focus (changed), Scopes, Policies, Watches,
         │        │  │              InputQueue (changed; at most 1024 events) }
         │        │  ├─ owns FrameRuntime (changed) { asked, followed: Option<FrameCause>,
         │        │  │                                Wakes, RecordBaseline }
         │        │  ├─ owns LayoutReads, OverlayStack, HostSeam ─ shared Waker(Arc<dyn Fn>)
         │        │  └─ shared UiResources
         │        ├─ owns LayoutEngine { LayoutScratch, MeasureCache, TextSystem ─ shared TextShaper }
         │        │         handle TextShapeKey → ShapedBufferCache::held, given up by the row that took it (new)
         │        ├─ owns CascadeEngine, DamageEngine { BackdropWalk (changed), RootOrder, InvertedOverlaps }
         │        ├─ owns BackdropCaptures, DamageBase, OverlayMarks, TargetKey
         │        └─ owns RenderStream { Backbuffer, 2 canvases, CutoutPlan, GpuTimings (changed) }
         └─ owns SystemFollow ─ owns SystemWatch ─ the platform threads below

OffscreenHost { HeadlessWindow, HostDevice, HostTime }
Harness { HeadlessWindow, HarnessPaint: Cpu | Gpu { OwnedTarget, HostDevice }, held presses, time, WindowLog }
└─ HeadlessWindow { HostCpu, WindowFrames, shared Arc<WakeSignal>, WindowCommands, SystemPreferences }

held by the app
└─ ImageHandle ─ shared Rc<ImageToken>; IconSet ─ shared Rc<IconSetToken>; Clipboard; TextShaper;
   Rc<Theme>; Rc<RefCell<dyn GpuPaint>>; Waker; HostHandle; Remote

for one call, borrowed and dropped
└─ BuildCtx, PaintJob, FramePainter, LayoutPass, IntrinsicPass, PlaneWalk, ComposeSession, Widget, Editor,
   InputPass, HarnessSession, the RefusalScope inside `Gpu::refusal_of`

threads
├─ palantir-fonts    owns FontScan; hands its FontSystem back through join, before the first record
├─ palantir-system   Linux: shared Arc<Stop>, ends itself. Windows: shared Arc<Handoff<u32>>, joined in drop,
│                    channel QueryEvent → itself, from the query window, each reply and the watch
├─ palantir-power    macOS: shared Retained<PowerSaverObserver>, joined in drop
└─ app threads       hold HostHandle, Remote, Waker; each reaches the main thread through EventLoopProxy alone,
                     and an answer comes back over sync_channel(1), with a time limit
```

The target adds no counted pointer, cell, lock or thread. `held` counts rows a key, not holders of a buffer.

### Every shared case in shipped code

Searched by text for `Rc`, `Arc`, `Weak`, `RefCell`, `Cell`, `OnceCell`, `Mutex`, `RwLock`, `Condvar`,
`OnceLock`, `LazyLock`, atomics, `static`, `Retained` and channels, tests and benches left out. There is no
`Weak`, `RwLock` or `OnceCell`, and no cycle of counted pointers. Every case stays.

#### One thread

| Case | Holders | Why no single owner can exist |
|---|---|---|
| `Rc<SharedResources>`, `ui/resources/mod.rs:31` | `HostCpu`, each window's `Ui` | `ui()` is public between frames and reads it; lending it puts a lifetime on every widget signature, an app's own too |
| 8 `Cell`s, `ui/resources/app_settings.rs:21-37`; 2, `ui/resources/shared_device.rs:10` | inside the above | N windows write one setting; `Copy` values, so no borrow can panic |
| `RefCell<Vec<WindowToken>>`, `window/window_directory/mod.rs:14` | same | each window adds and removes itself; a borrow lasts one call |
| `RefCell<Effects>`, `Cell` epoch, `effect/effect_registry.rs:34,37` | same | lent to the backend, with no `Rc` of its own |
| `Rc<dyn ImageStore>`, `Rc<WgpuImageStore>`, `image_registry/mod.rs:31`, `host/host_device.rs:38`, `gpu/wgpu_backend/mod.rs:139` | registry, backend, its spec | a handle's drop frees its texture from app code; the spec's share outlives a lost device |
| `RefCell<Option<AttachedStore>>`, `gpu/resource/wgpu_image_store.rs:34` | the store | never held while app code runs |
| `Rc<RegistryInner>`, `image_registry/mod.rs` | registry, each token | the epoch is written by an update and a token's drop, and read by each window |
| `Rc<ImageToken>`, `image_registry/image_handle.rs:18` | the app's clones | the last drop frees the texture |
| `Rc<Cell<u32>>` generation, `image_handle.rs:27`, `wgpu_image_store.rs:70` | token, its running stream | both count it, on different events |
| `Rc<IconSetToken>`, `Rc<IconTable>`, `Rc<RefCell<Inner>>`, `icons/icon_set.rs:21`, `icons/icon_registry/mod.rs:16-74` | the app's clones, the registry, the icon backend | the last drop queues the slot; the table is read with no registry borrow held |
| `Rc<Shared>`, `text/shaper.rs:27` | resources, layout, text backend, the app, a second host | public, and two hosts may share one font database |
| `Rc<RefCell<Table>>`, `text/family_keys.rs:31` | the shaper, each record store | one intern table with N writers |
| `Rc<Theme>`, `ui/theme_pair.rs:11`, `ui/theme_transition.rs:19-30`, one clone in each themed `show` | the window's pair, a transition, the app, a widget for one `show` | about 28 KiB, read while `&mut Ui` records; written through `make_mut` alone |
| `Rc<RefCell<dyn GpuPaint>>`, `gpu/gpu_paint/gpu_paint_ref.rs:11` | the app, the view's row | the app owns the painter, the host calls it after `record` returned |
| `Rc<RefCell<ClipboardState>>`, `clipboard/mod.rs:20` | resources, the app's handles | a borrow lasts one call |
| `TestOnly<Cell<u32>>`, two in the composer | counters | zero-sized outside tests |
| `Rc<RefCell<Cube>>`, `ps/src/pages/gpu_view.rs` | the page's state row, its `GpuView` | the shape `GpuView` asks for |

#### Across threads

| Case | Holders | Verdict |
|---|---|---|
| `Arc<dyn Fn>`, `window/waker.rs:14` | `Ui`, app workers | keep: outlives a window on any thread |
| `Arc<AtomicBool>`, `host/winit/wake_latch.rs:11` | waker, the event in flight | keep: lowered before the frame it wakes, so no ask is lost |
| `Arc<WakeSignal { Mutex, Condvar }>`, `host/headless_window.rs:39` | headless window, its wakers | keep: a predicate loop under one lock |
| `Arc<FrameLog { Mutex, Condvar }>`, `host/winit/handle.rs:23` | handles, remotes | keep: cleared as `run` ends, so no waiter hangs |
| `sync_channel(1)` with `Arc<AtomicBool>` given up, `host/winit/user_event.rs:99,102` | one ask | keep: one answer, never blocks the main thread |
| `sync_channel(1)`, `host/winit/system_follow.rs` | the first report | keep: waits 100 ms at most |
| `Mutex<DesktopSettings>`, `desktop_watch.rs:105`; `Mutex<()>`, `macos.rs:166` | an observer and its caller | keep: held through a report on purpose, for its order |
| `Retained<NSApplication>`, `Retained<DesktopObserver>`, `desktop_watch.rs:35-36` | the watch, AppKit | keep: removed on drop |
| `Arc<Stop>`, `linux.rs:106`; `Arc<Handoff<u32>>`, `platform/windows.rs:211` | a watch and its thread | keep: one lock each, the wake happens outside it |
| `Arc<Mutex<Asked>>`, `platform/session_end.rs:131` | the reply to one session-end ask, the future that waits for it | keep: the reply runs on the main thread, the future on `palantir-system` |
| `mpsc` channel of `QueryEvent`, `platform/windows.rs:214,280`; `Cell<u32>` ask number, `platform/windows.rs:489-493` | the watch, the window procedure, the reply | keep: an answer may land after its time is up, and the stop must end the wait too. Unbounded by type; one event an ask and one stop |
| raw `GWLP_USERDATA` pointer to `OnQuery`, `platform/windows.rs:341,592` | the hidden window | keep: the value outlives the window on that stack |
| `Retained<PowerSaverObserver>`, `macos.rs` | watch, the notification center's thread | keep: joined in drop |
| `Retained<QuitObserver>` | `QuitRequests`; the event manager holds it unretained | keep: one owner holds the only share |
| `Arc<AtomicBool>`, `gpu/device/device_health.rs:11` | each `Gpu`, wgpu's callbacks | keep: wgpu wants `'static + Send` |
| `Arc<AtomicU32>`, `gpu/resource/map_state.rs:23`; `Arc<AtomicBool>`, `gpu/frame/gpu_timings/query_tracer/mod.rs:94` | a buffer or a slot, its map callback | keep, same reason |
| `Arc<dyn InstanceDisplay>`, `gpu/surface/surface_manager/mod.rs:47` | the manager, each wgpu instance | keep: recovery opens a new instance on it |
| `Arc<WinitWindow>`, `host/winit/window/mod.rs:117`, `native.rs:52` | `Window`, its wgpu surface | keep: the safe `Surface<'static>` needs it, and `retire` asserts the last share |
| `Arc` font bytes and `Source::SharedFile` mappings, `text/font_scope.rs:43,187`, `text/cosmic/mod.rs:249` | fontdb | keep: the shape `fontdb::Source` takes |
| `Arc<ThreadWaker>`, `common/executor.rs:14` | `block_on`, wgpu's futures | keep: `std::task::Wake`'s shape |
| `Arc<AtomicU16>`, `ps/src/job.rs` | the job's worker, the page | keep: the worker writes, the frame reads |

#### Statics

`IdCounter` for texture ids and text epochs, as a handle carried to another host must not collide; the checked
stock effects in a `LazyLock`; Tracy's frame names and `CLAIMED` under its feature; one `extern` of libdispatch.
All stay.

## Call graph

Each entry point the target touches, through the target's functions. `◄` marks a call that is new or moved.
`[I/O]` marks device or system work.

```text
HostDriver::about_to_wait(&ActiveEventLoop)                                   host/winit/mod.rs
├─ Ended, or no window left                 → LoopNext::Exit ◄
├─ WinitRuntime::drain_window_requests      → LoopNext::Again where the last window went ◄
├─ WinitRuntime::repaint_on_shared_change   → Paced::follow(FrameCause::Driven) on each window ◄
├─ WinitRuntime::schedule(&self, Instant) -> LoopNext ◄                       host/winit/runtime.rs
└─ LoopNext::apply(self, &ActiveEventLoop) ◄                                  host/winit/loop_next.rs

WinitRuntime::draw(slot, FrameTurn) -> Result<(), WinitHostError>             host/winit/runtime.rs
├─ recover(&mut self) -> Result<(), WinitHostError>                           [I/O: GPU]
│  ├─ RecoveryBackoff::keeps_losing(Instant) → Err(DeviceKeptLost) ◄
│  ├─ attach_new_device → SurfaceManager::reopen(.., DeviceFloor) ◄ → HostDevice::attach
│  ├─ RecoveryBackoff::note_attached(Instant) ◄, before the device's health is read
│  └─ RecoveryBackoff::succeeded() | failed(Instant)
└─ WindowSet::run(slot, |window| -> Option<FrameCause>) ◄                          host/winit/window_set
   ├─ Window::frame
   │  ├─ WindowSurface::prepare(&Gpu) -> Prepared                             [I/O: GPU]
   │  │  └─ Gpu::refusal_of(|| surface.configure(..)) -> Option<wgpu::Error> ◄   refused: release, so the
   │  │                                                                       acquire reads Lost and is renewed
   │  ├─ let now = Instant::now(): Visibility::restart(now), RealtimeClock::at(now) ◄
   │  ├─ HostDevice::frame → "One frame"
   │  └─ present
   └─ Paced::follow(cause) on each other window, where leads is Some(cause) ◄

HeadlessWindow::record_frame | paint_frame                                    host/headless_window.rs
├─ UiResources::load_epochs() -> LoadEpochs ◄
├─ WindowFrames::record → "One frame"
└─ follow_loads(before, &mut RecordedFrame) ◄

One frame                                                                     ui/window_frames/mod.rs
WindowFrames::frame(FrameStamp, &mut impl App) -> RecordedFrame { leads: Option<FrameCause>, .. }
├─ open_frame -> FramePlan
│  ├─ ImageRegistry::open_frame(frame) → WgpuImageStore::open_frame           [I/O: GPU]
│  │    submit where unsubmitted_bytes > 0, then pump the streams ◄
│  └─ FrameRuntime::take_frame_plan: takes asked, followed; sets driven ◄
├─ record_frame
│  ├─ record_pass
│  │  ├─ Input::pre_record → Scopes, traverse_focus, Focus::begin_pass ◄
│  │  ├─ App::record(token, &mut Ui)
│  │  └─ post_record
│  │     ├─ Forest::post_record, LayoutEngine::run, CascadeEngine::run
│  │     ├─ Input::restate_scale(from, to), where the scale moved ◄
│  │     └─ LayoutReads::is_stale → request_relayout
│  ├─ FrameRuntime::carry_relayout → carry ◄
│  └─ finalize_frame
│     ├─ Input::settle(&mut self) -> bool: evict where !Cascade::shows ◄, Focus::reconcile against read ◄
│     └─ FrameRuntime::carry_hover → carry ◄
└─ close_frame
   ├─ WindowTheme::take_replaced → EffectRegistry::want, want_material ◄ (from open_frame)
   ├─ DamageEngine::compute → "Damage"
   └─ Input::admit_held

An input event                                                                input/mod.rs
Input::on_input(InputEvent, double_click, now) -> InputDelta
├─ InputQueue::note_arrival(&event, pointer) -> bool ◄
├─ InputQueue::admits(&event): a key waits while acted ◄, a leave behind a delta waits ◄
│  └─ else InputQueue::defer(event, now): a crossed move is not merged over ◄
└─ apply
   ├─ on_pointer_released | cut_gesture → InputQueue::note_action() ◄
   └─ on_key_down ← Translator ← key_down(KeyDownFacts { unmodified, .. }) ◄  host/winit/input

A key that activates                                                          widget_core/widget
Widget::activation_response(&mut Ui) → Ui::class_struck_as → Input::class_struck_at ◄

A run of text                                                                 text/
LayoutPass::shape_text_runs → TextSystem::measure
├─ refresh → ShapedBufferCache::hold(root) ◄, retire → supersede
├─ BoundSlot::resolve → hold(bound) ◄, release → supersede
└─ CosmicMeasure::resolve → shape_wrapped | shape_truncated → ShapedGeometry::of (by LayoutRun::line_w) ◄
TextSystem::end_frame(removed) | trim_rows | drop → ShapedBufferCache::release ◄
FrameRuntime::tick_text_clock → ShapedBufferCache::tick_frame: a held, rendered entry is filed again ◄
TextEncoder::encode_batch → emit_cached | encode_run
└─ TextGlyphs::rasterize → rasterize_glyph(key, RasterEdgeMax) -> RasterOutcome ◄

Damage                                                                        damage/engine.rs
DamageEngine::compute
├─ BackdropWalk::start_frame: fills reach ◄
├─ PlaneWalk::run → on_paints_changed → note_reorder where inverted or reparented ◄
│  └─ InvertedOverlaps::push(out, matched, reach) ◄
├─ RootOrder::diff -> bool → note_reorder ◄
└─ BackdropWalk::walk → sort_runs: key 0 for each run while reordered ◄

Submit                                                                        gpu/wgpu_backend/mod.rs
WgpuBackend::submit → upload_frame, FramePainter::record, Queue::submit, WgpuImageStore::note_submitted ◄
WgpuBackend::purge_atlases → AtlasPool::purge, RasterPass::purge (text, icons) ◄
```

Entry points that keep their calls: open and close a window, a screenshot, a system report, `run_on_main`,
`Remote`, the shot script. Their trees are in the code as they stand.

## Module layout

New files: `host/winit/loop_next.rs`, `ui/frame_runtime/frame_cause.rs`, `text/cosmic/raster_limits.rs`,
`gpu/device/device_floor.rs`. Moved items: `RowMatcher::has_order_inversion` to
`damage/inverted_overlaps::is_inverted`; the `SDF` text from `effect::contract::frame()` to the contract text
beside `TURN`; `ticketed` from the composer's `tests/backdrops.rs` to its `tests/support.rs`. Gone: `PointerAnchor`
and `PointerTrace`.

No module's rank moves. The new edges: `host → ui::frame_runtime` (`FrameCause`), `gpu::raster → text`
(`RasterEdgeMax`, an edge that exists), `input → cascade` (`shows`, one that exists). Every cycle below the top
level sits inside one concept (`driver::{error, locate_miss, locator}`, `gpu::atlas::{page_list, page_slots}` and
the like) and stays.

## Decisions

### Taken

- **Leaving the loop is one value.** winit's Windows loop blocks by the control flow between `about_to_wait` and
  its check of the exit, in 0.30.13. **Seen** on Windows: 3 of 3 runs had not returned 17 s after `quit()`; with
  `Poll` set before `exit()`, 3 of 3 returned within 30 ms. Refused: `Poll` in `quit` alone, as a failure in
  `resumed` leaves by the same door.
- **A search that finds a CPU device alone answers `None`**, inside the crate. Refused: a public
  `GpuRequestError::OnlyCpu`, which no app could ever receive, as the last attempt takes any device.
- **A paint animation's repeat holds its start** (API-1, the owner's choice, PUBLIC): `Once`, `Forever` and `Settle`
  each carry `started_at`, so a one-shot without one does not compile, as the Web Animations model keeps a start
  "unresolved" until it is given ([start time](https://drafts.csswg.org/web-animations-1/#animation-start-time)).
  Refused: the field beside the repeat, zero unless set, with a corrected example, which leaves the trap.
- **A spread belongs to the radial geometry** (PNT-2, the owner's choice, PUBLIC), the one kind with an outside here.
  Refused: `Pad` for the other two whatever is set, a setting that is ignored; a start and an end for the linear one, as
  Flutter's [`LinearGradient`](https://api.flutter.dev/flutter/painting/LinearGradient-class.html) and Qt's
  [`QLinearGradient`](https://doc.qt.io/qt-6/qlineargradient.html) have, a feature with no caller beside the angle.
- **A shape cuts a `Fit::Natural` image** (S3, the owner's choice, PUBLIC in behavior), as `shape/AGENTS.md` rules and
  as Flutter's `BoxFit.none` does: "discard any portions of the source that lie outside the box"
  ([BoxFit](https://api.flutter.dev/flutter/painting/BoxFit.html)). Refused: an overflow on purpose, which covers the
  neighbors and turns the rounded path and the rule around.
- **A font size or line height that is no length panics at the caller; zero draws nothing** (API-4, the owner's choice,
  PUBLIC in behavior), by the rule that a wrong value never draws quietly. WPF throws too, for 0.001 and under as well
  ([`TextElement.FontSize`](https://learn.microsoft.com/dotnet/api/system.windows.documents.textelement.fontsize)).
  Refused: that floor, as text that shrinks to nothing would crash; the documented drop, which hides a wrong
  computation.
- **A zoomable scroll comes back only where no part of its content shows** (SCR-1, the owner's choice), into the zoom's
  rubber band; a zoom about the pointer never gets there by itself. Refused: a clamp at every change, as Flutter's
  [`InteractiveViewer`](https://api.flutter.dev/flutter/widgets/InteractiveViewer/boundaryMargin.html) has, which makes
  a view that still shows its content jump; the app's own `set_offset`, which each app must think of.
- **Home and End move an arrow group's focus to its first and last stop** (OVL-3, the owner's choice), as the APG's
  listbox does: "Moves visual focus to the first option"
  ([select-only combobox](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-select-only/)). Refused:
  the keys in lists and menus alone, a setting on the group and two behaviors; the scroll, which leaves the focus on a
  row out of sight.
- **A recovery takes a software device only on the attempt that ends its 5 s wait** (DEV-4, the owner's choice), as
  Chromium leaves the GPU only after repeated crashes, "usually 3 crashes in a short timeframe"
  ([GPU process fallback](https://chromium.googlesource.com/chromium/src/+/main/content/browser/gpu/fallback.md)).
  Cost: a machine whose GPU is gone shows still windows that long. Refused: the first device found, which can leave the
  session on the CPU after one unlucky search.
- **CI runs each CPU bench case once, on Linux** (SC-9). Measured on a laptop: 14 s to build after the tests, 1.4 s to
  run all 183 cases, so a premise that no longer holds is found in the change that breaks it. Refused: the GPU cases
  too, on a software adapter; the other two systems, which run the same CPU code.
- **`WindowGeometry` and `WindowPlacement` are saved as they are** (API-2, the owner's choice, PUBLIC), the first read
  through a mirror that refuses a size not positive on both axes, as egui-winit derives serde on its
  [`WindowSettings`](https://docs.rs/egui-winit/latest/egui_winit/struct.WindowSettings.html). Refused: a doc that
  sends each app to a copy of its own.
- **A driver step that is not finite is an error**, `LocateError::NotFinite` or `PlayError::NotFinite` (IN-2, the
  owner's choice, PUBLIC), by the rule that data from outside the program gets a `Result`; both enums are
  `#[non_exhaustive]`. Refused: an `assert!` in `Locator::point`, which ends the host on an agent's number and misses a
  point from an app's own `Locate`.
- **`Rect::inscribed_for_corners` is the renderer's own** (PRM-3, the owner's choice, PUBLIC): its radii must be fitted,
  and the fit is `pub(crate)`, so no caller outside can meet that. Refused: a second fit inside it, for each rounded
  shape and clip of a frame.
- **A shaped buffer lives as long as a widget shows it** (COST-1), a trade of memory for the worst frame: by estimate
  about 4 KB for a short label, 12 MB for 3,000, where today it falls to nothing after 257 frames, for a frame of
  about 1 ms in place of 24.
- **A minute takes at most three new devices.** Windows crashes the computer past 5 resets in 60 s
  ([TDR registry keys](https://learn.microsoft.com/windows-hardware/drivers/display/tdr-registry-keys)). Refused:
  counting a device as held after N frames, as the frame that hangs may be any.
- **A configure runs in an error scope.** An error scope captures what else reaches the uncaptured handler
  ([`push_error_scope`](https://docs.rs/wgpu/latest/wgpu/struct.Device.html#method.push_error_scope)), and a
  configure has no result of its own. Refused: a handler that lets validation errors pass, which hides a caller's bug.
- **An ask carries its cause**, an `Option` of an ordered enum and not a second bool. Refused: a `None` variant, with
  which `Paced::follow` could be told to follow nothing. Refused too: a carried frame that leads no
  window, as its record reads the new hover, which another window may show.
- **A load asks from the window that ran it**, not in `Ui::load_*`: on the windowed host the next frame would then
  lead and wake every other window twice.
- **A held key activates once.** Qt's buttons act where `!e->isAutoRepeat()`
  ([qabstractbutton.cpp](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qabstractbutton.cpp)). Refused:
  what browsers do for a held Enter on a button, as here the repeat runs the first row of the menu the press opened.
- **A key under Option is the layout's own**, by winit's `key_without_modifiers`, "useful for key-bindings"
  ([docs](https://docs.rs/winit/0.30.13/winit/platform/modifier_supplement/trait.KeyEventExtModifierSupplement.html)).
  The text still comes from the event. Refused: a second retry in `Shortcut`, which cannot know the layout's letter.
- **A scale change restates positions where the layout is replaced**, on every host. Refused: a synthetic move
  before the frame, which reads a new point against the old layout; restating a latched drag, whose reader adds
  travel to a start in the old px, so the object would leave the pointer.
- **A hidden widget loses its press**, as it loses the focus, and `press_fraction` answers `None` for an empty rect.
  Refused: the eviction alone, as the cut frame reads the fraction once more.
- **A splitter's row names its split by content**, the last group of its first child and the first group of its
  second. Refused: `DockPath::splitter_id` from the groups, a public change for the same result.
- **Rows hold shaped buffers, encoded runs do not.** `text/mod.rs` refuses counting by encoded entries, of which a
  width drag mints one a run a frame; a row holds its current keys alone. Refused: renewing a buffer at each
  replay, which loses every run outside the damage; a longer window, which moves the frame at which it fails.
- **A run's width is cosmic's own sum**, `LayoutRun::line_w`, which it adds in the order it wraps by. Refused: a
  sub-pixel slack, a tolerance that lets a line pass its offer.
- **A reordered frame recaptures the backdrops its damage touches.** Refused: a floor on the marks inside each
  reordered subtree, which saves a little and adds a range to carry through the walk.
- **A scale and an authored point hash exactly**; lengths in px keep the 1e-4 fold. Something is dropped at record
  only where every map leaves it empty, and `place` decides the rest.
- **A canvas asks for no more than its offer** on a bounded axis. WPF's `Canvas.MeasureOverride` returns an empty
  size ([Canvas.cs](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/Canvas.cs)).
  Refused: exempting the canvas where the floor gives way, as the row would still measure its content.
- **The radii keep the CSS fit**, which limits the sums and lets one radius pass half a side
  ([corner overlap](https://www.w3.org/TR/css-backgrounds-3/#corner-overlap)). Refused: clamping each radius to half
  the shorter side; a smaller radius beside a sharp corner, which bends the shape by its border's width.
- **An image write is submitted by the next display frame.** wgpu starts a write only "on the next call to
  `Queue::submit()`" ([`write_buffer`](https://docs.rs/wgpu/latest/wgpu/struct.Queue.html#method.write_buffer)).
  Refused: a submit inside each write.
- **A glyph larger than an atlas page is refused before its raster is filled**, and `gpu/AGENTS.md` records the limit:
  2048 px, 1024 for a color glyph. Such a glyph is not drawn today either, so nothing a person sees changes. Refused:
  a smaller raster magnified, as the icons do past 512 px, about five sites and an inexact `RasterQuad::clipped` for a
  size no app was found to reach.
- **A quit and a failure are one phase of the host**, and one call leaves the loop. Refused: `Poll` beside each
  `exit()`, which the next `about_to_wait` overwrites while the host has no window yet.
- **The inradius of a box counts its arcs**, in closed form; it agrees with a numeric search over 1,500 random boxes.
  Refused: the edges' alone, which reads a leaf as deeper than it is, so its interior turns inside out under a thick
  border.
- **The queue follows each press from its arrival.** Refused: the origins of the presses in flight passed to `defer`,
  which miss a press that is itself held.
- **A frame past a timing's capacity publishes `None`**, as its statistics do. Refused: a part under the name of
  the whole.
- **A second pass where a picker's control moved what an earlier one showed**, by the crate's rule for a widget
  recorded before the change. Refused: reading the bars' presses before the field records, which leaves the chips.

### Looked at and refused

- **O-1, the damage oracle reads a row's content from the hash damage compares.** `hash_coverage.rs` sweeps each
  named field of the shape hashes, which is the check that would find a field left out.
- **A tight bound for a turned polyline** (REN-2): no measurement shows one costing a group. The doc is corrected.
- **The arc's direction as a unit vector in the shader**: no driver was seen to draw it apart once the angle lies
  in one turn.
- **Merging the hosts further, splitting `Ui`, `WindowFrames` or `WgpuBackend`**: each part has one life and one
  writer.
- **A narrower gate on key frames, a sense for each scroll direction**: the first breaks what
  `Ui::keyboard_events` promises, the second hands a swipe's tail to the scroll behind.
- **A starved atlas insert that walks its slab twice**, only while one frame draws more than four full pages.

### Right as it is, protect from a wrong fix

- `Capture::travel_to` leaves a latched drag's origin alone; `apply_thumb_drag` drops its anchor with its bar.
- `has_no_windows` waits one more turn after a drain: winit's Wayland loop destroys dropped windows between them.
- `AcquireOutcome::Occluded` schedules nothing; `Occluded(false)` always asks.
- `Chrome.corners` does not tween; PNT-1 is fixed in the recipes.
- `NodeSlot::resolve`'s assertions stay as they are: LAY-4 and LAY-5 are faults of its callers.
- `OverlayScope::record` reads Escape as the overlay's own scope, so the key that opened it cannot close it.
- `gone_place` stays, and its doc says that it holds only while order held.
- `damage_base` is `Discarded` from the build until the submit, so a frame built and withheld repaints whole.
- `rewrap_lost_text` answers a real defect of cosmic; it is not redundant.

# Part 2: Plan

The most harmful first, each batch after the ones it needs. A batch leaves the gate green, and its tests are
written first and must fail on the old code. Whoever addresses an item deletes it. A type whose size
`internals/hot_struct_sizes.rs` pins changes there in the same batch. A **PUBLIC** item also runs
`cargo surface`; one that changes pixels runs `cargo visual`. When a batch lands, each of its decisions moves to
the `AGENTS.md` or doc comment of the system it governs.

| batch | needs |
|---|---|
| 1 The end of the loop and the device | nothing |
| 2 Why a frame runs | nothing |
| 3 Keys and clicks | nothing |
| 4 Text | nothing |
| 5 Fields and the picker | nothing |
| 6 Gestures | nothing |
| 7 Moves, no behavior change | nothing |
| 8 Damage under a backdrop | 7 |
| 9 Hashes and fits | nothing |
| 10 Layout | nothing |
| 11 Rounded shapes | 7 |
| 12 Dock and scroll | 6 |
| 13 Overlays | 3 |
| 14 GPU memory and timing | 4 |
| 15 Looks and arcs | nothing |
| 16 Public surface | nothing |
| 17 What a recovery settles on | 1 |
| 18 Showcase | nothing |
| 19 Tests and benches | 7, 11 |
| 20 On another system first | nothing |

## Batch 1: The end of the loop and the device

Files: `host/winit/{mod,runtime,loop_next,recovery_backoff}.rs`, `host/winit/error/mod.rs`,
`host/winit/window/mod.rs`, `host/realtime_clock.rs`, `gpu/device/gpu.rs`, `gpu/surface/window_surface.rs`,
`clippy.toml`.

- [ ] **WINIT-1** `host/winit/mod.rs:342`, `:335`: `about_to_wait` calls `exit()` and leaves the old control flow, and
  winit's Windows loop waits by it before it reads the exit. **Seen** on Windows: after `HostHandle::quit()` on an
  idle app the windows are gone and `run` had not returned 17 s later, 3 of 3; with `Poll` set before `exit()`, about
  25 ms, 3 of 3. A failure in `resumed` leaves by the same door; that path was not run. A quit before the first window
  (`:269`, `:273`) is a third. Target: `LoopNext`, one value from each `about_to_wait`; `HostPhase::Ended`;
  `WinitRuntime::schedule(&self, Instant) -> LoopNext`; `ActiveEventLoop::exit` goes into `clippy.toml`. Keep the
  extra turn after a drain. Test: `Exit` and `Again` give `Poll`, `Until(t)` `WaitUntil(t)`, `Wait` `Wait`. Then quit
  an idle app on Windows by hand, as no test holds an `ActiveEventLoop`.
- [ ] **DEV-2** `gpu/surface/window_surface.rs:142`: a swapchain the platform refuses to configure raises a
  validation error, and the handler panics an app whose device is healthy. The same loss one call later, at the
  acquire, is handled. Target: `Gpu::refusal_of` around the configure; on a refusal warn, `release()`, return
  `Prepared::Kept`, so the acquire reads `Lost` and the surface is renewed behind its backoff. `wgpu::ErrorFilter`
  goes into `clippy.toml`, which `gpu/tests.rs` asks for. Test, on an isolated device: a texture of 0 x 4 inside
  `refusal_of` gives `Some(Validation)` with the device healthy; an empty call `None`; after `gpu.lose()` `None`.
- [ ] **DEV-1** `host/winit/runtime.rs:289`, `recovery_backoff.rs:58`: an attach counts as a recovery before a frame
  ran on the device, so a frame that hangs the GPU is replayed on new devices with no wait and no end, toward the 5
  resets a minute after which Windows crashes the computer. A device lost again as it attaches is a reset too, and the
  backoff alone lets nine attempts into its 5 s. Target: `RecoveryBackoff::attached`, `note_attached(now)` on
  every device that attached, `keeps_losing(now)`; `recover` answers `DeviceKeptLost` before it attaches a fourth in
  60 s. **PUBLIC**, doc only: `DeviceKeptLost` names both ways it comes, and `AgentWindow::lose_device` that a fourth
  call in a minute ends the host. Test: attached at 0, 10 and 20 s; `keeps_losing` is false at 19 s before the third,
  true at 20 and 59 s, false at 60 s; the same with a `failed` after each.
- [ ] **WINIT-3** `host/winit/window/mod.rs:341,352`: a frame in a hidden window reads the clock twice, before and
  after a possible swapchain rebuild, so the next frame can be stamped earlier than this one. Target: one
  `Instant::now()` after `prepare`, for `visibility.restart(now)` and `RealtimeClock::at(now)`. Test: hidden at 0,
  restart and stamp at 5 ms, shown at 100 ms, skip 95 ms: `at(100 ms)` equals the stamp.

## Batch 2: Why a frame runs

Files: `ui/frame_runtime/`, `ui/window_frames/`, `ui/{mod,ui_preferences}.rs`, `ui/resources/mod.rs`,
`input/{mod,focus}.rs`, `host/headless_window.rs`, `host/winit/{runtime,window/mod,window_set/mod}.rs`,
`effect/effect_source.rs`, `primitives/effect/backdrop_fallback.rs`.

- [ ] **UI-1** `ui/frame_runtime/mod.rs:342`: a frame that a `Waker`, a resize or a scale change brings counts as one
  the window's own loop asked for. **Seen:** with a wake every frame under a still pointer, frame 9 logs "a hover
  loop" and asks for nothing, so ticks 9 to 24 end stale. Target: `FrameCause`, `asked`, `carry`; `driven` also reads
  a changed display; the two callers of `carry_relayout` and `carry_hover` stop asking. Tests: a list that moves one
  row a wake for 24 wakes asks after each and logs nothing; the same by a new size each frame.
  `a_widget_that_hides_while_hovered_stops_asking` needs one uncounted step between its halves.
- [ ] **UI-2** `ui/frame_runtime/mod.rs:357`, `host/winit/window_set/mod.rs:111`: two windows that show the same loop
  reset each other's count, so both record for ever and no error is logged. Target: `leads: Option<FrameCause>`,
  `request_follow(cause)`, `Paced::follow(cause)`. Test: two harnesses driven as `WindowSet::run` does, each asking a
  relayout in every pass: after 40 rounds neither owes a frame, and two "a relayout loop" errors stand, one a window.
- [ ] **FLOW-3** `input/focus.rs:126`: `reconcile` compares the focus with itself after the record moved it.
  **Seen:** a `set_focus` after its widget recorded asks for no frame, so no ring, caret or input method shows; a
  `set_focus` to a hidden widget in each record asks for one every frame, without a bound. Target: `Focus::read`,
  `begin_pass` at the end of `Input::pre_record`. Tests: the first asks for a frame, the second does not from its
  second frame on.
- [ ] **H-1** `host/headless_window.rs:114,144`: a font or an effect loaded inside a frame asks a headless host for no
  next one, though `Ui::load_font` and `Ui::load_effect` promise it, so a harness settles on a stale picture.
  **Seen.** Target: `HeadlessWindow::follow_loads` around both frames; `LoadEpochs` and `load_epochs` lose their
  gates. Tests, on the harness and `OffscreenHost`: an app that loads what it misses asks after frame 1 and not
  after frame 2; a load between frames asks for none.
- [ ] **UI-3** `ui/window_frames/mod.rs:272`: the effects a theme names are wanted before the app runs, so a theme set
  in the warmup builds one frame late, at the first press, and the stock theme's build for nothing. Target: the
  `take_replaced` block moves to the start of `close_frame`; the doc of `take_replaced` says "what the frame wants".
  Test, on `Harness::cold`: a theme with a ripple set in the warmup alone is `Wanted` after one frame, the stock frost
  is not.
- [ ] **UI-4, ARCH-2, REC-2** Comments that state what is gone: `window_frames/present/mod.rs:347` (the roster of
  views), `ui/mod.rs:354` (`open_frame` asks, not `frame`), `ui_preferences.rs:24,28,32` with
  `effect_source.rs:113,122` and `backdrop_fallback.rs:9` (the links name fields of `Reductions`),
  `ui/resources/mod.rs:26` (drop the count 356), `input/mod.rs:89` (`hover_read` holds the drop target too).

## Batch 3: Keys and clicks

Files: `input/{mod,keyboard}.rs`, `input/input_queue/`, `ui/mod.rs`, `widget_core/widget/mod.rs`,
`host/winit/input/`, `widgets/tabs/tab_strip.rs`.

- [ ] **OVL-1** `widget_core/widget/mod.rs:249`, `input/mod.rs:436`: activation reads OS repeats as presses.
  **Seen:** Enter held on a menu title opens the menu and runs its first row; Space held flips a checkbox at each
  repeat. Target: `class_struck_at`, `class_struck_as`. The scope still takes the repeat, so it does not leak to a
  shortcut. Tests: a repeat leaves a checkbox as the press set it; on a menu title, Enter and two repeats pick
  nothing and the menu stays open.
- [ ] **IN-1** `input/input_queue/mod.rs:108`: a key that shares a frame with a click's end is read before the click
  acts. **Seen:** a double click on an `EditableLabel` and "new" typed at once lose the text. Target:
  `InputQueue::acted`, `note_action` where `ReleaseKind::is_action` holds in `on_pointer_released`, `cut_gesture` and
  `admit_held`'s evictions; `KeyDown` and the input method's events wait for it. Tests: the queue table admits
  `[true, false]` for a click's release then a key, `[true, true]` for a press then a key; the label commits "new".
- [ ] **PRM-1** `host/winit/input/mod.rs:230`: on macOS the key under Option is the character Option composed, so on a
  German layout Option+Z fires Alt+Y, and Option+L nothing. Target: `KeyDownFacts::unmodified`, read where the
  platform's Option composes and Alt is held; the text still comes from the event. Tests, for `Platform::Mac` with
  Alt: `Ω` over `z` gives `Char('z')` with text `Ω`, `@` over `l` gives `Char('l')` with text `@`; on Linux the first
  stays `Ω`; `alt+z` matches the first press and `alt+y` does not. Try one chord on a Mac.
- [ ] **TAB-1** `widgets/tabs/tab_strip.rs:368`: a strip recorded disabled on the frame of an arrow key still switches
  tabs. **Seen.** Target: `if !response.disabled` around `keyboard_travel`. Test: `activated` is `None`.
- [ ] **IN-4** `input/input_queue/mod.rs:124`: a pointer that leaves right behind a pinch moves the zoom's pivot to
  the center. **Seen:** offset (47, 47) in one batch, (5, 5) with a frame between. Target: `PointerLeft` also waits
  for `pointer_edge`; the type's doc says that a move behind a scroll is the exception, and why. Tests: the table
  admits `[true, false]`; both orders give (5, 5).
- [ ] **IN-5** `input/keyboard.rs`, `release`: a key pressed as `Z` and released as `z` stays held. **Seen**, through
  the driver. Target: `same_key`. Test: `key_down('W')`, a frame, `key_up('w')` reads released, then not held.
- [ ] **IN-3** `input/input_queue/mod.rs:168`: merging held moves keeps the last one alone, so a drag that went out
  and came back inside one frame is a click. **Seen.** Target: `InputQueue::open`, `note_arrival`,
  `HeldEvent::crossed`: the first move past a press's threshold stays and the rest merge; the doc of `defer` says so.
  Test: press at 50, moves to 150 and 51, release, all in one batch, reads `Started`, `Active`, `Stopped` and no
  click; the same behind a click of another button, so that the press is held too.

## Batch 4: Text

Files: `text/{mod,shaper,system}.rs`, `text/cosmic/`, `text/wrap/mod.rs`,
`gpu/raster/text_backend/encode/cache/mod.rs`, `docs/PERF.md`.

- [ ] **COST-1** `text/cosmic/shaped_buffer_cache.rs:226`: the shape of a run expires 121 to 136 frames after the last
  read, also while the run stands on screen, as a replayed frame reads no shape. **Seen**, on an integrated laptop GPU
  with 3,000 distinct labels: the first whole repaint after 40 calm frames takes 2.6 ms, after 200 9.2 ms, after 400
  24.3 ms; the next one 1.0 ms. A dialog opened after a few seconds of hovering is such a repaint. Target: `held`,
  `hold`, `supersede`, `release`, `CacheEntry::rendered`; `trim_rows` releases each key of a row it drops; the comments
  at `text/mod.rs:92` and `encode/cache/mod.rs:296` and the assert between the two windows say that they cover runs no
  row holds. Tests: a run laid out through a `TextSystem`, replayed to frame 300, idle to 332 and drawn again shapes
  0 more; its widget gone, 257 frames later no buffer is left. Measure `text_shape/resize_drag/frame`,
  `reuse_layer/*` and the memory of 3,000 labels before and after.
- [ ] **TXT-1** `text/cosmic/geometry.rs`, `ShapedGeometry::of`; `text/wrap/mod.rs:149`: the width palantir reports is
  summed by glyph and cosmic wraps by a sum over words. **Seen:** mono 14 px "abcde abcdefghijklmn" reports 168 and
  wraps at 168. Target: the largest of the glyph width and `LayoutRun::line_w`, rounded up; the `+ 1.0` goes. Tests:
  the single line is 169 wide, and `Wrap` and `WrapWithOverflow` at that width keep one line; in a one-column
  `Track::HUG` grid too.
- [ ] **TXT-2** `text/cosmic/mod.rs:665`: `EllipsisMiddle` puts its mark inside a first line that lost nothing, where a
  second line follows. **Seen.** Target: where the suffix starts at or before the cut and `line_end < max_end`, the
  whole line and an end mark. Test: `an_ellipsis_marks_a_second_line_under_any_width` with `EllipsisMiddle` at the
  marked width, 4 px more, 400 and unbounded: the line reads "ab…".
- [ ] **TXT-4** `text/cosmic/glyph_face.rs`, `color_layers_into`: a color index past palette 0 reads palette 1. Target:
  cut the slice at `num_palette_entries()`. Test: a font with a second palette, index 2: the fallback color.
- [ ] **COST-2** `docs/PERF.md:136`: names a hook, `App::update` answering `Handled`, that does not exist. Target: end
  the sentence at the parenthesis.

## Batch 5: Fields and the picker

Files: `widgets/text_edit/{mod,view_state,input_pass}.rs`, `widgets/color_picker/mod.rs`,
`widgets/color_button/mod.rs`, `theme/color_picker.rs`.

- [ ] **TW-1** `widgets/text_edit/mod.rs:352`: a buffered field that was only focused keeps its first text and hands it
  over on blur, so an undo or a sync meanwhile is reverted. **Seen.** Target: `TextEditState::draft_edited`; until
  the first edit the draft follows the value, and a selected text is selected anew. **PUBLIC**, doc of
  `TextEdit::buffered`. Tests: focus, value "z", blur commits nothing; focus, value "z", type "x", Enter commits
  "xz"; in the picker, click the hex field, then the field: the color moves, in one commit.
- [ ] **TW-2** `widgets/color_picker/mod.rs:420`: a press that ends a channel's edit merges the typed channel into the
  pressed color. After TW-1. **Seen:** R typed as 12 over (76, 211, 255), then a press: the commits are (12, 107, 121)
  and (61, 111, 121). Target: `TextEdit::session_ending`; while an editor ends, the surfaces show over copies and a
  repaint is asked, so the press acts one frame later. Test: exactly two commits, (12, 211, 255), then the pressed
  color.
- [ ] **TW-4** `widgets/color_picker/mod.rs:420-457`, `widgets/color_button/mod.rs:71`: the field, the preview and the
  button's chip record before the bars and chips that change them. **Seen:** the frame of a press on the hue bar shows
  the old hue in the field. Target: `PickerState::working`; a relayout where the color or the axes differ from what
  they were drawn with, with the reason at the site. Test: one frame after the press the field is built at the new
  hue and the preview's fill is the color, for a live caller and one that adopts on the commit.
- [ ] **REC-1** `widgets/text_edit/view_state.rs:61`: a caret followed in a box that the same frame then narrows stays
  out of sight. **Seen:** offset 549, 589 brings it in. Target: `Followed`; follow also where the viewport changed
  and the offset is still the one kept. Tests: the row of 280 px with a block that appears past 100 characters gives
  589; a view the wheel moved to 0 stays at 0 as the row narrows.
- [ ] **TW-5** `widgets/text_edit/input_pass.rs:247`: a long emoji arrives as several presses, and the cap judges each
  alone. **Seen:** a family of 5 characters under caps of 3 and 4 leaves a fragment. Target: join a run of typed
  presses in `TextEditState::typed`, insert once. Test: caps 3, 4 and 5 give "", "" and the family.
- [ ] **TW-6** `theme/color_picker.rs`: the doc says that the sizes are fixed at record. Target: "The default size of
  the field and bars; a caller's `size` wins."

## Batch 6: Gestures

Files: `primitives/input/interaction/response.rs`, `cascade/{mod,engine}.rs`, `cascade/rows/entry_row.rs`,
`input/{mod,capture}.rs`, `input/input_queue/mod.rs`, `ui/window_frames/mod.rs`, `host/winit/window/mod.rs`,
`host/winit/input/translator/`, `widgets/drag_value/mod.rs`, `widgets/splitter/mod.rs`, `widgets/dock/dock_view.rs`.

- [ ] **FLOW-2** `primitives/input/interaction/response.rs:210`, `input/mod.rs:925`: a slider collapsed while it is
  held goes to its minimum and commits it. **Seen:** 75 becomes 0. Target: `press_fraction` answers `None` for a rect
  empty on an axis; `Cascade::shows`, `EntryRow::invisible`, and `settle` cuts a press on a target not shown. A
  sentence in the doc of `Visibility`. Test: held at 75, collapsed for two frames, released: 75 throughout, one
  commit.
- [ ] **FLOW-1** `host/winit/window/mod.rs:245,343`: a scale change is told to the input as a pointer move, before the
  new layout. A still press turns into a drag, a scrub throws its value, a filling slider reads 0.238 for 0.5; the
  headless hosts tell it nothing, so they hit-test another widget than a window does. Target:
  `Input::restate_scale` after `cascade.run`, `Capture::restate`, the held moves restated too, no `Moved` event;
  `Scrub::{carried, scale}`; `PointerAnchor` and `PointerTrace` go. Tests, from scale 1 to 2 on a harness: a press
  held over it is a click; a scrub at 30 stays 30; the slider stays 0.5; a pointer at (100, 100) with scale 1.25
  hovers what lies at (80, 80).
- [ ] **TW-3** `widgets/drag_value/mod.rs:533`: a scrub released while the chip was disabled comes back at the next
  click. **Seen:** 30 over the 5 the app had set. Target: in `settle`, a live chip with `Drag::None` drops the scrub.
  Test: after the disabled release and two enabled frames, value 5, a click: 5, not changed, not committed.
- [ ] **SPL-1** `widgets/splitter/mod.rs:201`: a splitter disabled and enabled under a held drag adds the whole travel
  again. **Seen:** `Ratio(1.0)` for 0.75. Target: latch on `drag.started()` alone. A drag that starts while the panes
  have no extent waits for the next press. Test: drag to 300.5 of 401, two disabled frames, three enabled ones: 0.75.
- [ ] **DCK-2** `widgets/dock/dock_view.rs:556`, `widgets/splitter/mod.rs:180`: a splitter's id is its place in the tree,
  so a drag or a pending write lands on another split when a pane closes. After SPL-1. **Seen:** a saved
  `Ratio(0.3)` became 0.7506. Target: `Splitter::split_key`, `SplitterState::of`, from the two groups that meet at the
  split. Test: drag the root divider, close the lone tab beside it, two frames: the root is `Ratio(0.3)`.

## Batch 7: Moves, no behavior change

Files: `damage/{row_matcher,plane_walk}.rs`, `damage/inverted_overlaps/mod.rs`, `effect/contract.rs`,
`renderer/frontend/composer/tests/{backdrops,support}.rs`.

- [ ] **MOV-1** `RowMatcher::has_order_inversion` becomes `inverted_overlaps::is_inverted(matched)`.
- [ ] **MOV-2** `SDF` moves from `effect::contract::frame()` to the contract text beside `TURN`, which the app-text pass
  parses too. Both assembled modules hold it once.
- [ ] **MOV-3** `ticketed` moves from the composer's `tests/backdrops.rs` to `tests/support.rs`.

## Batch 8: Damage under a backdrop

Files: `damage/{backdrop_walk,engine,plane_walk,root_order,row_matcher}.rs`, `damage/inverted_overlaps/mod.rs`,
`damage/tests/backdrops.rs`, `internals/oracle_scene.rs`.

- [ ] **DMG-1** `damage/plane_walk.rs:84,238`, `damage/engine.rs:126`: a rect is marked at the place its paint has now,
  so paint that left from under a backdrop leaves its blur stale. **Seen.** Target: `BackdropWalk::note_reorder`
  where a leg's order inverted, a parent changed or `RootOrder::diff` answers true; while `reordered`, each run's key
  is 0. The doc of `gone_place` says that it holds only while order held. Tests: two roots swap; a block changes
  parent, also with a move, also the backdrop's own; siblings swap and one moves; `[A, X, B]` to `[W, V, B, A]`: the
  backdrop is stale in each. A recolor above it with no reorder leaves it.
- [ ] **DMG-2** `damage/inverted_overlaps/mod.rs:43`: a swap beside a backdrop, inside its blur's reach, damages
  nothing. After DMG-1. **Seen.** Target: `BackdropWalk::reach`, `push(.., reach)` grows one side of the clamp; an
  empty prefix stays empty. Tests: `UNDER` and `BACKDROP` swapped give both rects and a stale backdrop; with `under`
  past the reach, nothing.
- [ ] **DMG-3** `internals/oracle_scene.rs`: no oracle script paints a material. Target: `Knobs::glass`, false in
  `BASE`, and a script `glass_reorders` that swaps roots, nests the front and swaps two cards. It must fail without
  DMG-1 and DMG-2. If the exact compare is too strict for a blur, take the one-step tolerance of
  `assert_within_a_step`, with the reason beside it.

## Batch 9: Hashes and fits

Files: `scene/node/panel_extras.rs`, `scene/tree/tree_fingerprint.rs`, `cascade/{engine,mod,paint_rect,plane_backdrop}.rs`,
`cascade/rows/scope_row.rs`, `shape/record_store/mod.rs`, `shape/geometry/`, `primitives/geometry/{mesh,fit}/mod.rs`,
`primitives/geometry/translate_scale/mod.rs`, `internals/oracle_scene.rs`.

- [ ] **SCN-1** `scene/node/panel_extras.rs:47`, `cascade/engine.rs:236`: a scale within 1e-4 of 1 hashes as 1, though it
  multiplies distances. **Seen:** content 50,000 px out stays at 0.0 where 4.0 is right, in the picture and in hit
  tests. Target: hash the scale exactly at both sites; `run_tree`'s doc says that the tolerance is for lengths. Test:
  the two frames through the oracle, and a zoom knob with a step inside the band.
- [ ] **S1** `shape/record_store/mod.rs:263`, `bezier_geometry/mod.rs:39`, `triangle_geometry/mod.rs:86`,
  `primitives/geometry/mesh/mod.rs:135`: authored points fold at 1e-4 before the fit scales them. **Seen:** a line whose
  point moves from 2e-5 to 9e-5 under `Fit::Fill` damages nothing. Target: `hash_eq` at the four sites. Tests: the two
  hash apart, 0.0 and -0.0 alike; the frame's damage holds the node.
- [ ] **S2** `primitives/geometry/fit/mod.rs:73`, `closed_geometry.rs:61`, `record_curve`: shapes are judged flat or
  empty before the fit that gives them size. **Seen:** points over 5e-5 of height draw as a flat line at the middle.
  Target: an axis is flat where its extent is at most `4 * f32::EPSILON` of its largest coordinate, or its ratio is not
  finite; at record only a cross product of exactly 0 or four equal points drop; `place` decides the rest. Tests:
  (2, 5e-5) maps to (100, 100); the triangle (0, 0), (43200, 1), (86400, 0) places (0, 0), (50, 100), (100, 0) under
  `Fill` and nothing under `Natural`.
- [ ] **SCN-2** `primitives/geometry/translate_scale/mod.rs:67`: a scale of 1e37, which `new` accepts, overflows and
  panics the frame. **Seen.** Target: `from_parts` saturates. Bench `cascade` first; if it shows, the doc of `new`
  states the limit in its place. Test: `from_scale(1e37).anchored_at((100, 100))` has translation `-f32::MAX`.
- [ ] **SCN-3** `cascade/mod.rs:500`: the warm-against-cold check leaves out `ScopeRow::blocks_below`. Target: derive
  `PartialEq` and compare whole.
- [ ] **SCN-4** Comments: `paint_rect.rs:60` (an empty run has no slack; do not restore the clip before the pad),
  `plane_backdrop.rs:16` (a chrome holds no backdrop), `tree_fingerprint.rs:14` (it can miss).

## Batch 10: Layout

Files: `layout/drivers/{canvas,scroll,stack}/mod.rs`, `layout/drivers/grid/{mod,measure}.rs`, `layout/tests/`.

- [ ] **LAY-1** `layout/drivers/canvas/mod.rs:42`: a bounded canvas takes the width of its widest child. **Seen:** in a
  row 200 wide the canvas is 300 and the panel beside it stands at 300, outside the window. Target: on a bounded axis
  that does not hug, the size is at most the offer, and the result is stable at that offer only. Test: canvas 150
  wide, panel at 150, row 200.
- [ ] **LAY-2** `layout/drivers/grid/measure.rs:54-127`, `mod.rs:189-208`: a grid folds cells into track ranges in two
  ways. **Seen:** a cell over a capped column gets 150 of its 300, and column 2 starts at 150. Traced: a capped Fill
  track counts all its content, and max-content comes out under what the grid takes. Target: `GridAxis::raise` at the
  eight sites, `settle` after the spans. Tests: column 2 at 300, and rows alike; grid 100 in a row of 300; grid 200 in
  a row of 400 with the text on two lines; each measured width at most its max-content.
- [ ] **LAY-3** `layout/drivers/grid/measure.rs:79`: a capped Fill column under an endless offer lets its text run on.
  After LAY-2. **Seen:** text 112 wide, column 1 at 60. Target: call `commit_fill` always. Test: text 32 x 48, column 1
  at 32, grid 52 wide.
- [ ] **LAY-4** `layout/drivers/stack/mod.rs:246`: the floor adds children in another order than the size. **Seen:** a
  debug panic, floor 67.8 over 67.799995. Target: `floor_fill_main` beside `fill_main`. Test: the tree on each axis;
  each Fill child takes 94.9.
- [ ] **LAY-5** `layout/drivers/stack/mod.rs:190`, `layout/drivers/scroll/mod.rs:51`: a child pulled out past its own
  size gives a negative extent. **Seen**, the scroll: a debug panic, floor 0 over -4. Target: the row offers
  `share.max(0.0)`, the scroll takes its content floored at zero. Test: the badge is 16 wide at -20; the scroll is 0.
- [ ] **LAY-6** `layout/tests/`: no test holds layout's rules over arbitrary trees. Last. Target: one seeded test on
  `LayoutRig` over every driver, sizing, clamp, gap, span and fractional size: nothing panics, a cache hit equals a
  cold measure, no node is wider than its content range or its offer allows, no cell is wider than its columns. Pick
  the count so that it stays under 1 s.

## Batch 11: Rounded shapes

Files: `primitives/wgsl/{sdf,frame,shape_template}.wgsl`, `renderer/render_buffer/{rounded_clip/,shape_header.rs}`,
`renderer/frontend/composer/template_shape.rs`,
`gpu/pipeline/quad_pipeline/{shadow,reference}.wgsl`, `effect/stock/glass.wgsl`, `ps/tests/visual/fixtures/shapes.rs`.

- [ ] **PIPE-1** `primitives/wgsl/sdf.wgsl:5`, `rounded_clip/mod.rs:38`, `effect/stock/glass.wgsl:77`: the distance picks a
  corner by the quadrant, wrong once a radius passes half a side. **Seen:** on 40 x 20 with `Corners::top(20)`, point
  (0.5, 10.5) reads -0.5 where it lies 1.69 outside, so a clip, a shadow and a glass bezel leave the fill's edge.
  Target: `palantir_sdf_rounded_rect`, the same steps in `RoundedClip::distance`; `glass_edge` takes its normal from the
  arc or edge that gave the largest value; `shadow.wgsl:679` passes the corner-based point and the whole size. Tests:
  the CPU and the shader both read 1.691 there, and the clip does not hold (1, 10.5, 30, 5).
- [ ] **PIPE-2** `primitives/wgsl/shape_template.wgsl:101,169`: where an arc reaches a sharp neighbour, the template
  folds over itself. After PIPE-1. **Seen:** a fill of alpha 0.5 reads 0.875 along the flat side, and a border is
  painted over. Target: `palantir_corner_deep` with `sag`; the end of the arc's inner chain is that point; `depth`
  limited to the inradius; `box_inradius` counts the arcs, and `is_box` compares with it. Limit the arc's middle point
  to `depth` inside the box as well. A replay of the target over 9 shapes and 6 borders, and 150 random ones, leaves
  no overlap and no gap; with the edges' inradius alone a leaf of 56 under a 24 px border keeps 114 px² wrong. Tests:
  `template_sweep` with `Corners::top(28)` at 56 x 28, a leaf at 56 x 56, `Corners::left(6)` at 6 x 24, and
  `Corners::top(20)` at 40 x 20 under borders of 12 and 20; `box_inradius` is 10 for that box, `56 * (√2 - 1)` for a
  quarter circle of 56 and `56 * (1 - √2 / 2)` for the leaf; pixel (20, 19) reads 0.5, and the border's color under a
  border. Measure the vertex cost on a tiled single-board GPU; if it shows, pin the condition per form as
  `PALANTIR_TRIANGLE` is.

## Batch 12: Dock and scroll

Files: `widgets/dock/{dock_view,dock_state}.rs`, `widgets/scroll/{mod,scroll_state,bars}.rs`, `widgets/scroll/tests/`,
`scene/scrollbars_def.rs`, `ui/layout_reads.rs`.

- [ ] **DCK-1** `widgets/dock/dock_view.rs:275`: the focus is lost when the tab that holds it closes or is switched away
  in a pane that stays. **Seen.** Target: `body_id`, and in `scan` the focus goes to the pane where no shown body holds
  it. Tests: activate a sibling, close the active tab: the focus is on the pane; a tab moved into a split keeps it.
- [ ] **SCR-1** `widgets/scroll/mod.rs:545`: a zoomable scroll whose content shrinks can end over nothing. **Seen:**
  2000 px of content become 100, and the offset stays at (1500, 1500) with no bar. Target: `ScrollBounds::strands`,
  `recover_stranded`, `ScrollHold::band`. Test: the frame that shrinks the content ends at (0, 0); the two pinned
  pivot tests hold.
- [ ] **SCR-2** `widgets/scroll/scroll_state.rs:279`: an offset stays on an axis that no longer pans. **Seen:** (300, 100)
  for (0, 100). Target: `coerce_axes` beside `coerce_zoom`. **PUBLIC**, one line in the doc of `set_offset`. Test:
  `both()` at (300, 100), then `vertical()` under the same id: (0, 100).
- [ ] **DCK-3** `widgets/dock/dock_state.rs:353`: a drop is judged by the depth before the tab leaves its pane. **Seen:**
  with a cap of 1, side by side cannot become stacked in one drag. Target: `can_split_with`, `depth_below`, in
  `accepts_move` and `drop_target`. Test: the move gives a root split along Y, main first, valid; viewer(1), which
  leaves a tab behind, stays refused.
- [ ] **SCR-3** `widgets/scroll/bars.rs:148`: **PUBLIC**, doc: `BarMode::Hidden` promises a drag pan that does not
  exist. Target: "wheel, touchpad and keys still pan". A pan by a finger's drag goes to `docs/TODO.md` if wanted.
- [ ] **TST-1** `widgets/scroll/tests/panning.rs:312`: delete `shrinking_content_unstrands_offset_without_input`, which
  `a_layout_that_leaves_less_to_scroll_is_clamped_in_its_own_frame` covers.

## Batch 13: Overlays

Files: `widgets/menu_bar/mod.rs`, `widgets/combo_box/mod.rs`, `widgets/tooltip/mod.rs`, `input/mod.rs`.

- [ ] **OVL-2** `widgets/menu_bar/mod.rs:208`: with one title, Left or Right pulls the focus out of its open menu, and an
  Escape in the next frame does nothing. **Seen.** Target: `if to != at`. Tests: the focus stays on the row; Escape
  closes the menu.
- [ ] **OVL-3** `input/mod.rs:188`: Home and End in a long combo list scroll it and leave the focus on a row out of
  sight, which Enter then picks. Target: `TraversalMove::End` for Home and End, by `Cascade::tab_stop_at`, behind the
  `claimed` check. Test: a combo of 40 in a 300 px window: End focuses the last.
- [ ] **OVL-4** `widgets/combo_box/mod.rs:215`: the list's least width is the visible part of its trigger. **Seen:** 96 for
  300. Target: the width of `layout_rect` times the transform's scale; the anchor keeps `rect`. Test: a combo of 300 in
  a clip of 60: the list is 300 wide.
- [ ] **OVL-5** `widgets/tooltip/mod.rs:54,217`: a tooltip an app stops attaching while it shows keeps every other one
  instant. **Seen.** Target: `LastTooltip::Shown` holds the bubble's id, written where the bubble records, and is warm
  while the last cascade holds it. Test: `b` hovered at 5000 ms shows at 5500 ms.

## Batch 14: GPU memory and timing

Files: `gpu/resource/wgpu_image_store.rs`, `image_registry/{image_store,mod,tests}.rs`, `ui/window_frames/mod.rs`,
`gpu/wgpu_backend/mod.rs`, `gpu/raster/raster_pass.rs`, `gpu/raster/text_backend/`, `text/cosmic/`,
`gpu/frame/gpu_timings/query_tracer/mod.rs`, `diagnostics/gpu_pass_stats.rs`, `gpu/AGENTS.md`.

- [ ] **ATL-1** `gpu/resource/wgpu_image_store.rs:313,352`: an image updated while nothing on screen changes is staged and
  never submitted. By arithmetic, a hidden 1920 x 1080 video keeps 8.3 MB a frame until some pixel changes. Target:
  `unsubmitted_bytes`, `open_frame` in place of `advance_streams`, `note_submitted`. Tests: two writes of 1024 x 300
  hold 2,457,600 bytes, and 0 after `open_frame`; an app that updates an image it never draws holds at most one.
- [ ] **TXT-3** `text/cosmic/coverage_raster.rs:24`: a glyph too large for a page is filled whole, up to 320 MiB of scratch
  that is never freed, and then dropped. Target: `RasterEdgeMax`, `RasterOutcome::Oversized` before the fill;
  `MAX_MASK_EDGE`'s doc says that it bounds a caller's own atlas. Test: at a limit of 2048, an outline 2049 wide is
  `Oversized` and the scratch does not grow; 2048 draws.
- [ ] **ATL-2** The limit goes into `gpu/AGENTS.md` with its reason, in the commit of TXT-3.
- [ ] **ATL-3** `gpu/raster/raster_pass.rs:129`: the upload bytes keep the largest frame's capacity, and the doc says that
  none does. Target: the doc, and `RasterPass::purge` from `purge_atlases`. Test: a 32 x 32 mask, flushed and purged:
  capacity 0.
- [ ] **DEV-5** `gpu/frame/gpu_timings/query_tracer/mod.rs:326,380`: past 8 breaks or 31 changes of kind, a frame
  publishes a part of its time as the whole. Target: `backdrop_breaks() -> Option<u32>`; `mark` sets `kinds_void` where
  it has no room; the docs name both causes. Tests: 9 breaks publish the default; a mark with no room voids the kinds.

## Batch 15: Looks and arcs

Files: `theme/{expander,tabs}.rs`, `theme/menu/menu_item.rs`, `primitives/math/domain/mod.rs`,
`primitives/geometry/circular_arc/mod.rs`, `primitives/brush/gradient/`, `shape/geometry/arc_geometry/`,
`primitives/file/mod.rs`.

- [ ] **PNT-1** `theme/menu/menu_item.rs:80`, `theme/expander.rs:78`, `theme/tabs.rs:142`: rows rest with square corners, so
  a keyboard focus ring is square on them and a menu row's hover fades out square. **Seen:** corners 0 at rest, 4
  hovered. Target: rest and disabled take `Chrome::NONE.with_corners(control)`. Tests: at control radius 13, all four
  states of the four looks carry 13; a focused expander header's outer band has 4.
- [ ] **PRM-2** `primitives/geometry/circular_arc/mod.rs:51`: a large start angle swallows the sweep. **Seen:** from 1e9 a
  quarter is a point. An arc turned by time steps visibly after some hours. Target: `domain::one_turn` in
  `ArcGeometry::place` and `ConicGeometry::axis_lanes`; `bbox` drops its own reduction. Tests, in 200 x 200:
  `arc(1e9, FRAC_PI_2)` spans (45.416, 154.584) to (183.789, 200) within 0.01; `arc(1e9, TAU)` the whole box.
- [ ] **PRM-4** `primitives/file/mod.rs:3`: the doc names `Duration::from_secs_f32`, which no theme goes through. Drop it.

## Batch 16: Public surface

The owner has agreed to every item here, and to the **PUBLIC** docs in the other batches.
Files: `shape/paint_animation/mod.rs`, `primitives/brush/gradient/`, `primitives/wgsl/gradient_fill.wgsl`,
`primitives/paint/image/image_placement.rs`, `window/{window_geometry,window_placement}.rs`, `driver/`,
`widgets/{color_strip,color_swatch}/mod.rs`, `primitives/geometry/rect/mod.rs`, `README.md`, `docs/API_SURFACE.md`.

- [ ] **API-1** `shape/paint_animation/mod.rs:118,195`: a one-shot starts at time zero unless told. **Seen:** the
  doc's own fade shows at full alpha at once. Target: `PaintRepeat` with its starts; `with_started_at` and
  `PaintTiming::started_at` go, the constructors begin with `Forever { started_at: ZERO }`, and `reduced` turns a
  `Once` into `Held` as today. About 25 sites. Tests: `Once` from 5 s over 240 ms gives 0.0 at 5 s, 0.5 at 5.12 s, 1.0
  at 5.24 s.
- [ ] **IN-2** `driver/locator.rs`, `driver/play.rs`: a step at a point that is not finite drops the move and plays
  the rest. **Seen:** a click at NaN clicks "One". Target: the check in `Locator::find`, and for a wheel in `play`
  before any input. Test: the step errs and nothing is clicked.
- [ ] **S3** `primitives/paint/image/image_placement.rs:83`: a sharp rect lets a `Fit::Natural` image overflow, any
  corner radius cuts it. Target: `resolve` crops `Natural` by UV on each axis past the base. Tests: 200 x 100 in 100 x
  100 at (40, 40) keeps the base with UV (0.25, 0) and size (0.5, 1); the encoder emits equal rects for corners 0 and
  4.
- [ ] **PNT-2** `primitives/brush/gradient/mod.rs:200`, `gradient_fill.wgsl:29`: a spread is accepted where it has no
  meaning. Target: `RadialGeometry::spread`; `Gradient::spread` and `with_spread` go, `FillKind::linear` and `conic`
  take none, and the shader clamps a linear's parameter. Test: at -0.0025 and 1.0025 it reads 0 and 1.
- [ ] **API-4** `primitives/math/domain/mod.rs:155`, `shape/record_store/mod.rs`, `text/shaper.rs`: a size that is
  NaN, infinite or negative draws nothing, held by a test. Target: `domain::length` on the size and the line height in
  `Ui::add_shape` and `Ui::probe_text`, `#[track_caller]`, with a `# Panics`; `is_font_length` still decides whether a
  glyph draws, and the docs state its 1e-4. Tests: NaN, infinity and -1 each panic in both, for the size and for the
  line height; 0.0 draws nothing.
- [ ] **API-2** `window/window_geometry.rs:6`: a type for persisting that cannot be persisted. Target: serde on both,
  as declared. Tests: a round trip through RON; widths 0, -1 and NaN each err.
- [ ] **API-3** `widgets/color_strip/mod.rs:49`, `widgets/color_swatch/mod.rs:42`: `ColorStrip::alpha` draws a NaN color as
  a black bar, and `ColorSwatch::new` panics later, at palantir's line. Target: `color.validate()` in both, with a
  `# Panics`. Test: both panic at the caller.
- [ ] **PRM-3** `primitives/geometry/rect/mod.rs:244`: with a radius past half a side that no fit made smaller it
  answers a point outside the rect. Target: `pub(crate)`, with "radii fitted to `self`" and a debug assert.
- [ ] **API-6** `primitives/input/interaction/scroll_delta.rs:38`, `response.rs:210` beside it, `text/run.rs:67`: a
  parameter's kind is not named. Target: `pan` checks its line height as a length; the other two docs state their
  coercion. Test: `pan(NaN, ..)` panics.
- [ ] **API-5** `README.md:226`: `key("ctrl+z".parse()?)` leaves its type open, by type reasoning. Target:
  `key(Shortcut::ctrl('z'))`, inside the README's harness doctest, so that it stays compiled.

## Batch 17: What a recovery settles on

Files: `gpu/device/{device_floor,gpu_instance}.rs`, `gpu/surface/surface_manager/mod.rs`,
`host/winit/{runtime,recovery_backoff}.rs`.

- [ ] **DEV-4** `gpu/surface/surface_manager/mod.rs:122`: a search while the driver resets can settle on a software
  renderer for the session. Not observed: that a driver in reset refuses its adapter. Target: `DeviceFloor`,
  `reopen(.., floor) -> Result<Option<Gpu>, SurfaceStartError>`, `RecoveryBackoff::floor`; `GpuSearch::run` answers
  `None` where its last search leaves every adapter, in place of its `expect`; `None` is a machine that offers a CPU
  device alone, which `recover` takes as a failed attempt; `Any` where the lost device was a CPU one. Tests: a search
  with only a CPU adapter answers `None` under `Gpu` and opens under `Any`; the floor is `Gpu` at the first failure
  and `Any` 5 s on.

## Batch 18: Showcase

Files: `ps/src/{lib,job}.rs`, `ps/src/pages/gpu_view.rs`, `ps/src/shot/{script,against}.rs`, `ps/examples/reel/main.rs`.

- [ ] **SC-1** `ps/src/lib.rs:41`: `run` holds the stderr lock until the window closes, so a log line from another thread
  blocks it; a font the scan cannot parse hangs the tour before its first window. Target: write in the error arm, with
  no lock held.
- [ ] **SC-2** `ps/src/pages/gpu_view.rs:92`: the travel since the press is added again in each frame, so the cube turns by
  the frame rate, and goes on under a still pointer. Target: `Cube::anchor`, taken at `started()`. Test: 100 px in one
  frame and in ten both give yaw 1.6.
- [ ] **SC-8** `ps/src/job.rs:50`: the last wake can record before the thread ends, so "step 40 of 40" stays with a dead
  button. Target: running is `done < STEPS` and the worker not finished. Test: a worker held past its last store: done
  40, not running.
- [ ] **SC-11** `ps/src/shot/script.rs:567` accepts an option twice; `ps/src/shot/against.rs:55` leaves an old
  `diff.png` beside "the same"; `ps/examples/reel/main.rs:91` accepts `--every 0`. Target: refuse, remove, a
  `NonZeroU64`. Tests: `click "A" button left button right` is `Extra("button")`; the old diff is gone.

## Batch 19: Tests and benches

Files: `ps/tests/{alloc,visual}/`, `input/bench.rs`, `renderer/frontend/bench.rs`, `gpu/raster/`, `gpu/backdrop/bench.rs`,
`widgets/text_edit/bench.rs`, `layout/cache/bench.rs`, `golden/`, `internals/module_order.rs`,
`renderer/frontend/composer/`, `src/bench/mod.rs`, `.github/workflows/ci.yml`. No shipped behavior changes.

- [ ] **SC-3** `ps/tests/alloc/fixtures/churn.rs:141`: the test of the shaped-buffer cache runs on the mono shaper and
  never reaches it. Target: `.text()`, a measured budget, and an assert that buffers were shaped.
- [ ] **SC-4** `ps/tests/visual/fixtures/widgets.rs:193`: the rounded-clip test has nothing under its clip. Target: a
  square black child; the corner reads clear, the center black.
- [ ] **SC-12** `ps/tests/visual/fixtures/format_change.rs:93`: a cache length of 1 cannot tell a new upload. Target: the
  texture's identity, or a count of uploads.
- [ ] **SC-5** `input/bench.rs:68`: overlays cover the buttons, so no hover or focus moves in the cases that name them.
  Target: the grid on top, a still and a crossing case, each asserting its premise.
- [ ] **SC-6** `renderer/frontend/bench.rs:79`: 1,024 blocks lie on one spot, so the solid arm composes one quad. Target: a
  canvas that spreads them, and an assert of 1,024 in both arms.
- [ ] **SC-7** `gpu/raster/text_backend/bench.rs:351`: `cache_churn/prepare` queues each raster and drains none, so its cost
  grows with its run. Target: a bench-only `RasterUploads::discard`, called after each tick.
- [ ] **SC-10** Benches that do not check the state they name: the selection in `text_edit/bench.rs:50`, the eviction in
  `text_backend/bench.rs:443`, one backdrop in `backdrop/bench.rs:122`, the restores in `layout/cache/bench.rs:150`.
- [ ] **SC-9** `.github/workflows/ci.yml`, `src/bench/mod.rs:64`: no lane runs a bench, and one without a GPU could not:
  **seen**, `PALANTIR_BENCH_NO_GPU=1 cargo bench-once` runs its 183 cases, then ends with status 1, as the damage sweep
  that follows them needs a device. Target: `Invocation::Everything` leaves out a study that times a GPU where the run
  has none, and says so; the study asked for by name still fails. The Linux job runs the command after the tests.
  Last in this batch, so the premises SC-5 to SC-10 assert run there too. Test: `Everything` without a GPU ends in
  success, `damage-sweep` without one in failure.
- [ ] **REN-1** `renderer/frontend/composer/tests/draw_order.rs:66`: the random order test draws nothing opaque and no
  backdrop, so prune, join and barriers meet only by hand. Target: `Drawn::cover`, a quarter of the quads opaque,
  `Kind::Backdrop` through `ticketed`, and an assert that counts both. Under 1 s.
- [ ] **REN-2** `renderer/frontend/composer/mod.rs:7`: the doc says that a turned polyline is culled by its points; it is
  by its turned box. Correct the doc.
- [ ] **G-1** `golden/mod.rs:262`: a golden of another size leaves no images, and an older failure's stay. Target:
  `Failure::report` an `Option`, the folder cleared first, the panic after. Test: 4 x 4 failed, then 4 x 5: both
  images, no diff.
- [ ] **M-1** `internals/module_order.rs:147`: `use crate::gpu;` hides an edge from the sub-order scan. No violation stands
  today. Target: `named_modules` marks a bare parent as a hidden path. Test: that text gives one.

## Batch 20: On another system first

Each starts with a run that decides whether it is done at all.

- [ ] **DEV-3** In the wgpu fork, `wgpu-hal/src/gles/{egl,wgl}.rs`: a failed swap on EGL is dropped, so the window stays
  frozen; on WGL it raises a validation error, which panics; a lost GL context is never read. No driver was made to
  fail. Target: a `lost` flag on both surfaces that the swap sets, the acquire answers and a configure clears;
  `SurfaceError::Lost` from WGL; a context that loses itself on a reset, read once a submit. Correct
  `docs/research/2026-10-30-device-loss.md:28`. Test, in the fork: the flag alone.
- [ ] **WINIT-2** `host/winit/window/system_facts.rs:191`: on macOS an animated maximize may store a size from its middle
  as the one to return to. Not settled: what `isZoomed` answers in mid-zoom. Log each `Resized` with it through one
  zoom; if none reads false after the first step, delete this item. Target, if one does: `NormalRect { cur, before_run }`,
  the older one taken where a run of resizes ends maximized. Test: 1600 x 1200 normal, 2000 x 1300 normal,
  2560 x 1440 maximized, at scale 2: 800 x 600.
