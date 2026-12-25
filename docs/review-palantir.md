# Review: palantir

The whole crate, its derive crate and its showcase, at `146e1eabd`, with most weight on who owns what and
on what calls what. Each shipped module was read, a few large files in part, and many tests by name alone,
so nothing here says that those are strong. Each defect marked **seen** was reproduced at that commit by a
throwaway test, and the number beside it is what the test printed. An unmarked one comes from reading and
a hand trace, and its test is written first and must fail before the fix. An expected value is derived by
hand: a test that disagrees on its first run means the value is derived again, not pasted.

Paths are relative to `palantir/`; one that starts at a module (`widgets/…`, `gpu/…`) is under
`src/`, and `ps/` is `palantir-showcase/`. A name such as `UI-1` is an item of the plan, and each
has one entry there.

- [Part 1: Proposal](#part-1-proposal): the causes, the target, the decisions
- [Part 2: Plan](#part-2-plan): 20 batches, 128 items

# Part 1: Proposal

The crate's shape is right and stays. No import runs against the stated module order, ownership is a
tree with no cycle, no shared handle has to go, and one frame path serves every host. What is wrong
is smaller and repeats: a fact is read from the wrong moment, or a key leaves out what it stands for.
The target gives each such fact one place where it is checked. It moves no layer.

**No decision waits for an answer.** The ones that change the public API or what a person sees were put
to the owner and stand with the others under [Decisions](#decisions).

## Root causes

Ordered by what they cost a person using an app.

1. **What a key names is not what is painted.** Damage, the cascade skip and the paint-only frame
   each compare a key and trust it. The content hash lets a difference in the high half of a word
   never reach the low half, and gives a leading zero no trace, so a mirrored line or an added first
   point repaints nothing. The skip leaves out the offer a node was measured at, a run's cut and its
   padding, the icon set and the image a retained tree draws, and the rounding the composer does
   before a zoom. (PRM-1, PRM-2, LAY-1, DMG-1, DMG-2, REN-1, SHP-1, SHP-2, SHP-3; DMG-3, API-2,
   API-3, API-6 and REN-3 are why no test saw them)
2. **The end of a gesture shares a frame with what it ends.** A frame shows one state a button, so a
   release that lands with a move hides the move, a canceled touch reads as a release, and a close
   filed in the first of two frames is overwritten by the second. The latch itself asks nobody
   whether the widget drags. (INP-1, INP-2, INP-3, INP-8, INP-9, API-1, EDT-3, EDT-5, HRN-3, HRN-4)
3. **A pass reads the last layout, and nothing asks whether this one kept it true.** Hover, a
   scroll's clamp, a popup's anchor, a strip's overflow and a nested scroll's place all come from the
   layout before. When the new one moves them, the frame ends and no other is asked for. (UI-1,
   DOC-1, DOC-2, DOC-5, OVL-6)
4. **"No width binds" is taken for "the natural shape is right".** It is right for a run of one line
   only. The same gap in the drivers offers an endless width where a finite one is known. Beside it,
   the text path and the bidi algorithm disagree on what ends a paragraph, which panics. (TXT-1,
   TXT-2, TXT-3, LAY-2, LAY-3)
5. **The host's close waits for something the system need not send**: a redraw of a hidden window, or
   an event macOS never raises. Input composition has the same gap between two fields. (WIN-1, WIN-2,
   WIN-3)
6. **A fact about an overlay is inferred from a stand-in**: "Escape is mine" from "no scope claims
   it", "opened" from "had no rect", "the keyboard opened it" from "the ring shows". Each is wrong in
   a case a person reaches. (OVL-1, OVL-2, OVL-3, OVL-4, OVL-9, OVL-10)
7. **A value is fixed when it is asked for, or kept at the wrong scope.** A delayed repaint asked by
   each record piles up; a screenshot takes the size of the ask; the per-host image share is reset per
   window; window facts of a frame and of the window share one life. (FRM-1, FRM-2, FRM-3, OWN-1,
   OWN-2, OWN-3, OWN-4)
8. **Shader ends and seams have no coverage test**, so goldens record what is drawn, right or not.
   (ATL-1, ATL-3, ATL-4, REN-2, PRM-5)
9. **A value widget writes more than it was given.** It rebuilds a whole color from bytes, rounds a
   step away, or stores a stand-in for a value it cannot show. (THM-1, THM-2, EDT-4, EDT-5, EDT-6,
   EDT-7, PRM-3, PRM-4)

The rest are single faults with no common cause; the plan holds them beside the code they touch.

## Data structures

Every type below is new or changed. A field not shown is unchanged, and `// …` stands for those. No
type here is `pub` unless it says so. Derives follow the neighbors in the file: `Debug` on all,
`Clone, Copy, PartialEq` on the plain ones.

### Keys that name what is painted

```rust
// src/common/hash/mod.rs
pub(crate) struct Hasher(FxHasher);
impl Hasher {
    /// Starts from a nonzero odd constant, so a leading zero word leaves a trace.
    pub(crate) const fn new() -> Self;
}
/// The high half folded into the low one: FxHasher's step carries a difference upward only.
const fn folded(word: u64) -> u64;      // word ^ (word >> 32); `write_u64` and `write_usize` use it
//   `write_u128` writes its two halves through `write_u64`
```

The hash that every retained key goes through. The fold is a bijection, so no difference of one word
is lost; `folded` inside the writers is what enforces it for every caller. A stream of unknown
length writes its count first: `RecordStore::record_polyline` and `Mesh::content_hash`.

```rust
// src/primitives/layout/offer.rs
/// The offers one measure answers alike under, as one value: the bound it holds from, or the offer
/// itself where it holds at that alone or is unbounded.
pub(crate) const fn class(stable_from: f32, offer: f32) -> f32;

// src/layout/plane_layout.rs
pub(crate) struct PlaneLayout {
    pub(crate) rect: Vec<Rect>,
    /// Per node, the `offer::class` it was measured at, per axis.
    pub(crate) offer_class: Vec<Size>,
    /// Over `rect` and `offer_class`.
    output_hash: ContentHash,           // was rect_hash
    // …
}
impl PlaneLayout {
    /// Fills `offer_class` from what the measure left and hashes it with the final rects: the one
    /// writer of both.
    pub(super) fn finish(&mut self, measure: &MeasureCols);        // was hash_rects
}

// src/cascade/cascade_input_hash.rs
impl CascadeInputHash {
    pub(crate) fn finish(prefix: &Hasher, layout_rect: Rect, offer_class: Size,
                         outside: Option<Size>, invisible: bool) -> Self;
}
```

A node's inner rects follow from its authoring, its own rect **and the class of its offer**.
`PlaneLayout::finish` writes the whole column in the loop that hashes the rects, from
`MeasureCols::{stable_from, available}`, so no node keeps a stale class. For that
`restore_after_cache_hit` brings the two columns back on every hit, not under `cache_rebuild` alone. A
node below a collapsed one was never measured; its class is the NaN of `UNMEASURED`, the same bits each
frame, as the column is hashed by its bits.

```rust
// src/ui/frame_runtime/mod.rs
pub(super) struct RecordBaseline {
    /// Sets freed: a retained tree may draw one.
    pub(super) icon_epoch: u32,
    /// Registered images rewritten or freed.
    pub(super) image_epoch: u32,
    // …
}

// src/icons/icon_registry/mod.rs
struct Inner { slots: Vec<Slot>, free: Vec<u16>, released: Vec<IconSetId>, epoch: u32 }
impl IconRegistry { pub(crate) fn epoch(&self) -> u32; }      // counts drains that freed a set, wrapping

// src/image_registry/mod.rs
pub(crate) struct ImageRegistry { inner: Rc<RegistryInner> }
struct RegistryInner { store: Option<Rc<dyn ImageStore>>, epoch: Cell<u32> }
impl ImageRegistry { pub(crate) fn epoch(&self) -> u32; }     // counts `ImageHandle::update` and frees

// src/scene/node/panel_extras.rs
impl PanelExtras {
    /// Whether measure and arrange read nothing but defaults here; a transform is not theirs.
    pub(crate) fn is_layout_default(&self) -> bool;
}
```

A paint-only frame runs only under an unmoved baseline, and `take_frame_plan` compares the whole
struct, so a field added there cannot be forgotten.

```rust
// src/cascade/mod.rs
pub(crate) struct OwnedPaint {
    /// What the pixels follow from, taken past the row's own hash: a text row's shaped key and its
    /// block's unclipped screen rect, any other row's unclipped screen rect.
    pub(crate) truth: ContentHash,
    // …
}
// src/cascade/paint_rect.rs
/// What a run's pixels follow from that its content hash leaves out: the padding that places an
/// anchored run, and the shape measure gave it.
fn run_state(anchor: TextAnchor, padding: Spacing, shaped: ShapedText) -> ContentHash;
```

`truth` exists for the oracle alone, so a wrong row hash is no longer wrong on both sides.

### Input: presses, their travel and their end

```rust
// src/cascade/mod.rs
pub(crate) struct PressTarget { pub(crate) id: WidgetId, pub(crate) sense: Sense }
pub(crate) struct PressTargets { pub(crate) click: Option<PressTarget>, pub(crate) focus: Option<WidgetId> }

// src/input/capture.rs
struct Press { target: WidgetId, drag: PressDrag, /* … */ }
/// Where a press stands on the way to a drag.
enum PressDrag {
    /// Its target senses no `DRAG`: travel ends the multi-click run and nothing else.
    Never,
    /// Not past the threshold yet.
    Pending,
    Started,
    Active,
}
/// What one pointer move did to a button's press.
pub(super) enum PressMotion {
    Still,
    /// It latched the drag now.
    Latched,
    /// It carried a drag latched before.
    Traveled,
}
impl Capture {
    pub(super) fn begin_press(&mut self, target: PressTarget, pos: Vec2, kind: PointerKind,
                              now: Duration, interval: Duration);
    pub(super) fn travel_to(&mut self, pos: Vec2) -> PressMotion;
}

// src/input/input_queue/mod.rs
pub(crate) struct InputQueue {
    /// Buttons whose latched drag moved this frame: its end waits, so the travel is read first.
    traveled: [bool; PointerButton::COUNT],
    // …
}
impl InputQueue {
    pub(super) const fn note_travel(&mut self, button: PointerButton);
    pub(super) fn note_key(&mut self, press: KeyPress);       // a command is `!press.types_text()`
}

// src/primitives/input/…: pub enum InputEvent                                   (public)
    /// The system took the press back, as it cancels a touch: the gesture is cut, not released.
    PointerCanceled(PointerButton),
```

A press latches a drag only when its target senses `DRAG`; `begin_press` is the one place that reads the
sense, as it picks `Never` or `Pending`. A press that may not drag and one that did are thus one enum,
and cannot both hold. Past the threshold a `Never` press ends its run and takes the count 1, so a
slipped second press is no double click. `traveled` holds back a release, a cancel and a lost focus,
never a move, so a drag still takes all its moves of a frame. `Input::held_text` goes: `apply_held`
takes `queue.text` out for the call and puts it back.

### What a pass read from the layout before it

```rust
// src/ui/layout_reads.rs
/// What this pass took from the layout before it, checked against the layout it made. Cleared as a
/// pass opens, capacity kept.
#[derive(Default)]
pub(crate) struct LayoutReads { scrolls: Vec<ScrollHold>, anchors: Vec<AnchorRead> }
impl LayoutReads {
    pub(crate) fn clear(&mut self);
    pub(crate) fn hold_scroll(&mut self, hold: ScrollHold);
    pub(crate) fn anchor(&mut self, widget: WidgetId, rect: Option<Rect>);
    /// Whether the layout just made leaves any of them false.
    pub(crate) fn is_stale(&self, arranged: &Arranged) -> bool;
}
/// A settled scroll recorded away from its start.
pub(crate) struct ScrollHold { outer: WidgetId, bars: ScrollbarsDef, content_margin: Spacing }
/// Where an open overlay hung from; `None` where its trigger had no rect yet.
struct AnchorRead { widget: WidgetId, rect: Option<Rect> }

// src/scene/scrollbars_def.rs
impl ScrollbarsDef {
    /// The farthest settled offset over `content` in a box `outer`, `margin` past its far edges.
    /// The one formula: `ScrollState::natural_bounds` calls it too.
    pub(crate) fn farthest(&self, outer: Size, content: Size, margin: Spacing) -> Vec2;
}

// src/input/mod.rs
impl Input {
    /// Whether the pointer hovers another widget than the last record pass read.
    #[must_use]
    pub(crate) fn settle(&mut self) -> bool;
}
// src/ui/frame_runtime/mod.rs
pub(crate) struct FrameRuntime { hovers_carried: u8, /* … */ }
impl FrameRuntime {
    /// Whether a hover this frame's own layout moved takes the next frame; at most
    /// `MAX_CARRIED_HOVERS` = 8 in a row, then an error in the log.
    pub(super) fn carry_hover(&mut self, moved: bool) -> bool;
}
```

One list a window and one check a pass. A stale read asks for a relayout, the route that exists and
is bounded by `MAX_CARRIED_RELAYOUTS`. Hover takes the next frame and not a second pass, as a widget
that hides while hovered would otherwise swing inside one frame. Bounds: a hold for each scroll away
from its start, an anchor for each open overlay.

```rust
// src/widgets/scroll/viewports.rs
pub(super) struct Viewports { stamp: PassStamp, cur: Vec<Viewport>, last: Vec<Viewport> }
struct PassStamp { frame: u64, pass: RecordPass }
impl Viewports {
    /// The innermost scroll around focus that can move along `axis`, as the wheel would reach it.
    pub(super) fn key_owner(&self, ui: &Ui, axis: Axis) -> Option<WidgetId>;
}
// src/widgets/tabs/tab_strip.rs
struct StripState {
    /// Whether the chevron stood beside the band the rects were read from.
    chevron: bool,
    // …
}
```

`last` always holds the scrolls of the layout being read. A chip counts as shown only when the band
that panned to it is the band that was drawn.

### Text: hard lines and the width that binds

```rust
// src/text/hard_lines.rs
/// Whether `c` ends a hard line: a UAX #14 mandatory break or a UAX #9 paragraph separator.
pub(crate) const fn is_hard_break(c: char) -> bool;   // LF VT FF CR, U+001C..=U+001E, U+0085, U+2028, U+2029
pub(super) struct HardLine<'a> {
    pub(super) text: &'a str,
    /// The break's own bytes: empty on the last line alone, `"\r\n"` whole.
    pub(super) ending: &'a str,
}

// src/text/wrap/mod.rs
pub(super) enum WrapCommit { /** One line that nothing cuts. */ Root, Bound(WrapBound) }
impl WrapBound {
    /// The largest width a key holds: cuts nothing, and still keeps to one line.
    pub(super) const WIDEST: f32;
}
impl TextWrap {
    /// What a run shapes at under `offered_px`, `None` where nothing binds.
    pub(super) fn commit(self, offered_px: Option<f32>, halign: HAlign,
                         root: impl FnOnce() -> TextRoot) -> WrapCommit;
}

// src/text/system.rs
struct TextReuseEntry { natural: Option<WrapSlot>, /* … */ }
impl TextSystem {
    /// The run as an intrinsic query sees it: the root, or a truncating run's first line.
    pub(crate) fn natural(&mut self, slot: TextRunSlot, request: TextShapeRequest<'_>,
                          wrap: TextWrap) -> TextRoot;
}
```

`commit` is the one decision, for layout and for the probe:

| policy | offer | root | answer |
|---|---|---|---|
| truncating | any | one line that fits | `Root` |
| truncating | `Some(w)` | else | `Bound(w)`, as now |
| truncating | `None` | several lines | `Bound(WIDEST)` |
| `SingleLine`, `Scroll` | any | one line | `Root` |
| `SingleLine`, `Scroll` | any | several lines | `Bound(root width + 1)`, fit `Wrap` |
| wrapping | `Some(w)` | any | as now |
| wrapping | `None` | one line, several | `Root`, `Bound(root width + 1)` |

The extra pixel keeps a line whose float sum lands on the bound from wrapping, and moves nothing, as
queries subtract the run's left edge. `FittedWrap`, `TextWrap::fitted` and `TextSystem::root` go.

```rust
// src/text/subpixel_origin.rs
pub(crate) struct SubpixelOrigin { /** `y` is the nearest row. */ pub(crate) pixel: IVec2, pub(crate) x_bin: u8 }
```

### Frames, window facts and screenshots

```rust
// src/window/window_frame_state.rs
/// What holds for one frame; cleared as its output drains.
pub(crate) struct WindowEdges { pub(crate) close_requested: bool, pub(crate) shown_again: bool }
/// Where the window sits, as of the last frame the host tried.
pub(crate) struct WindowPlace { pub(crate) placement: WindowPlacement, pub(crate) restored_size: Option<Size> }
pub(crate) struct WindowFrameState {
    pub(crate) edges: WindowEdges,
    pub(crate) place: WindowPlace,
    pub(crate) screenshot: Option<Box<Screenshot>>,
}

// src/window/screenshot.rs
pub(crate) struct ScreenshotRequest {
    /// Logical, as asked; `None` is the whole window of the frame that paints it.
    pub(crate) region: Option<Rect>,
    pub(crate) id: ScreenshotId,
}
// src/ui/window_frames/present/screenshot_lane.rs
/// Every image the window owes, asked or on its way back: at most `MAX_PENDING_SCREENSHOTS`.
pub(crate) struct ScreenshotLane {
    asks: Vec<ScreenshotRequest>,
    pending: VecDeque<PendingScreenshot>,
    next: Option<ScreenshotId>,
}
impl ScreenshotLane {
    pub(crate) fn ask(&mut self, region: Option<Rect>) -> Result<ScreenshotId, ScreenshotError>;
}

// src/ui/host_seam.rs
pub(crate) struct HostSeam { screenshots: ScreenshotLane, /* … */ }

// src/ui/window_frames/mod.rs
pub(crate) struct WindowSpec {
    /// The first frame's target and scale where the host knows them; `None` for an offscreen host.
    pub(crate) opens_at: Option<FrameSpec>,
    // …
}
impl FrameRuntime {
    pub(super) fn new(preferences: ResolvedPreferences) -> Self;
}
// src/ui/frame_runtime/wakes.rs                                    in place of wake.rs
/// When the window next frames with nobody asking.
pub(super) struct Wakes {
    /// The soonest `request_repaint_after` of the last record: a full record. The next one clears it.
    record: Option<Duration>,
    /// The next step of a paint animation: a paint-only frame. Set as each frame closes.
    step: Option<Duration>,
}
pub(super) struct FiredWakes { pub(super) record: bool, pub(super) step: bool }
impl Wakes {
    pub(super) fn ask_record(&mut self, at: Duration);              // the sooner one stays
    pub(super) const fn set_step(&mut self, at: Option<Duration>);
    /// The later of the two where they stand less than `refresh` apart, so one frame serves both.
    pub(super) fn next(&self, refresh: Duration) -> Option<Duration>;
    pub(super) fn take(&mut self, now: Duration) -> FiredWakes;
    pub(super) const fn clear(&mut self);
}

// src/ui/window_frames/present/mod.rs
pub(crate) struct CpuFrame<'f> { pub(crate) recorded: RecordedFrame, pub(crate) built: Option<BuiltFrame<'f>> }
pub(crate) enum BuiltFrame<'f> { CopyBackbuffer, Paint(PaintJob<'f>) }
// src/host/host_device.rs
impl HostDevice {
    /// `None` where nothing paints or the device is lost.
    pub(crate) fn to_submit<'f>(&self, built: Option<BuiltFrame<'f>>) -> Option<BuiltFrame<'f>>;
    pub(crate) fn submit(..) -> PresentDamage;                // no longer an `Option`
}
```

The drain clears `edges` and leaves `place`. The bound of 8 is `asks.len() + pending.len()`, so
`WindowRequests::{screenshots, screenshots_owed, next_screenshot}` go with the three places that
restated the count. A frame with nothing to paint is `built: None`, not a variant each host filters.

### The winit host

```rust
// src/host/winit/mod.rs
pub struct WinitHost<T: 'static> { event_loop: EventLoop<UserEvent<T>>, driver: HostDriver<T> }
/// The `ApplicationHandler`: what the loop calls into while `run` owns the loop itself.
struct HostDriver<T: 'static> { phase: HostPhase<T>, handle: HostHandle<T> }

// src/host/winit/user_event.rs: UserEvent
    /// The system asks the app to quit: every window gets a close request, which it may veto.
    CloseRequested,

// src/host/winit/window/mod.rs
/// Why a window's frame runs now.
pub(super) enum FrameTurn {
    /// The platform's redraw: skipped while hidden or before `earliest_redraw_at`.
    Redraw,
    /// The platform asks the window to close: always runs, as only the app can veto, and presents
    /// nothing, as a hidden window's redraw may never come and its acquire may block.
    Close,
}
impl FrameTurn { fn runs(self, hidden: bool, held: bool) -> bool; }
impl Window {
    pub(super) fn frame<T: App>(&mut self, turn: FrameTurn, core: &mut HostCore, app: &mut T,
                                commands: &mut WindowCommands) -> Option<RanFrame>;
}
// src/host/winit/runtime.rs
impl<T: App> WinitRuntime<T> {
    pub(super) fn draw(&mut self, slot: WindowSlot, turn: FrameTurn) -> Result<(), WinitHostError>;
    /// Ask every window to close, each through its own frame.
    pub(super) fn request_close_all(&mut self) -> Result<(), WinitHostError>;
}

// src/host/winit/window/present_schedule.rs
pub(super) enum AcquireOutcome { /** Drawn and not presented. */ Withheld, /* … */ }
pub(super) enum Wake { Now, At(Duration), Idle }              // `After` goes
pub(super) struct PresentDecision {
    pub(super) rebuild: bool,
    pub(super) wake: Wake,
    /// The least wait before the next frame, whatever asks for it.
    pub(super) retry_after: Option<Duration>,
}

// src/window/window_output.rs
/// Where the input method shows its candidates, and the widget it composes for.
pub(crate) struct ImeArea { pub(crate) owner: Option<WidgetId>, pub(crate) rect: Rect }
pub(crate) struct WindowOutput { pub(crate) ime_area: Option<ImeArea>, /* … */ }
// src/host/winit/window/applied_levels.rs
enum ImeChange { Enable(Rect), Move(Rect), Restart(Rect), Disable }

// src/host/winit/platform/quit_requests.rs                                       macOS alone
/// Answers the quit Apple event in place of AppKit, whose handler ends the process.
pub(super) struct QuitRequests { observer: Retained<QuitObserver> }
/// An Objective-C class of its own, holding `on_quit`; its one method is the event's handler.
struct QuitObserver;
impl QuitRequests { pub(super) fn follow(on_quit: impl Fn() + 'static) -> Self; }   // Drop unregisters
// every platform file
/// End the input method's composition in `window`, committing nothing.
pub(super) fn discard_composition(window: &WinitWindow);
```

`Window::{close_requested, inner}` go: the first is `turn == FrameTurn::Close`, the second is
`WindowSurface::wanted`. A frame withheld was built, so `build_paint` left `DamageBase::Discarded` and
the next one paints whole, as after a failed acquire. `earliest_redraw_at` is the one floor, the later
of the reduced-rate slot and `retry_after`. `next` never carries a wait that must hold.
`SystemWatch::follow` takes `on_quit` on every platform; Linux and Windows never call it.

### Overlays

```rust
// src/input/scopes.rs
impl Scopes {
    /// Whether `owner` itself holds the grant; never the answer for content outside every scope.
    pub(super) fn grants(&self, class: KeyClass, owner: WidgetId) -> bool;
    /// The last recorded root on the blocking plane.
    pub(super) fn blocking_root(&self, cascade: &Cascade) -> Option<WidgetId>;
}
// src/input/focus.rs
impl Focus { /** A key acted on the focused widget: its ring shows. */ pub(super) const fn acted_by_key(&mut self); }
// src/cascade/mod.rs
impl Cascade {
    /// Focus below the blocking plane, or none, enters the overlay that blocks.
    pub(crate) fn tab_domain(&self, focused: Option<WidgetId>, blocking: Option<(Plane, WidgetId)>) -> TabDomain;
    /// Whether a row over `widget` at `pos`, not inside it, passes `filter`.
    pub(crate) fn is_covered(&self, pos: Vec2, widget: WidgetId, filter: impl Fn(Sense) -> bool) -> bool;
}
// src/ui/mod.rs
impl Ui {
    pub(crate) fn shortcut_granted_to(&mut self, owner: WidgetId, shortcut: impl Into<Shortcut>) -> bool;
    /// The one way a key activates a control.
    pub(crate) fn activate_by_key(&mut self, response: &mut Response);
}
// src/widgets/menu/mod.rs
pub struct TriggerOwned { trigger: TriggerSource, at_pointer: bool }              // private fields, as now
/// `Id` is resolved as the menu shows, so its rect and its disabled state are this frame's.
enum TriggerSource { Response(TriggerFrame), Id(WidgetId) }
// src/primitives/layout/anchor/mod.rs
impl Anchor { /** Placed at `point`, with the room the asked rect gives. */ pub(crate) fn held_at(self, point: Vec2) -> Self; }
```

"Opened" has one definition, in `OverlayScope::claim`: seen now, and `Cascade::root_of(owner)` is
`None` from the last pass.

### Strokes, coverage and the zoom

```rust
// src/renderer/frontend/composer/transform_stack.rs
impl TransformStack {
    /// `rect` scaled by the zoom and the display and landed per `edges`, then moved exactly.
    pub(super) fn physical_rect(&self, rect: Rect, edges: EdgeRounding) -> Rect;   // signature as now
}
// src/shape/geometry/arc_geometry/mod.rs
pub(crate) struct ArcGeometry { pub(crate) local_rect: Option<Rect>, pub(crate) start_angle: f32, pub(crate) extent: ArcExtent }
/// A closed arc has no ends, so an undashed stroke of it takes no cap.
pub(crate) enum ArcExtent { Sweep(f32), Closed }
```

```wgsl
// curve_pipeline/shader.wgsl, in place of cap_t: the signed distance past each end along the tangent,
// negative inside, -1e4 for an end this instance does not have.
@location(1) ends: vec2<f32>,
@location(n) @interpolate(flat) cap_reach: f32,       // 0 for butt, half the width for square and round
// primitives/wgsl/antialias.wgsl: coverage at `d` from the edge of a shape whose half-width is `half_width`.
fn palantir_shape_coverage(d: f32, half_width: f32) -> f32
```

A polyline joint tiles the plane with half-open regions, tested at the exact pixel center. With `x` the
pixel from the joint, `d_a` the direction into it, `d_b` out of it and `n = d_a + d_b`:

| piece | keeps |
|---|---|
| the segment that ends there | `dot(x, d_a) <= 0` and `dot(x, n) <= 0` |
| the segment that starts there | `dot(x, d_b) > 0` and `dot(x, n) > 0` |
| the join | `dot(x, d_a) > 0` and `dot(x, d_b) <= 0` |

`CurveInstance`'s `t0, t1` lanes hold the segment's own unit direction for `CurveKind::SEGMENT`, whose
range is always 0 to 1, so both sides test one f32 value.

### The device

```rust
// src/gpu/resource/wgpu_image_store.rs
/// What one display frame may still write, over every window.
struct FrameShare { frame: u64, left: u32 }
// ImageStore::advance_streams(&self, frame: u64): `frame` is the shared text clock's reading.

// src/gpu/atlas/scratch_cache/mod.rs
impl ScratchCache {
    /// Whether a texture of `held` serves an item of `size`: covers it within `REUSE_AREA_FACTOR`.
    fn serves(&self, held: UVec2, size: UVec2) -> bool;
    pub(crate) fn holds(&self, id: ScratchId, size: UVec2) -> bool;
}
impl AtlasPool { /** False too where `size` now belongs on a page. */ pub(crate) fn scratch_holds(&self, id: ScratchId, size: UVec2) -> bool; }

// src/gpu/wgpu_backend/render_stream.rs
impl RenderStream { /** Drop what no coming frame reads: a stale backbuffer, the canvases. */ pub(crate) fn purge(&mut self); }

// src/gpu/frame/gpu_timings/mod.rs
impl GpuTimings { /** `Off` on a device that writes no timestamps. */ pub(crate) fn new(gpu: &Gpu, period_ns: f32, features: wgpu::Features) -> Self; }
//   the `WallClock` variant and `for_runs` move behind `internals`; `query_tracer::Slot` gains `frame: u64`

// src/gpu/gpu_paint/gpu_views.rs
pub(crate) struct GpuViewEntry { recorded_at: u64, /* … */ }
impl GpuViews { pub(crate) fn sweep(&mut self, removed: &WidgetIdSet, frame: u64); }

// src/gpu/wgpu_backend/frame_painter.rs
/// One frame's passes, recorded: the backend read, and what the frame fixes for all of them.
pub(super) struct FramePainter<'a> {
    backend: &'a WgpuBackend,
    pipelines: PassPipelines<'a>,
    effect_kinds: &'a [KindId],
    blit: &'a wgpu::RenderPipeline,
    buffer: &'a RenderBuffer,
    viewport: ViewportPush,
    target: FrameTarget<'a>,
    out: RenderTarget<'a>,
    surface_view: Option<&'a wgpu::TextureView>,
    clear: wgpu::Color,
    scissors: &'a RepaintScissors,
}
struct Segment { segment: MainSegment, runs: RunSpan, load: ColorLoad }
impl<'a> FramePainter<'a> {
    pub(super) fn record(&self, encoder: &mut wgpu::CommandEncoder, timings: &mut GpuTimings) -> MainPassRecord;
}
// src/gpu/wgpu_backend/atlases.rs
/// The pool, its textures and the group that binds them, committed in one order.
pub(super) struct Atlases { pool: AtlasPool, textures: AtlasTextures, group: AtlasGroup }
impl Atlases { pub(super) fn commit(&mut self, ctx: &mut GpuCtx<'_>); }

// src/gpu/resource/viewed_texture.rs
/// A texture and its default view, made together and replaced together.
pub(crate) struct ViewedTexture { pub(crate) texture: wgpu::Texture, pub(crate) view: wgpu::TextureView }
impl ViewedTexture { pub(crate) fn new(gpu: &Gpu, spec: TargetSpec<'_>) -> Self; }
// src/gpu/texel.rs
pub(crate) struct TexelRegion<'a> { pub(crate) texture: &'a wgpu::Texture, pub(crate) rect: URect }
impl TexelRegion<'_> { pub(crate) fn copy_onto(self, encoder: &mut wgpu::CommandEncoder, to: &wgpu::Texture, at: UVec2); }
```

`FrameSteps`, `FrameDraw`, `MainPass`, `SegmentPass`, `staging_target::Target` and
`atlas_textures::Bound` go.

### Effects

```rust
// src/effect/effect_registry.rs
/// The effect a shape paints; `paints` is `None` where its alternative is nothing.
pub(crate) struct ResolvedEffect { pub(crate) paints: Option<EffectId>, pub(crate) image_slots: u8 }
impl EffectRegistry { pub(crate) fn resolve(&self, name: CheckedEffectName, reductions: Reductions) -> ResolvedEffect; }
// LoadedEffect::image_slots goes; `module.image_slots` is the one copy, and a name keeps it as it
// keeps its types.
```

### Fields, numbers and colors

```rust
// src/widgets/bound_num/mod.rs
impl BoundNum<'_> {
    /// Past the slot's range it is the nearest end; `None` for text that is no number.
    fn parse(&self, text: &str) -> Option<Num>;
    /// What one arrow moves this value by: `step`, at least 1 on an integer; with no step `free`, at
    /// least one unit of the last decimal.
    pub(crate) fn arrow_step(&self, step: Option<f64>, free: f64, decimals: usize) -> f64;
}
// src/widgets/drag_value/mod.rs
struct Scrub { /** The stored bits the scrub began from. */ origin: Num, speed: f64, travel: f32 }
struct ScrubEnd { changed: bool, committed: bool }
impl Scrub {
    /// End the scrub where it stands. The release and the editor's opening both call it.
    fn end(self, value: &mut BoundNum<'_>, rule: StoreRule) -> ScrubEnd;
}
// src/widgets/text_edit/session.rs
/// Whether the field is in a session, and what the session owes: the one copy.
pub(super) struct EditSession { last: SessionPass, commit_pending: bool }
/// What one pass tells the session: `held` is focus or the field's own open menu.
pub(super) struct SessionInput { frame: u64, held: bool, disabled: bool, changed: bool, ended: Option<EditEnd> }
pub(super) struct SessionOutcome { pub(super) gained: bool, pub(super) lost: bool, pub(super) committed: bool }
impl EditSession {
    fn was_held(&self, frame: u64) -> bool;
    fn roll(&mut self, pass: SessionInput) -> SessionOutcome;
    fn forget(&mut self);
}
// src/widgets/color_picker/mod.rs
/// `settled` itself where it reads as `number`, so a scrub back keeps the digits the chip hides.
fn named(number: i64, top: f32, settled: f32) -> f32;
fn with_channel(shown: RgbaF32, settled: RgbaF32, channel: usize, byte: u8) -> RgbaF32;
// src/widgets/splitter/mod.rs
struct Seam { /** The first pane as arranged. */ first: f32, /** Both panes' extents. */ span: f32, min_pane: f32, min_ratio: f32 }
impl Seam { fn size_at(self, shape: SplitSize, first: f32) -> SplitSize; }
struct SeamDrag { first: f32, start: SplitSize }

// src/theme/{toggle,checkbox,radio,switch}.rs                                    (public)
pub struct ToggleTheme { pub unchecked: StatefulLook, pub checked: StatefulLook, pub indicator: RgbaF32,
                         pub box_size: f32, pub gap: f32, pub defaults: SlotDefaults }
pub struct CheckboxTheme { pub toggle: ToggleTheme, pub check_width: f32, pub check_points: [Vec2; 3] }
pub struct RadioTheme { pub toggle: ToggleTheme, pub dot_inset: f32 }
pub struct SwitchTheme { pub toggle: ToggleTheme, pub knob_unchecked: RgbaF32, pub knob_inset: f32, pub track_aspect: f32 }
//   each of the three: `from_parts(&Palette, &Metrics)`, in place of `ToggleTheme::{checkbox, radio, switch}`
```

### The public additions

```rust
impl Ui { /** The topmost widget that senses the pointer where it is, a held press or not. */ pub fn drop_target(&self) -> Option<WidgetId>; }
impl Drag { /** Stopped or cut. */ pub const fn ended(self) -> bool; }            // today crate-private
impl fmt::Display for ShortcutMods {}
impl ScrollDelta { pub fn wheel_zoom(self, step: f32, line_px: f32) -> ZoomFactor; }
```

### The harness and the checks

```rust
// src/driver/locator.rs
/// Where `widget` takes the input: its center moved by `offset`, tested there while it is inside.
fn reached(ui: &Ui, widget: &InspectedWidget, offset: Vec2, locator: impl Fn() -> String) -> Result<Found, LocateError>;
// src/host/harness/mod.rs
/// The commands filed since the last public call that ran frames began; one close a token and call.
struct WindowLog { commands: Vec<WindowCommand>, open: Vec<WindowToken> }
impl WindowLog { fn begin(&mut self); fn file(&mut self, commands: impl IntoIterator<Item = WindowCommand>); }

// src/internals/oracle_scene.rs: the one scene of the damage oracle, with the knobs of both today's copies
// src/damage/tests/support.rs
/// A window whose every frame the oracle checks.
pub(super) struct Rig { pub(super) h: Harness, oracle: Oracle }
// ps/tests/visual/fixtures/page_oracle.rs
/// One step of a session drawn from a `SeededRng`.
enum Step { Hover(Vec2), Press(PointerButton), Release(PointerButton), Wheel(WheelDelta), Key(Key), Resize(UVec2), Advance(Duration) }
// src/internals/module_order.rs
/// The lines that name a module past the order's sight: `super::` and `palantir::`.
fn relative_paths(text: &str) -> Vec<&str>;
```

## Ownership graph

One thread owns every frame, and no lock is taken in it. `(new)` marks what the target adds, `(gone)`
what it removes; a line without a mark is as it stands.

```text
main thread
WinitHost<T>
├─ owns event_loop: EventLoop (the Option around it: gone)
└─ owns driver: HostDriver (new)                 run() splits the two, so the loop borrows only this
   ├─ owns HostHandle<T>
   │  ├─ channel EventLoopProxy → main thread    winit's queue; Repaint held to one a window by WakeLatch
   │  └─ shared Arc<FrameLog { Mutex, Condvar }>
   └─ owns HostPhase   Bootstrap | Failed | Running(Box<WinitRuntime<T>>)
      └─ WinitRuntime<T>        drops in this order: app, surfaces, core, windows, handle, system
         ├─ owns app: T
         ├─ owns SurfaceManager ─ shared Arc<dyn InstanceDisplay>
         ├─ owns HostCore
         │  ├─ owns HostCpu     takes SystemPreferences before any window opens (new)
         │  │  ├─ shared UiResources = Rc<SharedResources>
         │  │  │  ├─ owns TextShaper ─ shared Rc<{ RefCell<ShaperInner>, Cell epoch }> ─ shared FamilyKeys
         │  │  │  ├─ owns ImageRegistry ─ shared Rc<RegistryInner { store, Cell epoch }> (new)
         │  │  │  │       └─ shared Rc<dyn ImageStore>
         │  │  │  ├─ owns IconRegistry ─ shared Rc<RefCell<Inner { slots, epoch (new) }>>
         │  │  │  ├─ owns EffectRegistry { RefCell<Effects>, Cell epoch }
         │  │  │  ├─ owns SharedDevice { 2 Cells }, AppSettings { 8 Cells }
         │  │  │  ├─ owns Clipboard ─ shared Rc<RefCell<ClipboardState>>
         │  │  │  └─ owns WindowDirectory { RefCell<Vec<WindowToken>> }
         │  │  ├─ owns Frontend { Encoder, Composer, RenderBuffer }     one a host, refilled each build
         │  │  └─ owns RenderOwners
         │  └─ owns HostDevice
         │     ├─ owns BackendSpec ─ shared Rc<WgpuImageStore>
         │     └─ owns WgpuBackend                                     rebuilt whole after a device loss
         │        ├─ owns Gpu { device, queue } ─ shared DeviceHealth(Arc<AtomicBool>)
         │        ├─ owns Atlases { AtlasPool, AtlasTextures, AtlasGroup } (new)
         │        ├─ owns RowTexture, CutoutPlacements, Backdrops
         │        │      handle AtlasHandle → AtlasPool, its generation tells a stale one
         │        ├─ owns UploadStaging, DisplayFrames, FramePasses, pipelines, WgpuEffectStore, GpuViewTargets
         │        ├─ owns TextBackend ─ shared TextShaper
         │        ├─ owns IconBackend ─ shared IconRegistry
         │        └─ shared Rc<WgpuImageStore { RefCell<Option<AttachedStore { textures, streams,
         │                                       share: FrameShare (new) }>> }>
         ├─ owns pending_commands, RecoveryBackoff, LoadEpochs
         ├─ owns WindowSet(Vec<Window>)          handle WindowSlot, an index good for one event
         │  └─ Window
         │     ├─ shared Arc<WinitWindow>        the wgpu surface is the other holder
         │     ├─ owns WindowSurface { config, applied, Extent }      Window.inner: gone
         │     ├─ owns next: FramePresent, earliest_redraw_at, PresentSchedule, Visibility
         │     ├─ owns AppliedLevels, SystemFacts, Translator, RealtimeClock, PointerAnchor, RemoteEnd
         │     │                                                      close_requested: gone
         │     └─ owns WindowFrames              its drop takes the token out of WindowDirectory
         │        ├─ owns Ui                     opens at `WindowSpec::opens_at` (new)
         │        │  ├─ owns Forest { a Tree a plane, RecordStore ─ shared FamilyKeys, SeenIds }
         │        │  ├─ owns WindowTheme { ThemePair, ThemeTransition } ─ shared Rc<Theme>
         │        │  ├─ owns Memory { StateMap, AnimationMap, GpuViews ─ shared GpuPaintRef }
         │        │  ├─ owns Input { Arranged { Layout, Cascade }, Pointer { captures }, Keyboard, Ime,
         │        │  │              Focus, Scopes, Policies, Watches, InputQueue (at most 1024 events) }
         │        │  │                                               held_text: gone
         │        │  ├─ owns LayoutReads (new)
         │        │  ├─ owns FrameRuntime { Wakes: 2 times (new), RecordBaseline }
         │        │  ├─ owns OverlayStack
         │        │  ├─ owns HostSeam
         │        │  │  ├─ owns WindowRequests { commands, veto, levels }
         │        │  │  ├─ owns WindowFrameState { WindowEdges (new), WindowPlace (new), screenshot }
         │        │  │  ├─ owns ScreenshotLane (moved here; at most 8 asked and pending)
         │        │  │  └─ owns GpuPassStats, Waker ─ shared Arc<dyn Fn>
         │        │  └─ shared UiResources
         │        ├─ owns LayoutEngine { LayoutScratch, MeasureCache, TextSystem ─ shared TextShaper }
         │        ├─ owns CascadeEngine, DamageEngine, DamageBase, OverlayMarks
         │        ├─ owns BackdropCaptures, TargetKey
         │        └─ owns RenderStream { Backbuffer, 2 canvases, CutoutPlan, GpuTimings }
         └─ owns SystemFollow { held } ─ owns SystemWatch ─ the platform threads below
                                          macOS: owns QuitRequests ─ shared Retained<QuitObserver> (new)

OffscreenHost { HeadlessWindow, HostDevice, HostTime }
Harness { HeadlessWindow, HarnessPaint: Cpu | Gpu { OwnedTarget, HostDevice }, held presses, time, WindowLog }
└─ HeadlessWindow { HostCpu, WindowFrames, shared Arc<WakeSignal>, WindowCommands }

held by the app
└─ ImageHandle ─ shared Rc<ImageToken>; IconSet ─ shared Rc<IconSetToken>; Clipboard; TextShaper;
   Rc<Theme>; Rc<RefCell<dyn GpuPaint>>; Waker; HostHandle; Remote

for one call, borrowed and dropped
├─ BuildCtx, PaintJob<'f>                  borrows Frontend until the submit, so no window builds over it
├─ FramePainter<'a> (new)                  borrows WgpuBackend and one Submission for one submit
├─ LayoutPass, IntrinsicPass, PlaneWalk, TreeSink, ComposeSession
└─ Widget and its builders, Editor, InputPass, HarnessSession

threads
├─ palantir-fonts    owns FontScan; hands its FontSystem back through join, before the first record
├─ palantir-system   Linux: shared Arc<Stop>, ends itself. Windows: shared Arc<Handoff<u32>>, joined in drop
├─ palantir-power    macOS: shared Retained<PowerSaverObserver>, joined in drop
└─ app threads       hold HostHandle, Remote, Waker; each reaches the main thread through EventLoopProxy
                     alone, and an answer comes back over sync_channel(1), with a time limit
```

Two drop orders matter. `Window::retire` drops the frames, then the surface, then the native window,
and asserts that it held the last share. `QuitRequests` unregisters before its observer goes, as the
event manager keeps no share of it. The app drops first and frees its handles through their own `Rc`s,
so it needs no field of the host alive.

### What was asked of the foundation

- **`Ui` is a facade, not a god object**: nine sealed parts after the target, each with one job. The
  weak spot was what a `Ui` answers *between* frames, which `OWN-1` and `OWN-2` close.
- **`WgpuBackend` is broad and right.** Its fields share one life, the device's. `Atlases` groups the
  three that are always committed together, `FramePainter` takes out the recording half.
- **`HostCpu`, `HostDevice` and `HostCore` earn their split**: a harness with no device holds the first
  alone.
- **`Arranged` inside `Input` stays.** About 17 methods of `Input` read it and about 12 places outside
  do; moving it threads two arguments through 27 signatures.
- **No borrow is split by a clone.** Four places move a buffer out and back; `Input::held_text`, the
  one copy made only for the borrow checker, goes.

### Every shared case in shipped code

Searched by text for `Rc`, `Arc`, `Weak`, `RefCell`, `Cell`, `OnceCell`, `Mutex`, `RwLock`, `Condvar`,
`OnceLock`, `LazyLock`, atomics, `static`, `Retained` and channels, tests and benches left out. There
is no `Weak`, no `RwLock` and no cycle. Every case stays; one gains a field, one is new.

#### One thread

| Case | Holders | Why no single owner can exist |
|---|---|---|
| `Rc<SharedResources>`, `ui/resources/mod.rs:31` | `HostCpu`, each window's `Ui` | `ui()` is public between frames and reads it. Lending it for a pass puts a lifetime on every signature that takes a `Ui`, about 200 here and every widget an app writes; moving it in and out leaves an `Option` that panics on a public path. The handles below need their own `Rc` either way |
| 8 `Cell`s, `ui/resources/app_settings.rs:21-37` | inside the above | N windows write one setting; `Copy` values, so no borrow can panic |
| 2 `Cell`s, `ui/resources/shared_device.rs:10` | same | an attach alone writes them |
| `RefCell<Vec<WindowToken>>`, `window/window_directory/mod.rs:14` | same | each window adds and removes itself; a borrow lasts one call |
| `RefCell<Effects>`, `Cell` epoch, `effect/effect_registry.rs:34,37` | same | has no `Rc` of its own and is lent to the backend: the model for the others |
| `Rc<dyn ImageStore>`, `Rc<WgpuImageStore>`, `image_registry/mod.rs:31`, `host/host_device.rs:38`, `gpu/wgpu_backend/mod.rs:156` | registry, backend, its spec | a handle's drop frees its texture from app code, and an upload runs at once. The spec's share outlives a lost device |
| `RefCell<Option<AttachedStore>>`, `gpu/resource/wgpu_image_store.rs:33` | the store | never held while app code runs |
| `Rc<RegistryInner>`, `image_registry/mod.rs` **(new)** | registry and its clone in each token | the epoch is written by `ImageHandle::update` and by a token's drop, and read by each window. It replaces a cloned `Option<Rc<..>>`, so no pointer is added |
| `Rc<ImageToken>`, `image_registry/image_handle.rs:18` | the app's clones | the last drop frees the texture |
| `Rc<Cell<u32>>` generation, `image_handle.rs:27`, `wgpu_image_store.rs:61` | token, its running stream | both count it, on different events |
| `Rc<IconSetToken>`, `Rc<IconTable>`, `Rc<RefCell<Inner>>`, `icons/icon_set.rs:21`, `icons/icon_registry/mod.rs:16-73` | the app's clones, the registry, the icon backend | the last drop queues the slot; the table is read with no registry borrow held. `Inner` gains `epoch` |
| `Rc<Shared>`, `text/shaper.rs:27` | resources, layout, text backend, the app, a second host | public, and two hosts may share one font database |
| `Rc<RefCell<Table>>`, `text/family_keys.rs:31` | the shaper, each record store | one intern table with N writers; through the shaper, each run would take its `RefCell` |
| `Rc<Theme>`, `ui/theme_pair.rs:11`, `ui/theme_transition.rs:19-30`, one `Rc::clone(ui.theme())` in each themed `show` | the window's pair, a transition, the app, a widget for one `show` | about 28 KiB, read while `&mut Ui` records; written through `make_mut` alone |
| `Rc<RefCell<dyn GpuPaint>>`, `gpu/gpu_paint/gpu_paint_ref.rs:11` | the app, the view's row | the app owns the painter, the host calls it after `record` returned. Its row now leaves with the view (`UI-2`) |
| `Rc<RefCell<ClipboardState>>`, `clipboard/mod.rs:20` | resources, the app's handles | a borrow lasts one call |
| `TestOnly<Cell<u32>>`, two in the composer | counters | zero-sized outside tests |

#### Across threads

| Case | Holders | Verdict |
|---|---|---|
| `Arc<dyn Fn>`, `window/waker.rs:14` | `Ui`, app workers | keep: outlives a window on any thread |
| `Arc<AtomicBool>`, `host/winit/wake_latch.rs:11` | waker, the event in flight | keep: lowered before the frame it wakes, so no ask is lost |
| `Arc<WakeSignal { Mutex, Condvar }>`, `host/headless_window.rs:39` | headless window, its wakers | keep: a predicate loop under one lock |
| `Arc<FrameLog { Mutex, Condvar }>`, `host/winit/handle.rs:23` | handles, remotes | keep: cleared as `run` ends, so no waiter hangs |
| `sync_channel(1)` with `Arc<AtomicBool>` given up, `host/winit/user_event.rs:96`, `remote/` | one ask | keep: one answer, never blocks the main thread |
| `sync_channel(1)`, `host/winit/system_follow.rs` | the first report | keep: waits 100 ms at most |
| `Mutex<DesktopSettings>`, `desktop_watch.rs:105`; `Mutex<()>`, `macos.rs:166` | an observer and its caller | keep: held through a report on purpose, for its order |
| `Arc<Stop>`, `linux.rs:94`; `Arc<Handoff<u32>>`, `windows.rs:172` | a watch and its thread | keep: one lock each, the wake happens outside it |
| `Retained<PowerSaverObserver>`, `macos.rs` | watch, the notification center's thread | keep: joined in drop |
| `Retained<QuitObserver>` **(new)** | `QuitRequests`; the event manager holds it unretained | an Objective-C object is reference counted, and one owner holds the only share. It runs on the main thread |
| `Arc<AtomicBool>`, `gpu/device/device_health.rs:11` | each `Gpu`, wgpu's callbacks | keep: wgpu wants `'static + Send` |
| `Arc<AtomicU32>`, `gpu/resource/map_state.rs:23` | a buffer, its map callback | keep, same reason; a generation stops a stale callback |
| `Arc<AtomicBool>`, `gpu/frame/gpu_timings/query_tracer/mod.rs:94` | a slot, its callback | keep, same reason |
| `Arc<AtomicU64>`, `wall_clock_tracer.rs:21` | same | leaves the shipped build (`GPU-2`) |
| `Arc<dyn InstanceDisplay>`, `gpu/surface/surface_manager/mod.rs:46` | the manager, each wgpu instance | keep: recovery opens a new instance on it |
| `Arc<WinitWindow>`, `host/winit/window/mod.rs:78`, `native.rs:52` | `Window`, its wgpu surface | keep: the safe `Surface<'static>` needs it, and `retire` asserts the last share |
| `Arc<[u8]>` font bytes, `text/font_scope.rs` | fontdb | keep: the shape `fontdb::Source` takes. `TXT-4` adds one mapped file a font file |
| `Arc<ThreadWaker>`, `common/executor.rs:14` | `block_on`, wgpu's futures | keep: `std::task::Wake`'s shape |

#### Statics

`IdCounter` for texture ids and text epochs, as a handle carried to another host must not collide; the
checked stock effects in a `LazyLock`; Tracy's frame names under its feature; one `extern` of
libdispatch. All stay.

## Call graph

`[f]` runs each frame, `[p]` each painted frame, `[c]` is cold. `(new)` marks a changed step. After
warmup no step allocates; `LayoutReads` and `offer_class` keep their capacity.

```text
WinitHost::run(self) -> Result<(), WinitHostError>                                host/winit
└─ EventLoop::run_app(&mut HostDriver) (new shape)

window_event(WindowId, WindowEvent)                                               an event
├─ Window::on_window_event(..) -> bool ─ Translator::translate ─ WindowFrames::on_input
│  └─ Input::on_input(InputEvent) -> InputDelta                                   input
│     ├─ InputQueue::admits(&InputEvent) -> bool      a release, a cancel and a lost focus wait for
│     │                                               `traveled` too (new)
│     └─ apply
│        ├─ on_pointer_pressed ─ Cascade::hit_test_press(Vec2) -> PressTargets { click: PressTarget } (new)
│        │  └─ Capture::begin_press(PressTarget, ..) (new)
│        ├─ on_pointer_moved ─ Pointer::move_to(Vec2) -> [PressMotion; N] (new)
│        │  └─ InputQueue::note_capture | note_travel(PointerButton) (new)
│        ├─ on_pointer_released ─ Capture::release_on(..) -> Option<ReleaseKind>
│        └─ on_pointer_canceled ─ cut_gesture (new)
├─ CloseRequested   ─ WinitRuntime::draw(slot, FrameTurn::Close) (new)  ─┐
└─ RedrawRequested  ─ WinitRuntime::draw(slot, FrameTurn::Redraw)        ─┤       [f]
   WinitRuntime::draw(..) -> Result<(), WinitHostError> <─────────────────┘
   ├─ recover(..) -> Result<(), WinitHostError>                                   [c] [I/O: GPU]
   └─ WindowSet::run(slot, frame)
      ├─ Window::frame(FrameTurn, &mut HostCore, &mut T, &mut WindowCommands) -> Option<RanFrame>
      │  ├─ FrameTurn::runs(hidden, held) -> bool (new)
      │  ├─ SystemFacts::read(..) -> FrameFacts                                   [I/O: window system, when stale]
      │  ├─ WindowFrames::set_window_facts(WindowEdges, WindowPlace) (new)
      │  ├─ WindowSurface::prepare(&Gpu) -> Prepared                              [I/O: GPU, on a change]
      │  ├─ HostDevice::frame(cpu, frames, FrameSpec, app) -> CpuFrame            one path for every host
      │  │  ├─ WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame           see below
      │  │  └─ WindowFrames::build_paint(..) -> Option<BuiltFrame> (new)
      │  │     ├─ PresentFacts::path(..) -> PaintPath
      │  │     ├─ ScreenshotLane::capture_all(display)      resolves each region here (new)
      │  │     └─ Frontend::build ─ Encoder ─ ComposeSession                      [p]
      │  │        └─ TransformStack::physical_rect            lands at the painted scale (new)
      │  ├─ Window::present(..) -> FramePresent                                   Close: Withheld (new)
      │  │  ├─ HostDevice::to_submit(Option<BuiltFrame>) -> Option<BuiltFrame> (new)
      │  │  ├─ WindowSurface::acquire -> Acquired                                 [p] [I/O: may block on vsync]
      │  │  ├─ HostDevice::submit(..) -> PresentDamage (new)                      [p] [I/O: GPU]
      │  │  │  └─ WgpuBackend::submit ─ uploads ─ Atlases::commit (new) ─ FramePainter::record (new)
      │  │  └─ PresentSchedule::after(..) -> PresentDecision { rebuild, wake, retry_after (new) }
      │  │     └─ earliest_redraw_at = the later of the reduced slot and retry_after (new)
      │  └─ finish ─ drain_window_output ─ AppliedLevels ─ ImeChange (new) ─ platform::discard_composition (new)
      └─ if it leads: Window::follow on every other window

WindowFrames::record(FrameSpec, &mut T) -> RecordedFrame                          ui/window_frames
├─ open_frame(FrameStamp) -> FramePlan
│  ├─ tick_text_clock ─ ImageRegistry::advance_streams(frame) (new order and argument) [I/O: GPU, at most 8 MiB
│  │                                                                               a display frame]
│  └─ FrameRuntime::take_frame_plan(FrameClassifyInput) -> FramePlan
│     ├─ RecordBaseline { .., icon_epoch, image_epoch } (new)
│     └─ Wakes::take(now) -> FiredWakes; FullRecord: Wakes::clear, PaintOnly: `record` stays (new)
├─ record_frame                                                                   unless PaintOnly
│  ├─ warmup                                                                      [c]
│  ├─ record_pass(app, First), and Second on an action, a relayout or an overlay
│  │  ├─ LayoutReads::clear (new)
│  │  ├─ App::record(WindowToken, &mut Ui)
│  │  ├─ Forest::post_record ─ LayoutEngine::run ─ CascadeEngine::run(.., offer_class (new))
│  │  ├─ LayoutReads::is_stale(&Arranged) -> bool ─ request_relayout (new)
│  │  └─ before Second: Input::clear_edges, refresh_pointer_targets (new)
│  ├─ FrameRuntime::carry_relayout -> bool
│  └─ finalize_frame ─ Input::settle -> bool (new) ─ FrameRuntime::carry_hover(bool) -> bool (new)
└─ close_frame(FramePlan, ..) -> RecordedFrame
   ├─ DamageEngine::compute(..) | compute_paint_only(..) -> Option<Damage>
   ├─ Cascade::min_paint_animation_wake ─ Wakes::set_step(Option<Duration>) (new)
   ├─ Input::admit_held(Duration) -> bool            asks only at the policy's threshold (new)
   └─ leads: the plan leads, or ImageRegistry::epoch moved in the record (new)

LayoutEngine::run, one node                                                       layout
├─ MeasureCache lookup ─ hit: restore_after_cache_hit, `available` and `stable_from` on each (new)
└─ LayoutPass::measure(NodeId, Size) -> Measured ─ a driver ─ children
   ├─ wrap stack: measure(child, inner_avail) (new); Hug grid: commit_fill under a finite offer (new)
   ├─ shape_text_runs ─ TextSystem::measure(..) -> RunMeasure ─ TextWrap::commit (new)
   └─ intrinsics ─ TextSystem::natural(..) -> TextRoot (new)
LayoutEngine::run, once a plane's rects are final ─ PlaneLayout::finish(&MeasureCols) (new)

user_event(UserEvent<T>)                                                          from any thread
├─ Repaint, Input, Query, Read, Shot, RunOnMain, System   as now
└─ CloseRequested ─ WinitRuntime::request_close_all -> Result<(), WinitHostError> (new)
   └─ draw(slot, FrameTurn::Close) for each window
   from: QuitObserver (macOS) ─ EventLoopProxy                                    platform/quit_requests.rs

about_to_wait
├─ open and close windows                                                         [I/O: window system]
├─ WinitRuntime::repaint_on_shared_change ─ LoadEpochs, settings ─ WindowSet::follow_all
└─ WindowSet::wake(Instant) -> Option<Instant>        honors earliest_redraw_at alone

low memory ─ WinitRuntime::purge ─ WgpuBackend::purge_atlases, RenderStream::purge for each window (new) [c]

in one record, a widget at a time
├─ Scroll::show ─ Viewports note (per pass, new) ─ key_owner(axis) (new) ─ LayoutReads::hold_scroll (new)
├─ TabStrip::show ─ overflows(&Ui) -> bool, before the band records (new)
├─ PopupTrigger, Menu, ComboBox, Tooltip ─ TriggerFrame::settle ─ LayoutReads::anchor (new)
│  └─ OverlayScope::claim ─ record ─ Ui::shortcut_granted_to(owner, Escape) (new)
├─ TextEdit::show ─ EditSession::roll -> SessionOutcome (new) ─ InputPass::run ─ Editor ─ finish (new)
├─ DragValue::show ─ Scrub::end -> ScrubEnd (new) ─ BoundNum::{parse, arrow_step} (new)
├─ any control ─ Ui::activate_by_key(&mut Response) (new)
└─ Ui::request_repaint_after(Duration) ─ Wakes::ask_record(Duration) (new)

OffscreenHost::frame(RenderTarget, &mut impl App) -> FrameReport
└─ HeadlessWindow::paint_frame ─ HostDevice::{frame, to_submit, submit}           the same path

test seams
├─ Harness::{frame, step, frame_value, capture} ─ WindowLog::begin (new) ─ deliver_held_input ─ run_frame*
├─ HarnessSession::play(&[Action]) -> Result<(), StepError>
│  └─ driver::play over Stage ─ Locate::find_all -> Result<_, LocateMiss>
│     ├─ reached(.., offset) -> Result<Found, LocateError> (new) ─ Cascade::is_covered (new)
│     └─ double click: all four edges, then one settle (new)
└─ Oracle::check_frame(&Harness)      over the scene, the damage tests and each showcase page (new)
```

Edges point from the hosts to the core and never back. The traces that were followed to their end:
two windows with one spinner, a setting written in a record, a device lost in the submit, a resize
between record and acquire, a screenshot asked while minimized, a wake raised during a frame, a
relayout pass with input held. Each settles, apart from the cases the plan lists.

## Module layout

The 25 top-level modules stay, and so does what each holds. A scan of all 130 pairs of modules with
an import between them (3151 references) found none against the order. Three neighbors in it have no
edge between them, so their tiers merge, which only makes the test stricter:

```text
common → primitives → {animation, text, display, window, clipboard, image_registry, diagnostics, effect}
       → {shape, icons} → scene → layout → cascade → {damage, input}
       → renderer → {gpu, theme} → ui → widget_core → {widgets, driver} → host
```

Files that appear, move or go; every other file keeps its place:

```text
new
src/ui/layout_reads.rs                          LayoutReads, ScrollHold, AnchorRead                  batch 5
src/host/winit/platform/quit_requests.rs        QuitRequests, QuitObserver (macOS)                   batch 3
src/ui/frame_runtime/wakes.rs                   Wakes, FiredWakes                                    batch 13
src/widgets/text_edit/session.rs                EditSession, SessionOutcome                          batch 14
src/gpu/wgpu_backend/frame_painter.rs           FramePainter, Segment, FrameTarget, MainPassRecord   batch 18
src/gpu/wgpu_backend/atlases.rs                 Atlases                                              batch 18
src/gpu/resource/viewed_texture.rs              ViewedTexture                                        batch 18
src/gpu/pipeline/curve_pipeline/tests.rs        stroke coverage                                      batch 9
src/internals/oracle_scene.rs                   the oracle's scene and its knobs                     batch 19
ps/tests/visual/fixtures/page_oracle.rs         the seeded walk over the showcase's pages            batch 19
src/theme/{checkbox,radio,switch}.rs            CheckboxTheme, RadioTheme, SwitchTheme              batch 20
moved
src/common/time/mod.rs → src/display/frame_pacing.rs, its tests along; MAX_ANIMATION_DT → ui/frame_runtime
f16x4_lanes! → src/primitives/packed/f16x4_lanes.rs                                                  batch 12
gone
src/common/time/, src/ui/frame_runtime/wake.rs
```

`frame_pacing` sits in `display` as three of its functions take `Display::refresh_millihertz`; only
`ui` and `host` use it, and both import `display` already. Cycles exist only inside one concept: the
recursive layout drivers, `shape` through `draw`, `text`'s wrap and root, `widget_core`'s configurator.
None is worth cutting.

### Agreement

Each new owner edge above is a field of a type declared in *Data structures*, and each new call has its
signature there. `FramePainter<'a>` borrows the backend whole while `submit` holds `&mut self`; it is
dropped before the staging belt and the atlas are written again. `LayoutReads` holds ids and rects, no
borrow. `ScreenshotLane` sits in `ui`, which may name `gpu`, and `WindowFrames` reaches it through
`Ui`'s seam. `QuitObserver` sends an event and holds no window.

## Decisions

### Taken

- **`Ui::load_effect` panics where a reload changes the image count** (`SHP-4`), as it does for other types:
  the count is part of what every paint of the name binds. Refused: an `EffectError` case, which treats
  the app's own mistake as bad shader input; the panic of a later frame, far from the load at fault.
- **The damage sweep loses what no recorded decision reads** (`DMG-4`): the report without a GPU, the second
  score and one policy. Refused: the report alone kept, as a unit test pins the decisions it lists.
- **The locator refuses what a person could not reach, and a call keeps every command it filed** (`HRN-1`,
  `HRN-2`, `HRN-3`), a change of documented behavior and of no signature. Playwright acts only where the
  target is "the hit target of the pointer event at the action point"
  ([actionability](https://playwright.dev/docs/actionability#receives-events)). Refused: the limits as
  lines of the docs, with which a test passes on input that never arrived.
- **An image update reaches every window at once** (`SHP-2`). The windowed host already has each window
  follow a frame another one leads, so the gap is a frame that only follows: one that rewrites or frees an
  image now leads too. An app whose two windows each update an image in every record keeps both running;
  with one window it still goes idle. Refused: another window at its next frame, which leaves an idle one
  on the old picture; the count in `LoadEpochs`, with which an update in every record keeps even a single
  window running, as a font loaded each frame does.
- **An editable label takes the focus back after Enter and Escape** (`EDT-10`), as GTK ends an edit with
  `gtk_widget_grab_focus` for both
  ([source](https://github.com/GNOME/gtk/blob/main/gtk/gtkeditablelabel.c)). An edit that a click elsewhere
  ends leaves the focus where the click put it. In the editor app a renamed node then keeps its words at
  any zoom until the focus leaves. Refused: no focus anywhere, where Tab starts over and no key reopens the
  name.
- **A number field whose text is no number holds the value its edit began with** (`EDT-6`), as its doc
  promises, so a live and a re-seeding caller agree. Godot's `SpinBox` by default writes nothing where the
  submitted text does not parse
  ([`spin_box.cpp`](https://github.com/godotengine/godot/blob/master/scene/gui/spin_box.cpp)). Refused: the
  last number that parsed, which egui's `DragValue` keeps
  ([`drag_value.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/widgets/drag_value.rs)): a
  half-typed number becomes the answer, and an emptied field commits a digit.
- **The body of a tab is identified by its dock and its tab, never by its pane** (`DOC-10`), so its state is
  its own and follows it between panes. egui_dock builds the body's id from the same two for this reason
  ([`leaf.rs`](https://github.com/Adanos020/egui_dock/blob/main/src/widgets/dock_area/show/leaf.rs)). A tab
  switched away from starts afresh, as state that no record shows is swept. Refused: a line of the doc that
  asks the app for a salt, which leaves the state behind when a tab moves.
- **Only a wheel's notches, lines and pages turn sideways, never pixels** (`INP-5`). Flutter flips the
  axis for a physical mouse wheel alone, as "on a trackpad, all directional axes are available to the
  user"
  ([`scrollable.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/scrollable.dart)).
  A vertical swipe over a tab strip then pans nothing. Refused: an axis held for the whole swipe, a
  state with a rule of its own where no phase arrives; the turn decided per event, which jitters.
- **A chord with a command key, Shift and a digit also tries the physical key** (`INP-7`), as Qt always
  counts the unshifted key with the held modifiers as a match
  ([`possibleKeyCombinations`](https://github.com/qt/qtbase/blob/dev/src/plugins/platforms/windows/qwindowskeymapper.cpp)).
  One press can then match a chord on `1` and one on `!`. Refused: such a chord as an error where it is
  built, which takes it from layouts where Shift types the digit; the limit as a line of the doc.
- **Four public additions and one removal, each accepted.** `Ui::drop_target` (`API-4`), as a drop target
  found by rects ignores what lies on top; `Drag::ended` (`API-5`), as `stopped` misses a cut drag;
  `Display for ShortcutMods` (`API-9`), which parses today and does not print; `ScrollDelta::wheel_zoom`
  (`API-10`), as `ZoomFactor::from_wheel` alone gives a trackpad no zoom. `Animatable for Option<Material>`
  goes (`PRM-4`), as its zero is not zero and nothing springs a material; `Lerp` stays. Refused: each
  caller's own workaround, of which two are already in the editor app and in `Scroll`.
- **`Theme::{checkbox, radio, switch}` get a type each, over one shared part** (`THM-3`), so a setting that
  does nothing cannot be written. Flutter splits them the same way
  ([`CheckboxThemeData`](https://api.flutter.dev/flutter/material/CheckboxThemeData-class.html),
  [`SwitchThemeData`](https://api.flutter.dev/flutter/material/SwitchThemeData-class.html)). The part is a
  field, not flattened, as serde refuses `flatten` beside `deny_unknown_fields`
  ([container attributes](https://serde.rs/container-attrs.html#deny_unknown_fields)). Refused: one type
  whose docs say which toggle reads what, which still loads an inert line in silence.
- **A frame that runs the app drops the delayed repaints asked before it** (`FRM-1`); the app asks again in
  each record that still needs one. egui resets its delay to `Duration::MAX` as a pass begins and keeps the
  least ask of the pass
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)). Refused: one-shot
  wakes with an ask of an absolute boundary in each app, which leaves the trap in the obvious call;
  replacing only an ask of the same delay, as two toasts of one second would lose the first.
- **What wakes a window is two times, not a queue.** With the rule above only the soonest ask of a
  record can matter, as the record it starts asks again, and an animation has one next step. Refused:
  the sorted list of 64 with its merging and its fold, whose later entries nothing would ever read.
  Cost: two asks less than a refresh apart in one record may take two frames in place of one.
- **Box edges land on whole pixels at the zoomed scale** (`REN-1`), so an edge is at most half a pixel
  off at any zoom, which is what the repaint and the cull already allow. In a continuous zoom an edge
  steps by whole pixels. Refused: no rounding while zoomed, soft at rest at most zooms; the look of
  today, which is Blink's order of snap and then transform, with each repaint and clip grown by the
  zoomed error, as it leaves boxes off the wires drawn to them.
- **A wrap row and a Hug grid's Fill column offer the width they know** (`LAY-2`, `LAY-3`), so text in
  them wraps or gets its ellipsis. WPF's `WrapPanel` measures each child with the panel's own constraint
  ([source](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/WrapPanel.cs)),
  and a Fill grid under a hugging parent already commits its columns here. Refused: the wrap row alone,
  with which one text wraps in a stack and overflows in a grid; a document that asks for a width of its
  own.
- **A cut label keeps the width of its glyphs**, as the class of the offer already tells one cut from
  another (`DMG-1`): with `LAY-1` alone in a throwaway tree, the four frames of stale pixels are gone
  and the crate's 2929 unit tests pass. Refused: a label as wide as the offer it was cut to, which moves
  what follows it by up to a glyph and a marker; the shaped key in the damage key of the label and of
  every ancestor.
- **A truncating label is one line, as its doc says** (`TXT-2`): `Truncate`, `Ellipsis` and
  `EllipsisMiddle` are each documented as a single line. Refused: a height for the lines it does not draw.
- **A key that acts on a control shows its focus ring, and Tab enters the popup that blocks** (`OVL-3`,
  `OVL-10`). Selectors 4 shows focus once a person uses the keyboard, though focus itself did not move
  ([`:focus-visible`](https://drafts.csswg.org/selectors-4/#the-focus-visible-pseudo)). Refused: a second
  flag for "opened by key", a fact to keep in step that hides from a person which control the key acted on;
  Tab alone, which leaves a popup opened by a key with no focus.
- **A press outside that slips still closes a popup** (`OVL-7`), when the release is outside too. HTML's
  [light dismiss](https://html.spec.whatwg.org/multipage/popover.html) compares what was under the press
  and under the release and sets no distance. The barrier senses no `DRAG`, so the slipped press is a click
  by the rule every widget follows; a press still stops at it, as a press goes to the topmost widget that
  clicks or drags. Refused: the 4 px limit; a drag that stopped over the barrier read as a second kind of
  click.
- **`InputEvent::PointerCanceled(PointerButton)`** (`INP-2`), a new public variant: a touch the system takes
  back cuts its gesture. [Pointer Events](https://www.w3.org/TR/pointerevents3/) keeps `pointercancel`
  apart from `pointerup`. Refused: reading it from a release with no position, which a mouse let go outside
  the window also is.
- **Only a widget that senses `DRAG` latches a drag** (`API-1`). Travel leaves a click-only press a click if
  it is released on the widget, as Qt's button clicks wherever inside it the release lands
  ([`qabstractbutton.cpp`](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qabstractbutton.cpp)).
  Refused: a check in the tab alone, which leaves the lost clicks and asks one of each click-only widget
  that reads a drag; a click bounded by distance, as egui's `max_click_dist`.
- **The hash keeps FxHasher and folds each word first.** On one laptop processor the fold costs up to
  0.2 ns a word on short runs and nothing on long ones. Refused: another hasher, which the module's doc
  measured against; folding in `Vec2` alone, as `Rect`, `SizeSpec` and `F16x4` pack words the same way.
- **The offer enters a key as its class, not raw.** In a replay of 60,000 random trees at two widths the
  class caught all 550 nodes that changed inside an unmoved rect, and walked 8 % of the rest for
  nothing. Refused: the raw offer, which walks every subtree on each step of a resize; a hash of each
  subtree's rects, a second pass over all nodes.
- **The class is filled where the output is hashed**, by one loop over the finished measure. Refused: a
  write in `measure` and another in the cache restore, where a third way to finish a node misses it.
- **A node whose class alone moved damages its subtree's extent**, by the tier of a moved subtree. It
  repaints up to that extent where one row may have changed. Refused: the class as a field of
  `NodeSnapshot`, 8 bytes on each of its 40, to tell the two apart; the class in the subtree's key,
  which walks each row of a pane that a resize only moved.
- **Whether a press may drag is a state of its latch, not a flag beside it.** Refused: a second enum on
  `Press`, which can hold "keeps its click" beside a started drag.
- **A stale read of the last layout asks for a relayout, in one place.** Flutter does the same for a
  scroll: `applyContentDimensions` returns false and the viewport is
  [laid out again](https://api.flutter.dev/flutter/widgets/ScrollPosition/applyContentDimensions.html).
  Refused: clamping in the cascade, which leaves the state, the bars and the hit test on another
  offset; resolving an anchor in layout, as a trigger's screen rect holds the scroll and zoom the
  cascade works out after it.
- **A hover that content moved takes the next frame, at most 8 in a row.** Flutter hit-tests every mouse
  again after a frame, as "all objects have potentially moved"
  ([`updateAllDevices`](https://api.flutter.dev/flutter/rendering/MouseTracker/updateAllDevices.html)).
  Refused: a signal with no bound, which a widget that hides while hovered turns into a loop; a second
  pass, inside which it would swing.
- **An end waits for the travel it ends.** Refused: a delta on `Drag::Stopped`, which changes the public
  type and makes every reader handle it twice.
- **A full queue still applies at once.** 1024 held events are a stalled window, and a release and a
  new press of one button may then share a frame. It is stated once, on `InputQueue`.
- **One set of characters ends a line**: the mandatory breaks of
  [UAX #14](https://www.unicode.org/reports/tr14/) and the paragraph separators of
  [UAX #9](https://www.unicode.org/reports/tr9/), which cosmic asserts it never sees inside a line.
  Refused: keeping the separator in the line, where it draws a box and End lands after it; replacing it,
  which breaks the byte map.
- **Every font file is mapped once, on the scan thread.** The first run at a new weight opens each file
  again: about 7 ms in its frame with 844 installed faces, and under 0.4 ms once they are mapped, for
  8 ms on the scan thread. cosmic maps each face it uses under the same condition. Refused: warming more
  weights, which leaves the rest cold.
- **A streamed image's texture is also a render target.** wgpu clears a texture before its first partial
  write, by a pass where it is a target and by copies of zeros where it is not
  ([`clear.rs`](https://docs.rs/crate/wgpu-core/31.0.1/source/src/command/clear.rs), read at 31.0.1). On
  one laptop GPU the first 8 MiB band of a 5120² image took 5.6 ms as it is and 3.6 ms as a target; a
  later band takes 1.1 ms. The rest of the cost stays and the documents say so. Refused: a buffer of the
  whole image copied at the end, which moves the cost to the last frame.
- **A quit from the system is a close request to each window**, as GLFW answers
  `applicationShouldTerminate`
  ([`cocoa_init.m`](https://github.com/glfw/glfw/blob/master/src/cocoa_init.m)). Refused: another
  delegate, as winit panics on one; a method added to winit's class, which breaks when winit adds it.
- **A close runs its frame where it arrives and presents nothing.** eframe paints a hidden or minimized
  window directly for the same reason
  ([`run.rs`](https://github.com/emilk/egui/blob/main/crates/eframe/src/native/run.rs)). Refused: a
  timer that runs the frame when the redraw is late.
- **A new field restarts the input method.** Wayland asks for it: `enable` "must be issued every time
  the focused text input changes to a new one, including within the current surface"
  ([text-input-unstable-v3](https://wayland.app/protocols/text-input-unstable-v3)).
- **A radial gradient of no radius paints its last stop**, near what CSS Images 3 asks of a
  [degenerate radial](https://drafts.csswg.org/css-images-3/#degenerate-radials), a circle of a very
  small radius.
- **A scroll key belongs to the innermost scroll that can move on its axis**, the rule the wheel follows
  here. Refused: the innermost scroll whatever its axes, where the key dies.
- **A window's GPU time is a timestamp or nothing**, as its public doc says. Refused: a wall clock, which
  reads the time to the next submit; a thread that polls, for a diagnostic.
- **The oracle reads the layout, not the cascade's own hash**, so an input a hash misses is seen.
- **The order test refuses what it cannot place.** A path through a re-export, `super::` or
  `palantir::` hides its module.

### Looked at and refused

- **Lending the shared resources for a pass** in place of `Rc<SharedResources>`, or moving them in and
  out. The table of shared cases gives the reasons. egui holds everything behind one shared pointer
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)); Masonry lends
  its state to [contexts](https://github.com/linebender/xilem/blob/main/masonry_core/src/core/contexts.rs)
  born with a lifetime, which fits where state is one a root.
- **Splitting `Ui`, `WgpuBackend` or `Window` further.** Each part has one life and one writer.
- **Lending text, images and icons to the backend as effects are.** It drops two counts and widens
  `Submission`. The doc of `BackendResources` gets the reason in one line, in batch 18.
- **`Bootstrap::create_app` as an `Option`** has the smell of the event loop's, but taking it by value
  needs a placeholder phase.
- **A bar on idle time for a stale backbuffer.** It goes on the memory warning alone; expiring it makes
  33 MiB again in a window that mixes whole and partial frames.
- **Autoscroll while a selection drag rests past a field's edge.** The new text view of
  `docs/proposals/rich-text-editor.md` plans it, and `TextEdit` moves onto that core.
- **Publishing focus moves by key**, as the last review refused widget hooks. `Ui::set_focus`'s
  doc says that the ring keeps its state.
- **Folding case past ASCII in a chord.** The type documents ASCII, and `É` for `é` holds only
  on some layouts.
- **Merging the small copies in WGSL**: the full-screen triangle, the luma weights in a stock effect,
  `RasterTenant`. Each costs a shared include for a few lines.
- **A second reach check after a hover settles**, a shared settings builder for the headless hosts, a
  boxed dock tree, and a cull a polyline segment: no wrong result and no workload shows a need.

# Part 2: Plan

The most harmful first, each batch after the ones it needs. A batch leaves the gate green. Its new tests
are written first and must fail on the old code. Whoever finishes an item deletes it. A type whose size
`internals/hot_struct_sizes.rs` pins changes there in the same batch. Commands are the crate's own
aliases, from its folder; an item that changes a public signature or its documented behavior also runs
`cargo surface`. A batch named *moves* or *no behavior change* holds nothing else.

| batch | needs |
|---|---|
| 1 Content hash, 2 Hard lines, 3 Close and quit, 4 Press and release | nothing |
| 5 Reads of the last layout | 4 |
| 6 Layout offers | 1 |
| 7 The width that binds a run | 2, 6 |
| 8 Snapping and draw order | nothing |
| 9 Strokes and thin shapes | 8 |
| 10 Overlays | 4, 5 |
| 11 Shared resources | nothing |
| 12 Moves | nothing |
| 13 Frame runtime and host seam | 3, 11, 12 |
| 14 Fields and numbers | 2, 4 |
| 15 Scroll, splitter, dock | 5 |
| 16 Harness and driver | 4 |
| 17 Device memory and timing | 13 |
| 18 Backend structure, no behavior change | 17 |
| 19 Oracle, order test, benches | 6, 7, 11, 12 |
| 20 Public surface | nothing |

Five runs no test can stand in for remain, each beside its item: a quit from the Dock and a script on
macOS (`WIN-1`); a close of a covered Wayland window and of a minimized Windows one, before and after
(`WIN-2`); composing in one field, then clicking another, on macOS, Windows and Linux (`WIN-3`); the
image band bench on a desktop GPU (`GPU-1`); the glass goldens with the pixel dropped (`ATL-5`).

## Batch 1: The content hash

Files: `common/hash/`, `shape/record_store/`, `primitives/geometry/mesh/`, `primitives/identity/widget_id/`,
`primitives/math/float_hash/tests.rs`, `damage/tests/`.

- [ ] **PRM-1** `common/hash/mod.rs:92`: `write_u64` hands the raw word to a hash that carries a
  difference upward only. An even number of sign flips in `y` cancels, and round `y` values collide.
  **Seen:** a mirrored line hashes equal, 1024 step waves give 465 hashes, and a frame that mirrors a
  polyline damages nothing. By the hash's arithmetic a triangle and a mesh quad do the same. Target:
  `folded` in `write_u64` and `write_usize`, and `write_u128` as two `write_u64`, so no writer is left out.
  Tests: the four mirrored shapes hash apart; the step waves with `y` in {0, 16} at ten points give 1024
  hashes; a frame with the line and then one with its mirror damages the line's paint rect.
- [ ] **PRM-2** `common/hash/mod.rs:44` starts from 0, so leading zero words leave no trace;
  `shape/record_store/mod.rs:258` and `primitives/geometry/mesh/mod.rs:114` hash no count. **Seen:**
  dropping a box's first edge at (0, 0) damages nothing, and `from_hash((0, 5)) == from_hash(5)`, so two
  salted siblings are reported as a collision. Target: `Hasher::new` from a nonzero odd seed; the point
  count first, and `Word::new().u32(vertices).u32(indices)` in the mesh. Tests: the two boxes and the two
  meshes hash apart; `from_hash((0u32, 5u32)) != from_hash(5u32)`; siblings salted `(0, 1)` and `1` both
  keep occurrence 0. `new_matches_default_seed` pins the fault and goes; `auto_hashes_location_via_fx`
  and `as_hash_carries_the_bits_of_the_id` take the crate's `Hasher` as their reference.
- [ ] **Measure** with `cargo bench-all -- '^atomic/(record|cascade|damage)/'` and `'^integration/frame/'`,
  before and after, in ABBA order as `ps/benches/AGENTS.md` says. Record it in `docs/PERF.md`.

## Batch 2: Hard lines

Files: `text/hard_lines.rs`, `text/cosmic/{mod,cache_entry}.rs`, `text/probe/mod.rs`, `text/tests/`,
`widgets/text_edit/unicode.rs`.

- [ ] **TXT-1** `text/hard_lines.rs:20` splits at `\r` and `\n` alone, while the bidi algorithm ends a
  paragraph at five more characters, and cosmic asserts that a line holds one direction. **Seen:**
  `"\u{5d0}\u{2029}hello"` and four like it panic the app from a plain `Text`, and `"a\u{2028}b"` is
  drawn on one line. A paste reaches it too. Target: `is_hard_break` and `HardLine { text, ending }`,
  read by `shape_wrapped`, by `LineMap` and `lines_hold` in place of cosmic's `LineEnding`, and by
  `sanitize_single_line`, `push_single_line` and `line_range_at`, which today misses a lone `\r` and
  keeps the `\r` of a `\r\n`. `set_text` stays the path for a text with `\n`, `\r` and `\r\n` alone and
  no `\n\r`. Tests: `"a\u{85}"` splits to `("a", "\u{85}"), ("", "")`; the five strings shape
  unbounded, at 40 px `Wrap` and under each truncating policy at 20 px, with 2, 2, 2, 3 and 2 lines
  unbounded; in `"ab\u{2029}cd"` byte 3 maps to (0, 2) and back to 2, byte 5 to (1, 0);
  `sanitize_single_line("a\u{2029}b") == "a b"`; `line_range_at("ab\r\ncd", 1)` is 0..2 and at 4 it is
  4..6. `a_hit_is_verified_against_the_bytes` changes for the pairs that differ in their break alone.

## Batch 3: Close and quit

Files: `host/winit/{mod,runtime,user_event,system_follow}.rs`, `host/winit/window/`,
`host/winit/window_set/`, `host/winit/platform/`, `gpu/surface/window_surface.rs`,
`window/window_output.rs`, `ui/mod.rs`.

- [ ] **WIN-1** `host/winit/platform/macos.rs:33`: Quit in the Dock, a logout and a script's `quit` end
  the process with no close request, so unsaved work goes with no prompt. Target: `QuitRequests` over
  `NSAppleEventManager` for the event `aevt`/`quit`, sent by `msg_send!`, installed in
  `SystemFollow::start`, which runs after AppKit has set its own handler; `UserEvent::CloseRequested`;
  `request_close_all`. `UserEvent::Quit` still asks nobody. Test: the observer's selector counts 0, 1, 2.
  By hand, in a test app of its own: quit from the Dock and by `osascript` prompts, and Cancel keeps it.
- [ ] **WIN-2** `host/winit/mod.rs:348`, `host/winit/window/mod.rs:278-304`: a close waits for a redraw.
  Wayland sends none to a covered window that has a frame callback pending, and the reduced frame rate
  delays it. Target: `FrameTurn`, `draw(slot, turn)` for both arms, `AcquireOutcome::Withheld`;
  `Window::close_requested` goes. Commands still drain in `about_to_wait`. Tests: `FrameTurn::runs` over
  its 8 cases, `Close` true in all 4 and `Redraw` for `(false, false)` alone; in
  `the_schedule_follows_each_acquire_outcome`, `Withheld` on a still report gives `Now` and no rebuild,
  after one `Validation` it keeps `retry_after` at 16 ms, and the next `Validation` gives 32; a frame
  built and not submitted is followed by one of `Damage::Full`.
- [ ] **FRM-3** `host/winit/window/present_schedule.rs:101`, `host/winit/window_set/mod.rs:33`: the wait
  after a failed acquire lives in `next`, which any input or a follow overwrites, so a window that waits
  500 ms builds a whole draw list 60 times a second. Target: `PresentDecision::retry_after`, folded into
  `earliest_redraw_at`; `Wake::After` goes. Test: a window held to +500 ms and then followed is not drawn
  at +16 ms and is at +500; `Validation` with `repaint_at` 2 s gives 16 ms, then 32.
- [ ] **WIN-3** `host/winit/window/applied_levels.rs:53`: when focus goes from one field to another, only
  the candidate area moves, so the input method carries the first field's text into the second. Target:
  `ImeArea { owner, rect }`, filled by `Ui::request_ime_area` from the focus; `ImeChange::Restart`;
  `discard_composition` on `Restart` and `Disable` (`discardMarkedText` on macOS, `ImmNotifyIME` with
  `CPS_CANCEL` on Windows, nothing on Linux, where the toggle does it). This turns on one feature each of
  `objc2-app-kit` and `windows`, no crate. Tests: `(1, a)` enables, `(1, b)` moves, `(2, c)` restarts,
  `(3, c)` restarts, `None` disables; the drained owner is A's id, then B's.
- [ ] **OWN-5** `host/winit/mod.rs:147`: `event_loop` is an `Option` that is always `Some`. Target:
  `WinitHost { event_loop, driver: HostDriver }`.
- [ ] **OWN-7** `host/winit/window/mod.rs:91`: `inner` repeats `WindowSurface`'s wanted size. Target:
  widen `wanted` to `pub(crate)`, read it, drop the field.
- [ ] **WIN-4** Add to `docs/ISSUES.md`: signing out of Windows asks no window to close, as winit 0.30.13
  does not handle `WM_QUERYENDSESSION`.

## Batch 4: Press and release

Files: `input/`, `cascade/mod.rs`, `primitives/input/`, `host/winit/input/translator/`,
`widgets/text_edit/mod.rs`, `widgets/tabs/tests.rs`, `window/window_config.rs`.

- [ ] **INP-1** `input/input_queue/mod.rs:97`, `input/mod.rs:679`: a release that shares a frame with a
  move of a drag latched before hides that move. **Seen:** a value dragged to 50 commits 30. It reaches
  every reader of `Drag::delta`. Target: `traveled`, `note_travel`, `PressMotion`; a cut for a lost
  release (`wait_out_lost_release`) waits the same way. Tests in `input/tests/trickle.rs`: latch at +10,
  idle, then +280 and the release together read `Active((280, 0))`, then `Stopped`; with
  `SurfaceFocusLost`, then `Cut`; a second move of a frame lands in it. A `DragValue` at speed 1 ends at
  280 with one commit.
- [ ] **API-1** `input/capture.rs:75,147`, `cascade/mod.rs:238`: a drag latches on a widget that senses
  clicks alone. **Seen:** a 4 px slip loses a button's click, and a default `TabbedView` dragged from
  page 0 shows page 2. Target: `PressTarget`, `PressDrag::{Never, Pending}`; a slipped press counts 1. A
  `DRAG`-only widget keeps its still release as a click, on which the splitter's double click rests.
  `TextEdit` adds `DRAG` (`widgets/text_edit/mod.rs:169`), as it selects while held. Tests on a 100×40
  target, press (50, 20): `CLICK` released at (54, 20) clicks with `Drag::None`; `CLICK | DRAG` stops
  and does not click; `CLICK` released at (200, 20) does not click. A `draggable: false` row in
  `a_draggable_view_reports_the_slot_a_drag_released_over` gives no edge and page 0; a dock whose
  `draggable` says no emits no `MoveTab`. `host/harness/tests/input.rs:274`,
  `widgets/button/tests.rs:264` and `input/tests/drag.rs`'s `build_clickable` move to a target that
  drags. A second press slipped 4 px within the interval clicks with count 1. In the editor app, the doc
  of `drag_handles` says that the latch ignores the sense; it changes when the app takes this version.
- [ ] **INP-2** `host/winit/input/translator/mod.rs:243,271`: a canceled touch is sent as a release, so
  the tab it carries drops. Target: `InputEvent::PointerCanceled`, admitted as a release, applied through
  `cut_gesture`; the comments there become true. Tests: a latched drag canceled reads `Drag::Cut` and
  `[DragCut]`; an unlatched press reads no click and no edge.
- [ ] **INP-3** `input/keyboard.rs:42,50`: a release nobody watches is kept until some frame runs.
  **Seen:** a later, unrelated frame reads `key_released` as true. Target: keep only keys
  `Watches::watches_key` names. Test: no reader, Q down and up, then a frame reads
  `[false, false, false]`; the same with the focus lost.
- [ ] **INP-4** `input/pointer.rs:42`: pressing a widget over its own `HOVER` child drops the widget's
  hover, **seen**. Target: under a capture by `T` the hover is `T` when the hover target is `T` or inside
  it. Test: `is_hover_within(parent)` stays true through the press, and the child's `hovered()` is false.
- [ ] **INP-6** `input/input_queue/mod.rs:130`: a key with text under Alt is not taken for a command, so
  a key typed after `Alt+D` goes to the old focus. Target: `note_key` over `types_text`. Test: `Alt+D`,
  then `x`: two frames of one press each.
- [ ] **INP-8** `input/mod.rs:527`: the documents of `capture.rs:187`, `drag.rs`, `pointer_edge.rs` and
  `pointer_button_phase.rs` disagree on whether one frame can hold an end and a press. Target: one
  statement on `InputQueue`, that only a full queue of 1024 does so, and links to it.
- [ ] **INP-9** `input/mod.rs:726,754`: a watched press or release on nothing does not hold back a
  modifier change. Target: `note_delta` where `buttons_watched` and nothing was hit. Test: a press on
  empty surface, then Ctrl: the first frame reads no modifier, the second Ctrl.
- [ ] **INP-10** `input/mod.rs:619`: a held event that changes nothing asks for a full record. Target: ask
  at `policies.input.record_threshold()` or with a queue left. Test: a click and then a move over inert
  surface cost one frame fewer under `OnDelta`, the same under `Always`.
- [ ] **INP-11** `input/mod.rs:82,582`: `held_text` copies each held text for the borrow checker alone.
  Target: take `queue.text` for the call and put it back.
- [ ] **INP-12** `window/window_config.rs:11` says a position is physical, which is false on macOS. Drop
  the clause.

## Batch 5: Reads of the last layout

Files: `ui/{layout_reads,mod}.rs`, `ui/window_frames/mod.rs`, `ui/frame_runtime/`, `input/mod.rs`,
`scene/scrollbars_def.rs`, `widgets/scroll/`, `widgets/tabs/tab_strip.rs`, `widgets/popup/trigger_state.rs`,
`widgets/tooltip/`.

- [ ] **UI-1** `input/mod.rs:873`: `settle` finds that the pointer hovers another widget after the layout
  moved, and tells nobody. **Seen:** content scrolled 40 px under a still pointer leaves the old row lit,
  and a move inside the new one repaints nothing. A tooltip stays over a popup a key opened for the same
  reason. Target: `settle -> bool`, `carry_hover`, and `refresh_pointer_targets` before the second pass
  (`ui/window_frames/mod.rs:331`); `Ui::end_input_frame` follows. Correct `ui/mod.rs:1280`. Compare
  `hovered()` alone: scroll targets paint nothing. Tests: rows of 50 px in a 100 px scroll, pointer at
  (50, 25), a wheel of 50 px: that frame asks for one more, which reads row 1 hovered and asks for none; a
  block recorded only while not hovered asks 8 times, then stops with one error; a click that swaps the
  widget under the pointer reads the new one hovered in the second pass.
- [ ] **DOC-1** `widgets/scroll/mod.rs:598`: a scroll clamps to the box and content of the last layout
  and asks for nothing when this one breaks the clamp. **Seen:** content that shrinks to 300 leaves the
  offset at 600 over an empty view, with no frame asked. Target: `LayoutReads::hold_scroll` for a
  settled scroll away from its start, `ScrollbarsDef::farthest`, `is_stale` after the cascade. The
  special ask at `:656-660` goes. Compare exactly, as the second pass clamps by the same function.
  Tests: the shrink in one `h.frame` gives 100 in two passes, and the next frame records once; 800 of
  content at 600, a window from 200 to 400 high, one frame: 400; the same zoomable keeps 600 in one pass; in
  `an_offset_set_before_the_first_frame_holds` the row (800, 400, 400) records once.
- [ ] **OVL-6** `widgets/popup/trigger_state.rs:133,187`, `widgets/tooltip/mod.rs:143`: an overlay hangs
  from where its trigger was. **Seen:** after a resize that moves the trigger the popup is 2 px off and
  no frame is asked. Target: `LayoutReads::anchor` for each open overlay, `None` included, so a popup
  opened before its trigger has a rect shows in its own frame. Tests: a trigger at the right edge, a
  surface from 400 to 300 wide, one frame: the popup stands where a fresh window of 300 puts it; a still
  trigger takes one pass.
- [ ] **DOC-5** `widgets/scroll/viewports.rs:13`: rows turn over by the frame, rects by the pass, so a
  reveal in the frame that mounts a nested scroll pans the outer one instead. Target: `PassStamp`; the
  search and the truncate go. Test: the scene of `a_reveal_pans_every_scroll_around_the_widget` mounted
  with a reveal and a relayout gives offsets `[140, 0]`, inner first.
- [ ] **DOC-2** `widgets/tabs/tab_strip.rs:286,642`: the chevron is decided after the band recorded, so
  the tab that first overflows a `TabOverflow::Menu` strip opens cut off. **Seen:** 84 of 112 px show,
  for good. Target: `overflows` before the band, `StripState::chevron` in the settled test. Test: a
  width that fits three chips exactly, then a fourth selected: after two frames the chevron is there and
  chip 3 is in sight.

## Batch 6: Layout offers

Files: `layout/`, `primitives/layout/offer.rs`, `cascade/{cascade_input_hash,engine}.rs`,
`damage/{plane_walk.rs,tests/}`, `ui/tests/oracle.rs`.

- [ ] **LAY-1** `cascade/cascade_input_hash.rs:34`, `damage/plane_walk.rs:142`: a subtree is skipped
  when its authoring and rect hold, though its inner rects also follow from the offer. **Seen:** with a
  column beside it going from 100 to 130 px, a text's hit rect stays at x 144 while it is drawn at 104.
  Target: `offer::class`, `PlaneLayout::{offer_class, finish}`, `CascadeInputHash::finish(..,
  offer_class, ..)`, the class hashed by its bits, and `available` and `stable_from` restored on every
  cache hit (`layout/layout_scratch.rs`). Rewrite the decision in `layout/mod.rs:8-17`, and the doc of
  `Tier::SubtreeMoved`, whose rows may now differ inside the extent it damages. Tests: in an `HStack`, a
  Hug column with a 250×10 block over a Fill row of the texts `aaaaaaaa bbbbbbbbb ccc` and `aaaaaaaaaaaa
  bbbbbbbbb`, side widths 100, 130, 100 through the oracle: B at 144, 104, 144, and frames 2 and 3
  damage something; `finish` differs for classes (300, 0) and (270, 0); a seeded sweep of stacks, grids
  and wrapping text at two widths each. Measure `'^atomic/layout/cpu'` and
  `'^integration/measure_cache/cpu'` before and after.
- [ ] **DMG-1** `cascade/cascade_input_hash.rs:34`: a label cut in the middle can cut elsewhere at the same
  width, and nothing repaints. **Seen:** 422 stale pixels in each of four frames, `integration_300s_L.xisf`
  offered 128 to 131 px. The cause and the target are `LAY-1`'s, so this adds its test alone, on the font
  shaper: in a row of 300, a block going from 210 to 150 a pixel a frame: each frame with another cut
  damages the label's row, and the sweep meets at least one cut at an equal width.
- [ ] **LAY-2** `layout/drivers/wrapstack/mod.rs:139`: children are offered an endless main axis.
  **Seen:** text 248 wide in a wrap row of 200. Target: `pass.measure(c, inner_avail)`; the main bound is
  `held_at(max_line_main, avail)` joined with the children's while one line holds, else `AT_OFFER_ONLY`.
  Tests, at 16/16: 31 glyphs in 200 px give 136×32 in a stack of 200×32; at 260 px 248×16; the same with
  `Ellipsis` stays within 200.
- [ ] **LAY-3** `layout/drivers/grid/measure.rs:80,189`: a Hug grid's Fill column measures its cells
  unbounded under a finite offer. **Seen:** a cell of 248×20 in a grid of 200. Target: `commit_fill`
  wherever the offer is finite, `commits_fill_cols = cols.has_fill()`, and in `hold_resolved_extents` a
  Fill column holds its min-content. Tests: the cell wraps as an `HStack`'s does;
  `hug_grid_fill_col_does_not_grow_row_height_on_horizontal_resize` takes the values of a Fill grid, 42 px
  at 200 and one line at 2000; `arrange_does_not_take_a_width_back` takes a `SingleLine` text of 343 px as
  its wide child.
- [ ] **LAY-4** `layout/drivers/scroll/tests.rs:270`: three of its four cases no longer reach the clamp.
  Target: keep the grid's, delete the three, and extend
  `a_share_reaches_through_a_zstack_and_a_grid` with the stacks.

## Batch 7: The width that binds a run

Files: `text/{system,shaper}.rs`, `text/wrap/`, `text/probe/`, `layout/intrinsic/`,
`cascade/{mod,paint_rect}.rs`, `internals/oracle.rs`, `damage/tests/`.

- [ ] **TXT-2** `text/system.rs:195`, `text/wrap/mod.rs:126`: a truncating label with a newline takes the
  height of all its lines, and draws them all where no width binds. **Seen:** 39 px for one line of 20, in
  a stack and in a wrap row. Target: `TextWrap::commit(Option<f32>, ..)`, `WrapBound::WIDEST`,
  `TextSystem::natural`, `TextReuseEntry::natural`; `FittedWrap` goes. Tests for the three truncating
  policies over `"ab\ncd"` at 16/16: arranged 16 high in a `VStack` of 400, shaped 16×16 in a wrap row,
  least height 16, natural size (16, 16); `SingleLine` stays (16, 32); `Ellipsis` unbounded and at 400
  show `"ab…"`.
- [ ] **TXT-3** `text/cosmic/mod.rs:400`, `text/key.rs:73`: with no width bound, the lines of a run
  ignore their alignment. **Seen:** right-aligned, the second line ends at x 22 where the first ends at
  98. Target: the `Bound(root width + 1)` rows of `commit`. Tests, `"wide enough\n\ntail"` at 16/19.2:
  Right `caret_at(17).x == caret_at(11).x`; Center `caret_at(13).x + caret_at(17).x == caret_at(11).x`
  within 1/64; Left `caret_at(13).x == 0`; one size and 3 rows for each; Hebrew under `Auto` ends flush
  right.
- [ ] **DMG-2** `cascade/paint_rect.rs:239`: a padding change moves a run whose clipped row looks the
  same. **Seen:** no damage from 4 to 8 px. Target: `run_state` in the text row's hash. Test: in a 100×50
  clip, 60 glyphs of 7 px at x −50 with padding 4, then 8: the damage is the one row, 100 wide; a third,
  equal frame damages nothing.
- [ ] **DMG-3** `internals/oracle.rs`, `damage/tests/support.rs`: the oracle compares the cascade's own
  hashes, runs on the mono shaper alone, and most damage tests never call it. Target:
  `OwnedPaint::truth`, compared under `hash_visual`'s tolerance; `Rig` drives each damage test. Two tests
  cannot fail: `shadow_overhang_inside_clipped_parent_is_clamped` recolors the shadow and expects
  `[(0, 0, 60, 60)]`; `direct_shape_on_clipped_node_clips_to_own_mask` expects (0, 0, 80, 20). Prove it by
  running the new oracle once without `LAY-1` and `DMG-2`.

## Batch 8: Snapping and draw order

Files: `renderer/frontend/composer/`, `display/mod.rs`, `ps/tests/visual/fixtures/`.

- [ ] **REN-1** `renderer/frontend/composer/transform_stack.rs:47` rounds and then scales. **Seen:** no
  stale pixel at zoom 1, 2 and 4, 188 at 8, 1472 at 16. Boxes also stand up to half the zoom off the wires
  drawn to them, and the cull can drop a neighbor. Target: scale by `physical_scale`, land, then add the
  translation. The slack in `repaint_scissors`, `plane_ctx` and `plane_backdrop` becomes true as written.
  Correct the docs of `Display::pixel_snap` and `physical_rect`. Tests: in
  `compose_snaps_quad_edges_only_under_pixel_snap` the 2× row becomes (31, 32, 61, 16), and zoom 10 over
  (10.4, 0, 10, 10) gives (104, 0, 100, 100); in the visual damage oracle, a canvas at scale 8 with a block
  at (2.45, 1.45) of 5 px that changes its fill, and a neighbor: partial equals whole, bit for bit.
- [ ] **REN-3** `renderer/frontend/composer/tests/batching.rs` holds hand-made lists alone. Target:
  `overlapping_draws_keep_their_order`: 2000 seeded lists of 2 to 40 draws of every kind on 128×128 under
  nested clips, some turned, some lists past 32 rects a kind. Each visible draw is in one run; of two that
  overlap the earlier comes first; a row cut by its run's scissor equals it cut by its clip; a run's bounds
  hold its pixels.
- [ ] **REN-4** `composer/tests/pruning.rs` names `LARGE_COVER_TILES`; it is `tile_index::LARGE_TILES`.

## Batch 9: Strokes and thin shapes

Files: `gpu/pipeline/{curve_pipeline,image_pipeline,raster_pipeline,quad_pipeline}/`, `primitives/wgsl/`,
`renderer/frontend/composer/{curve_run,polyline_scratch}.rs`, `shape/{circle.rs,geometry/arc_geometry}`,
`primitives/paint/material/lens_optics/`, `ps/tests/visual/`.

- [ ] **ATL-1** `gpu/pipeline/curve_pipeline/shader.wgsl:201,254-271,330`: square caps are half a pixel too
  long at each end, and butt and square ends have no antialiasing. **Seen:** a square stroke of width 2
  over 10..20 covers 13 px in place of 12, and a butt end at 20.25 is hard. Target: `ends` and
  `cap_reach`; each cross-section carries its true distance, or the sentinel where no ramp can reach.
  Correct `curve_run.rs:6-7`. Tests, new `curve_pipeline/tests.rs`, y center 10: butt covers 10..=19;
  square 9..=20; butt at 20.25 gives pixel 20 a quarter; square of width 3 gives pixels 8 and 21 a half.
  Stroke goldens change at their ends alone.
- [ ] **ATL-4** `shape/circle.rs:85`: a stroked circle draws its caps over its own seam. **Seen:** at half
  alpha the seam is 0.75 in place of 0.5. Target: `ArcExtent::Closed`, which sends `CapEnds::Neither` for
  an undashed stroke; a full turn by `Shape::arc` under a butt cap closes the same way. Tests: a circle
  with a round cap emits `Neither` alone; `arc(0, PI)` still a start and an end; dashes keep both. In the
  same change as ATL-1, whose butt ends would else notch the seam.
- [ ] **REN-2** `curve_pipeline/shader.wgsl` (`FLAG_CLIP`), `polyline_scratch.rs`: both sides of a joint
  keep the pixels on its plane. **Seen:** 3 pixels blended twice at one right angle. Target: the half-open
  regions, at `palantir_frag_px(in.clip)`; the direction in the `t0, t1` lanes; a cross-section 1 px past
  the face, so the test decides and not the rasterizer; no join between equal directions; no bisector test
  at a zero normal. Tests: a right angle at (20, 20) and at (20.5, 20.5), a straight line and a diagonal,
  both point orders, each join, α 0.5 and width 6: no texel within 16 px is brighter than mid-stroke, and
  each within 2.5 px of a centerline equals it; a straight three-point line emits 2 instances, a bent one
  3.
- [ ] **ATL-3** `primitives/wgsl/{antialias,composite,shape_template}.wgsl`,
  `image_pipeline/shader.wgsl:71`, `raster_pipeline/shader.wgsl:185`: coverage reads the nearer edge
  alone. **Seen:** a 3 px box with a 1.5 px border shows half its fill in the middle in place of none.
  Target: `palantir_shape_coverage` with the inradius outside and `inradius − border` inside. Tests:
  half-width 0.125 at d −0.125 gives 0.25; half-width 1.5 with border 1.5 gives fill 0, border 1.25 gives
  0.5; half-width 10 as today. Measure the quad pipeline's atomic GPU bench: it adds up to two flat
  varyings.
- [ ] **PRM-5** `primitives/wgsl/gradient_fill.wgsl:57`: a radial gradient of radius 0 paints as radius 1.
  Target: the radius at least `PALANTIR_ZERO_EPS`, and `Pad` there whatever the spread. Test: center 0.5,
  radius 0, at (1.0, 0.5): the last stop.
- [ ] **ATL-5** `lens_optics/mod.rs:60-72` adds a pixel for a reason `glass.wgsl` no longer has. Target:
  drop the pixel and the sentence if the glass goldens hold, else state the true reason. The 40 px case
  becomes 7, the 4 px case 25.
- [ ] **ATL-6** `quad_pipeline/shadow.wgsl:217`: "unturned" reads the sine alone, which may be 0 at a half
  turn. Target: `turn.z == 1.0 && turn.w == 0.0`.

## Batch 10: Overlays

Files: `widget_core/{overlay_scope,menu_landing}.rs`, `widget_core/widget/mod.rs`,
`input/{scopes,focus,mod}.rs`, `cascade/mod.rs`, `widgets/{popup,menu,menu_bar,modal,combo_box}/`,
`primitives/layout/anchor/`, `ui/tests/overlay_placement.rs`.

- [ ] **OVL-1** `widget_core/overlay_scope.rs:166`: an overlay with no scope yet reads Escape as ordinary
  content. **Seen:** a dialog opened by Escape closes in the same pass, and a hidden one is dismissed.
  Target: `Scopes::grants`, `Ui::shortcut_granted_to`, still watched each frame, for `record` alone.
  Tests: Escape opens it, the next Escape closes it, for `Modal` and `Popup`; a dismissible popup in a
  hidden and in a collapsed owner answers `None`, in a visible one `Dismissed`.
- [ ] **OVL-2** `widgets/menu/mod.rs:118-144,207`: `Menu::open` on a `for_id` or `context` menu reports
  open and shows nothing, **seen**, and a disabled `for_id` trigger does not close it. Target:
  `TriggerSource`; `context` passes its trigger's rect. Test over `for_id`, `context` and `below`: the
  menu's corner is the trigger's lower left; a disabled trigger reads closed.
- [ ] **OVL-3** `widget_core/widget/mod.rs:237`, `widgets/combo_box/mod.rs:158`,
  `widgets/menu_bar/mod.rs:318`: a popup opened by a key takes no focus if a click focused its trigger,
  **seen**. Target: `Ui::activate_by_key` at the three places. Then `menu_landing.rs:48` moves to the
  strict read. Tests: click, Escape, Enter: focus is the first stop inside and its ring shows; in a combo
  of 3, click, Escape, End lands on row 2 and Home on row 0; a click alone keeps focus on the trigger.
- [ ] **OVL-10** `cascade/mod.rs:363`, `input/mod.rs:164`: Tab under a popup walks the window behind it,
  **seen**. Target: `tab_domain(focused, blocking)`; a layer with no claim keeps its rule. Tests: a popup
  of `p1, p2` opened from `c`: Tab gives p1, p2, p1, Shift+Tab p2, Escape `c`.
- [ ] **OVL-4** `widget_core/overlay_scope.rs:89`: "opened" means "had no rect", so a dialog that turns
  visible does not cancel an open menu. **Seen:** `opened` is true on a hidden frame and false on the one
  that shows. Target: seen now and `root_of(owner)` was `None`; `Modal` drops its own test; `note_recorded`
  only where seen. Test: a hidden owner turns visible with a menu open: the menu closes, and `opened` is
  true in that frame alone.
- [ ] **OVL-7** `widget_core/overlay_scope.rs:187`: a press outside that slips 4 px dismisses nothing.
  Target: the barrier of `record` and the root of `Modal` sense `Sense::ABSORB_POINTER` less `DRAG`, so the
  press never latches (`API-1`) and `barrier_clicked` stays as it is; correct the docs of `record` and of
  `ABSORB_POINTER`, which name the barrier's sense. Tests: press, move 10 px, release on the barrier
  dismisses; on the panel it does not; a press on the panel never does; a press the system cancels does
  not; a widget below the barrier that drags gets no edge.
- [ ] **OVL-8** `widgets/popup/mod.rs:188`: a point menu that opened upward forgets its height limit and
  covers the pointer. Target: `Anchor::held_at`. Test: surface 400, a click at 350, 600 of rows: frames 1
  to 3 give y 0 and height 350.
- [ ] **OVL-9** `widgets/menu_bar/mod.rs:256`: titles switch menus through what lies over them, so a dialog
  opened from a menu goes with it. Target: keep unless the pointer is over the open menu's barrier. Test:
  menu 0 with a dialog in its body, the pointer onto title 1: menu 0 and the dialog stay.
- [ ] **UI-3** `widget_core/widget/mod.rs:283`: a press survives in `PressList` while its theme names no
  press effect, and fades out minutes later. Target: a `None` arm that drops the row when the edge is not
  `Idle`. Test: hold, swap to a theme without, release, swap back: no press effect is recorded.

## Batch 11: Shared resources

Files: `icons/`, `image_registry/`, `effect/`, `scene/tree/mod.rs`, `scene/node/panel_extras.rs`,
`scene/seen_ids/mod.rs`, `shape/record_store/mod.rs`, `primitives/paint/`, `ui/frame_runtime/`,
`ui/window_frames/mod.rs`, `ui/AGENTS.md`, `host/host_core/tests.rs`.

- [ ] **SHP-1** `icons/icon_registry/mod.rs:114`, `ui/frame_runtime/mod.rs:43`: an app that replaces an
  icon set panics on the next tick of a spinner drawn from the old one, in this window or another.
  **Seen:** "icon set 0.0 is not loaded". Target: `Inner::epoch`, `RecordBaseline::icon_epoch`; not in
  `LoadEpochs`, as the pixels on screen are right. Tests: epoch 0 after a load and an empty drain, 1
  after a drain of two; an animation wake with the epoch moved plans `FullRecord { base: Prev, leads:
  true }`; two windows, the second with the spinner, record and do not panic.
- [ ] **SHP-2** `image_registry/image_handle.rs:83,101`: another window keeps the old image, and its
  paint-only frame shows new texels inside the damage alone. This needs an update in a frame that only
  follows, as every other window follows one that leads. Target: `RegistryInner { store, epoch }` and
  `image_epoch`; `close_frame` sets `RecordedFrame::leads` also where the registry's epoch left the one the
  frame was recorded under; `update`'s doc says that every window follows; the rule of who leads in
  `src/ui/AGENTS.md` gains the case. Tests: a row for the epoch; a followed frame that updates an image
  leads, and one that updates nothing does not; window B draws a red image under a blinking caret, A turns
  it blue: B's next caret frame is blue outside the caret.
- [ ] **SHP-3** `scene/tree/mod.rs:298`: a scroll that leaves or meets its start changes the layout hash up
  to the root, so each ancestor misses the measure cache. **Seen:** the two hashes differ. Target:
  `PanelExtras::is_layout_default`, and the same guard for the bounds row. Test:
  `self_transform_change_flips_node_hash` gains the identity, whose layout half equals the moved one's.
- [ ] **SHP-4** `effect/effect_registry.rs:254`: a reload may change the image count under a theme that
  wears the effect, and a later frame panics. Target: `hold_types` asserts the count with the types; the
  scan over namers goes. Test: the reload panics with both counts in its message, and the theme still
  paints.
- [ ] **SHP-5** `effect/effect_registry.rs:319`: reloading a wanted effect does not build its new
  alternative, so the first press under power saving does. Target: `want_id` where the effect is wanted
  or prebuilt. Test: the drain after the reload yields `Loaded(ours)` and `Wanted(flat)`.
- [ ] **SHP-6** `shape/record_store/mod.rs:404`: a paint with the wrong image count passes while its effect
  is reduced to nothing. Target: `ResolvedEffect`. Test: "binds 2 images, and the paint binds 1" at full
  and at reduced power.
- [ ] **SHP-7** `effect/effect_registry.rs:90`: `LoadedEffect::image_slots` copies `module.image_slots`. It
  goes.
- [ ] **SHP-8** `icons/mod.rs:13-19` repeats its doc; `scene/seen_ids/mod.rs:463` reports one collision a
  call. Target: delete the lines; loop over `pending`. Test: two duplicates before the first widget: both
  are marked.
- [ ] **PRM-3** `primitives/paint/paint.rs:40,46`: a theme file drops a transparent border's width, so a
  field grows on focus. **Seen:** width 2 loads as 0. Target: skip on `is_none`, equality with `NONE`, for
  the border and the shadow. Test: a transparent border of 2 px goes through RON unchanged, and
  `Paint::NONE` writes neither field.

## Batch 12: Moves

No behavior change. Files: `common/{mod,flag_set,time}`, `display/`, `primitives/`, `lib.rs` and callers.

- [ ] **MOD-3** `common/time/` holds the frame pacing policy in the leaf module. Target:
  `display/frame_pacing.rs` with its tests; `MAX_ANIMATION_DT` to `ui/frame_runtime/mod.rs`,
  `pub(crate)`.
- [ ] **MOD-6** `lib.rs:95`, `common/mod.rs`, `primitives/mod.rs:13`: internal macros are reached in three
  ways, and the comment names two. Target: by path for all, `pub(crate) use flag_set;`, and
  `f16x4_lanes!` in `primitives/packed/f16x4_lanes.rs`; each macro names itself by `$crate::…`; both
  `#[macro_use]` and the comment go.

## Batch 13: Frame runtime and host seam

Files: `ui/{mod,host_seam}.rs`, `ui/frame_runtime/`, `ui/window_frames/`, `window/`, `host/`.

- [ ] **FRM-1** `ui/mod.rs:586`, `ui/frame_runtime/{mod.rs:268,wake.rs}`: a delayed repaint asked by
  each record piles up. **Seen:** 5 records leave 5 timers, then 50 frames a second for a poll of 10.
  Target: `Wakes` in place of `repaint_wakes`, `schedule_wake`, `Wake`, `WakeReasons` and `MAX_WAKES`;
  `take_frame_plan` clears it as it returns `FullRecord`, and `withdraw_requests` clears `record`. A
  frame is paint-only where `step` fired and `record` did not. The doc of `request_repaint_after` says
  to ask in each record that still needs it. Tests: asks of 100 ms at 0, 20, 40, 60 and 80 leave one
  wake at 180, then 10 frames up to 1080; a paint-only frame between keeps it; asks of 500 and 1500 ms
  in one record give 500, and the record there, which asks nothing, gives none; a step at 500 and an ask
  at 512 give one frame at 512 at 60 Hz, and at 240 Hz one at each. They replace the tests of the queue
  in `ui/tests/repainting.rs:107-230` and `ui/frame_runtime/tests.rs:400-450`.
- [ ] **FRM-2** `ui/mod.rs:556`, `window/screenshot.rs:24`: a screenshot's region is fixed at the ask.
  **Seen:** the whole window asked at 100×100 lands as 100×100 after a resize to 200×150; before an
  offscreen host's first frame the ask is refused as empty. Target: `ScreenshotRequest::region:
  Option<Rect>`, resolved in `capture_all`; a requeue after a loss resolves again; a region wholly outside
  is refused once a frame has run. Tests: the two cases land at 200×150 and at the target's size.
- [ ] **OWN-4** `window/window_requests/mod.rs:29-50`: one queue in two owners, tied by a count restated in
  three places. Target: `ScreenshotLane` in `HostSeam` with `ask`. An equal region asked again returns the
  id of an ask not yet painted. Test: 8 regions pass, the 9th is `Full`, and one more passes between
  frames after one lands.
- [ ] **OWN-1** `ui/window_frames/mod.rs:192`: the drain clears the window's place with the frame's edges,
  so `window_geometry` between frames is wrong. **Seen:** (−120, 48) and maximized read as `None` and
  false. Target: `WindowEdges`, `WindowPlace`. Test: restored 640×360 at (−120, 48), maximized and a close
  request: after a frame the geometry holds and `close_requested()` is false.
- [ ] **OWN-2** `ui/mod.rs:144`, `host/headless_window.rs:84`, `host/winit/runtime.rs:111`: a window's `Ui`
  opens on defaults. **Seen:** a light system reads Dark, and reduced motion reads none, before the first
  frame; `window_geometry` in the app factory asserts. Target: `HostCpu` applies the `SystemPreferences`
  before any window opens, `WindowSpec::opens_at`, `FrameRuntime::new(preferences)`; `prev_stamp` stays
  `None`. An offscreen host has no size before its first frame: the doc says so, and the assert goes.
  Tests: with no frame run, `color_scheme() == Light` and `reductions() == ALL`; opened at 200×100 and
  scale 2 the logical size is 100×50 and `is_first_frame()`.
- [ ] **FRM-4** `ui/window_frames/present/mod.rs:399`, `host/winit/window/mod.rs:416`: "nothing to paint"
  is a variant each host filters, and one unwraps. Target: `built: Option<BuiltFrame>`, `to_submit`,
  `submit -> PresentDamage`; `BuiltFrame::Still`, `will_submit` and the `expect` go.
- [ ] **FRM-5** `ui/window_frames/present/mod.rs:172`: the report says `Partial` for a frame painted whole.
  Target: `recorded.plan` is the plan the job paints. Test: after a whole direct frame, frame 1 reports
  `Full` and frame 2 `Partial`; `host/offscreen/tests/canvas.rs:113` pins the wrong answer.

## Batch 14: Fields and numbers

Files: `widgets/{text_edit,drag_value,bound_num,editable_label,slider,color_picker}/`.

- [ ] **THM-1** `widgets/color_picker/mod.rs:550`: a channel edit rebuilds the whole color from bytes.
  **Seen:** (2.0, 0.5, 0.25) scrubbed out and back is (1.0, 0.503, 0.250) with no commit. Target:
  `with_channel` and `named`; `apply` returns the settled color where the axes are the settled ones.
  Tests: B stepped once keeps `r == 2.0` and `g == 0.5` exactly, and `b` is byte 138's value; (0.2, 0.3,
  0.4, 0.333) scrubbed out and back on each of R, G, B, A, H and S is the same bits and commits nothing;
  so is `#0000ff` on H.
- [ ] **THM-2** `widgets/slider/mod.rs:193`, `widgets/drag_value/mod.rs:336`: an arrow ignores a step
  finer than the decimals. **Seen:** 0.5 goes to 0.51 with a step of 0.001. Target:
  `BoundNum::arrow_step`; `SliderRange::key_unit` goes. Tests: 0.501, and 0.505 for a step of 0.005;
  Shift+Up gives 0.55; the integer and no-step rows hold.
- [ ] **EDT-3** `widgets/drag_value/mod.rs:272,350,447`: opening the editor in a scrub drops the scrub's
  commit and garbles the text. **Seen:** typing 7 gives 730 and no commit. Target: `Scrub::end` at each
  opening; select all is armed on this frame's press alone. Tests: 10 dragged by 20, then `7`: that frame
  commits, the text is "7"; with Enter and then Escape: one commit, value 30.
- [ ] **EDT-4** `widgets/bound_num/mod.rs:374`: a range outside an `i32` panics it. **Seen** by typing and
  by Home over `3e9..=4e9`. Target: clamp both ends into the slot. Tests: 2147483647, and −2147483648
  for the mirrored range.
- [ ] **EDT-5** `widgets/drag_value/mod.rs:96,303`: a vertical drag on an infinite value stores 0 and
  commits nothing, **seen**. Target: `Scrub::origin: Num`. Tests: (0, 6) over `+inf` changes nothing;
  (15, 0) at speed 0.1 gives 1.5, committed.
- [ ] **EDT-6** `widgets/drag_value/mod.rs:475`: text that stops parsing commits its last good prefix,
  **seen**. Target: `BoundNum::parse`, and `restore(base)` on `None`; digits past `decimals` stay where
  there is no step. Test: base 5, `12x`, empty and `abc`, Enter: 5 and no commit, for a live and for a
  re-seeding caller.
- [ ] **EDT-7** `widgets/bound_num/mod.rs:342`: past `i64` a number is refused where a smaller overflow
  clamps. Target: the overflow kinds map to the ends in `parse`. Tests: `99999999999999999999` in an
  `i32` is 2147483647; `9223372036854775808` in an `i64` is its maximum; the negatives give the minima.
- [ ] **EDT-2** `widgets/text_edit/text_layout.rs:46,73`: a multi-line field ignores its horizontal
  alignment, **seen**, and clips the caret at the end of a full row. Target: the field's own alignment in
  both modes, and the caret's room kept outside the width that wraps, in the probe and in the paint
  alike. Tests, 8 px a glyph, `"ab\nabcd"`, inner `W`, caret `c`: the block is at `W − 32 − 2c` for the
  right, half of it plus `c` for the center, 0 for the left; an empty field's caret at the right is at
  `W − 2c`; End on a full row gives `x + c <= W`.
- [ ] **EDT-12** `widgets/text_edit/view_state.rs:23`: one fact, the session, lives in three structs.
  Target: `EditSession`; `InputPass` takes `scroll` and `was_in_session`; the path with no font metrics
  and the normal one share `finish`. No behavior change, so it is a commit of its own, before EDT-9.
- [ ] **EDT-9** `widgets/text_edit/input_pass.rs:108`: a drag while composing selects text the field does
  not show selected, and the commit deletes it. Target: while composing a press places the caret and arms
  no drag. Test: "hello" composing "n", a drag over 0..3, commit "ni": "nihello".
- [ ] **EDT-10** `widgets/editable_label/mod.rs:269`: focus goes nowhere when the edit ends. Target:
  `set_focus(id)` after Enter and Escape where the label takes focus. Check the editor app first: a
  focused title takes keys that reach the canvas today.
- [ ] **EDT-13** `widgets/text_edit/history.rs:48`: undo is bounded by 128 entries and not by bytes, up to
  256 MiB a field. Target: a byte total and a stated cap of 8 MiB, evicting the oldest while more than
  one is held. Test: a cap of 10 bytes and three inserts of 4: depth 2.

## Batch 15: Scroll, splitter, dock

Files: `widgets/{scroll,splitter,tabs,dock}/`, `layout/drivers/scrollbars/`, `scene/scrollbars_def.rs`.

- [ ] **DOC-3** `widgets/scroll/mod.rs:626`: scroll keys die in a nested scroll that cannot use them,
  **seen**. Target: `Viewports::key_owner(ui, axis)`; Home and End go sideways only where nothing around
  focus moves vertically. Tests: an outer 220×120 vertical over an inner horizontal: Page Down gives 105,
  Right moves the inner by a line; an inner vertical that fits passes Down to the outer.
- [ ] **DOC-4** `widgets/splitter/mod.rs:194,343`: a splitter with padding drags wrong. **Seen:** the ratio
  stays 0.5 after 10 px. Target: `Seam { first, span, .. }`, `SeamDrag { first, start }`. Tests, 421 wide
  with padding 10: `HALF` dragged +10 is `Ratio(0.525)` and 210 px; `Fixed { Second, 100 }` dragged −10 is
  110; a double click is 200.
- [ ] **DOC-6** `widgets/dock/dock_view.rs:281`: closing a pane's last tab leaves the keyboard nowhere.
  Target: when the group that held focus is gone and the focus went with it, focus the active group's
  pane. Tests: by its close button and by `apply(CloseTab)`, focus is the primary's pane; focus on a live
  widget outside stays.
- [ ] **DOC-7** `widgets/dock/pane_geometry.rs:87`: a refused split takes a far edge. Target: only edges
  nearer than `edge_fraction`; the center box goes. Test: `COL` at (20, 165) joins at index 2; (20, 60)
  stays `Top`.
- [ ] **DOC-10** `widgets/dock/dock_view.rs:584`, `widgets/tabs/tabbed_view.rs:228`: two tabs of a pane
  share the widget state of their bodies. Target: the body inside the content node under an id of its tab
  key. Test: scroll the first to 100, show the second: 0.
- [ ] **DOC-8** `layout/drivers/scrollbars/mod.rs:66`, `scene/scrollbars_def.rs:69`: bars ignore the leading
  padding, and two overlay bars cross in the corner. Target: a track starts at the padding's edge;
  `BarGeometry` splits its track into `view` and `length`, less a bar where both show and reserve
  nothing. Tests: padding 16 in 200 gives a track from 16 of 168; at the far corner the two thumbs do not
  meet. Look at it before and after with `cargo shot`.
- [ ] **DOC-9** `widgets/scroll/mod.rs:482`: `ZoomPivot::Center` is the box's center, gutter included.
  Target: the viewport's. Test: 94 in a box of 200 with a gutter of 12.
- [ ] **DOC-11** `widgets/scroll/scroll_state.rs:341`: a click on the track pages by a whole view, Page Down
  by `page_step`; `widgets/dock/dock_state.rs:297,514`: a loaded `next_group` may stand one short of its
  end. Target: `page_step` for both; refuse a counter at or above `u64::MAX / 2`. Tests: 175 in place of
  200; that value gives `GroupAllocator`.

## Batch 16: Harness and driver

Files: `driver/`, `cascade/mod.rs`, `host/harness/`, `host/winit/remote/`, `ui/mod.rs`.

- [ ] **HRN-1** `driver/locator.rs:145,264`: a locator with an offset checks the widget's center.
  **Seen:** a free point refused as `Covered (100, 20)`. Target: `reached` takes the offset, and tests the
  moved point while it is inside. Tests: a row with a button at its center, offset (−90, 0): found at (10,
  20); a sibling over (160, 0), offset (80, 0): `Covered { (180, 20) }`.
- [ ] **HRN-2** `driver/locator.rs:270`: a scroll or a pinch over a covered list passes and does nothing,
  **seen**. Target: `Cascade::is_covered` for a widget with no click or hover route. Tests: free is `Ok` at
  (50, 50); under a dialog `Covered`; with a nested scroll at its center `Ok`; `play` fails at step 0.
- [ ] **HRN-3** `host/harness/mod.rs:159,898`: one public call may run several frames, and each clears the
  commands of the one before. **Seen:** a close is lost. Target: `WindowLog::begin` once a public call, one
  close kept a token and call; correct the docs at `:384` and `:730`. Tests: a click, a close request and
  a frame give the close; `play` of a Quit button too; `keep_open` gives none; two buttons that open a
  window each give both.
- [ ] **HRN-4** `driver/play.rs:95,229`: a remote double click waits two frames between its presses, so on
  frames of 260 ms it is two clicks. Target: all four edges, then one settle. `HarnessStage` repeats
  `HarnessSession` and goes in the same change. Tests: the order
  `[MoveTo, Settle, Space, Press, Release, Press, Release, Noted, Settle]`; an interval of 1 ms still
  counts 2.
- [ ] **HRN-5** `host/harness/mod.rs:918`: a busy app that also asks for frames settles on a remote and
  fails on a harness. Target: in the asking arm wait up to a frame for a wake while busy, uncounted, under
  the same limit. Tests: busy for 50 ms with 2 settle frames is `Ok`; an endless one is `StillBusy`.
- [ ] **HRN-7** `host/harness/harness_session.rs:185`: after the clock is set back, a played click may count
  as a double. Target: `time.max(pressed + interval + 1 ms)`. Test: press at 10 s, set 5 s: a count of 1.
- [ ] **HRN-6** `ui/mod.rs:639` says a headless host is never asked to close. A `Harness` is, by
  `request_close`.

## Batch 17: Device memory and timing

Files: `gpu/resource/`, `gpu/frame/gpu_timings/`, `gpu/backdrop/backdrops/`, `gpu/atlas/`,
`gpu/gpu_paint/gpu_views.rs`, `gpu/wgpu_backend/render_stream.rs`, `ui/memory.rs`, `text/`, `gpu/AGENTS.md`.

- [ ] **GPU-1** `gpu/resource/wgpu_image_store.rs:173`: wgpu clears the whole texture before a streamed
  image's first band. **Seen** on one laptop GPU: 9.9 ms for the first band of an 8192² image and 1.1 ms for
  the next. Target: add `RENDER_ATTACHMENT`, which gives 7.5; correct `STAGED_BYTES`, `FRAME_SHARE_BYTES`
  and `gpu/AGENTS.md:273`, which say no frame touches the whole image. Bench
  `atomic/image_band/gpu/<sampled|target>/<first|later>/<side>` at 2048 and 5120, on a desktop GPU too; the
  numbers go to `docs/research/`. If a desktop GPU gains nothing, keep the old usage and the new texts.
- [ ] **OWN-3** `gpu/resource/wgpu_image_store.rs:328`: the 8 MiB share of a frame is reset by each window.
  Target: `FrameShare`, `advance_streams(frame)` after `tick_text_clock`. Test: a 4096² stream writes 512
  rows, 1024 after `advance(1)`, 1024 after it again, 1536 after `advance(2)`.
- [ ] **GPU-2** `gpu/frame/gpu_timings/wall_clock_tracer.rs:57`: without timestamps a window's GPU time is
  the time to its next submit. Target: `Off`; the wall clock behind `internals`. The four benches that
  read `last_pass` through a host (`ui/bench.rs`, `gpu/backdrop/bench.rs`, the `rounded_clip` and
  `effect_pipeline` benches) take `for_runs` or skip. Test: no feature gives `Off`, `TIMESTAMP_QUERY`
  gives `Queries`.
- [ ] **GPU-5** `gpu/frame/gpu_timings/query_tracer/mod.rs:452`: two frames that land together publish in
  slot order. Target: `Slot::frame`, publish the newest. Test: frame 5 at 2 ms in slot 0 and frame 4 at
  1 ms in slot 3 read 2 ms.
- [ ] **ATL-2** `gpu/backdrop/backdrops/mod.rs:159`: a backdrop keeps the largest scratch texture it ever
  needed, 96 MiB for a panel that shrank from 4K. Target: `ScratchCache::{serves, holds}`,
  `AtlasPool::scratch_holds`. Tests, pages of 1024: 1936×1088 takes a 2048×1536 scratch, 1900×1000 keeps
  it, 200×100 takes a page item, and after the expiry no scratch is held.
- [ ] **GPU-4** `gpu/wgpu_backend/render_stream.rs:97,200`: a memory warning leaves stale backbuffers and
  idle canvases. Target: `RenderStream::purge` for each window. Tests: both canvases go; a backbuffer
  marked `Direct` goes, one marked `ViaBackbuffer` stays.
- [ ] **UI-2** `gpu/gpu_paint/gpu_views.rs:93`: a view's texture outlives the view when another widget takes
  its id. Target: `GpuViewEntry::recorded_at`, `sweep(removed, frame)`. Test: A and B in frame 1, B in
  frame 2, an empty `removed`: only B is live.
- [ ] **TXT-4** `text/cosmic/mod.rs:126,259`, `text/font_scope.rs:44`: the first run at a new weight opens
  each font file. **Seen:** about 7 ms with 844 faces, under 0.4 ms once mapped. Target: `share_files` on
  the scan thread before `warm_matches`, a set of paths already shared, one `unsafe` block with the
  condition cosmic states; warm again after a refused load. Tests: a file face becomes `SharedFile`, a
  binary one stays; a refused load and then a Regular run builds no key.
- [ ] **TXT-5** `text/cosmic/mod.rs:548`, `text/subpixel_origin.rs:19`: glyph rows round toward zero, so a
  mark moves a pixel against its letter as a run crosses the top edge, and four vertical bins hold one
  value. Target: `SubpixelOrigin { pixel: IVec2, x_bin }`; the two `PIXEL_FONT` branches go. Tests: y
  10.75 is row 11, −0.75 is −1, 10.1 and 9.9 share a key; `"e\u{301}"` at 100 and −100 differs by 200 for
  each glyph.

## Batch 18: Backend structure

No behavior change. Files: `gpu/wgpu_backend/`, `gpu/resource/`, `gpu/surface/damage_canvas.rs`,
`gpu/atlas/atlas_textures/`, `gpu/backdrop/backdrop_blur/`, `gpu/texel.rs`.

- [ ] **GPU-3** `gpu/wgpu_backend/mod.rs:184-313`: four bundles carry one frame's context through six
  methods, and one origin stands in two of them. Target: `FramePainter`; `DrawCtx` keeps `rec` and
  `timings`. `cargo visual` holds it.
- [ ] **OWN-8** `gpu/wgpu_backend/mod.rs:898,1264`: the order in which the pool, its textures and their
  group commit is written twice. Target: `Atlases::commit`.
- [ ] **OWN-6** `gpu/wgpu_backend/backend_resources.rs`: the backend clones two registries, holds one and is
  lent one. Target: the reason in its doc, that a set's drop and the shaper need their own `Rc`.
- [ ] **MOD-5** `gpu/surface/damage_canvas.rs:20`, `gpu/resource/staging_target.rs:30`,
  `gpu/atlas/atlas_textures/mod.rs:37`: one texture with its view is declared three times, and one region
  copy written three times. Target: `ViewedTexture`, `TexelRegion::copy_onto`. The four owners with more
  fields may hold one.

## Batch 19: Oracle, order test, benches

Files: `internals/`, `ui/tests/oracle.rs`, `ps/tests/`, `damage/bench/sweep/`, `AGENTS.md`.

- [ ] **API-6** `ui/tests/oracle.rs:28`, `ps/tests/visual/fixtures/damage_oracle.rs:23`: the oracle's scene
  exists twice and has drifted. Target: `internals/oracle_scene.rs` with the knobs of both.
- [ ] **API-2** `internals/oracle.rs`: the strongest check runs over one made scene with no input. Target:
  gate it on `internals`, and `ps/tests/visual/fixtures/page_oracle.rs`: for each page and a fixed seed,
  `Step`s with `check_frame` after each frame and the seed and step in the message, under 1 s; a long run
  is `#[ignore]`d. Prove once by hand that it fails when a damage row is skipped.
- [ ] **API-3** `input/mod.rs:630`: nothing checks that an event reported as inert is inert. Target: in the
  same walk, where an event answers `false`, a frame under `InputPolicy::Always` damages nothing. The
  no-op line in `keydown_wakes_only_when_focus_or_watch_exists` goes.
- [ ] **MOD-1** `internals/module_order.rs:118-228`: the order test passes on a re-export, on `super::`, on
  `palantir::` and on shipped code below a gated tail, and one of its tests asserts the first. Target: an
  unplaced target is an edge; `relative_paths`; each item after the tail is a gated `mod`, by brace depth.
  Tests: `use crate::Theme` in `primitives` yields `Theme`; `crate::gpu::test_gpu` in `gpu::atlas` yields
  `test_gpu`; of three lines with one comment, 2 are returned. The tree has none today.
- [ ] **MOD-2** `internals/module_order.rs:11`, `AGENTS.md`: the stated order allows three dependencies the
  tree does not have. Target: the merged tiers in both. Tests: `theme` naming `gpu`, `driver` naming
  `widgets` and `icons` naming `shape` are each reported.
- [ ] **DMG-4** `damage/bench/sweep/`: about 375 of its 3936 lines serve no recorded decision. Target: drop
  the run without a GPU, `Metric::Longer` and `Promote::Coverage` with their tests; without a GPU
  `cargo damage-sweep` fails with its own error; update `ps/benches/AGENTS.md` and check
  `docs/PERF.md:570`.

## Batch 20: Public surface

Files: `ui/mod.rs`, `primitives/input/`, `primitives/paint/material/mod.rs`, `theme/`,
`widgets/{checkbox,radio_group,switch,toggle_row,scroll}/`, `host/harness/`, `docs/API_SURFACE.md`.

- [ ] **THM-3** `theme/toggle.rs:28`: nine settings do nothing where they are set. Target: `ToggleTheme`
  with `CheckboxTheme`, `RadioTheme` and `SwitchTheme`, a file each; `ToggleFace` gains `type Theme`. The
  editor app names two of the fields, in a test of its theme. Tests: a radio with `check_points` fails to
  load and names the field; the three join `an_unknown_field_fails_the_load_in_every_struct`.
- [ ] **PRM-4** `primitives/paint/material/mod.rs:391`: `Animatable for Option<Material>` has a zero that
  doubles every parameter, **seen**. Target: the impl goes; `Lerp` stays.
- [ ] **API-4** `input/pointer.rs:39`: no read says what lies under the pointer in a drag. Target:
  `Ui::drop_target`; correct `Response::pointer_over`, which is false under another widget's press. Test:
  two overlapping targets, a press on a third dragged over both: the upper one.
- [ ] **API-5** `primitives/input/interaction/drag.rs`: `ended` is crate-private, so an outside widget that
  commits on `stopped` loses a cut edit. Target: `pub`; correct the doc of `released()`. Test: true for
  `Stopped` and `Cut` alone.
- [ ] **API-9** `primitives/input/shortcut/mod.rs:363`: `ShortcutMods` parses and does not print. Target:
  `Display`, sharing the label's writer. Tests: `Ctrl+Shift`, the two symbols on macOS, and empty.
- [ ] **API-10** `widgets/scroll/mod.rs:462`: each caller folds notches and pixels into a zoom by hand.
  Target: `ScrollDelta::wheel_zoom`. Test: one notch and `line_px` pixels give one factor.
- [ ] **INP-5** `primitives/input/scroll_targets/mod.rs`: a vertical touchpad swipe over a horizontal row
  pans it by fits: (0, 5), (1, 5), (0, 5) pans 5, 1, 5. Target: only an event with no pixels turns
  sideways. Test: that swipe pans 0, 1, 0; `primitives/input/scroll_targets/tests.rs:69` changes.
- [ ] **INP-7** `primitives/input/keyboard/key_press.rs:50`: `Ctrl+Shift+1` never fires on a US keyboard.
  Target: with a command key and Shift, also try the physical digit. Test: logical `!`, physical `1`
  matches; without a command key it does not.
- [ ] **API-11** Documents and callers. `#[track_caller]` on `Harness::{frame_value, advance_frames, resize,
  recover}`, `HarnessBuilder::build`, `Theme::scale_text` and `DockState::with_max_depth`; the first line
  of `Ui::request_relayout`; `PopupTrigger` in the `chrome()` list of `lib.rs:69`; `# Panics` on
  `EffectPaint::images` and `Goldens::assert_matches`; `OverlayResponse` and `TooltipResponse` in
  `widgets/tests/responses.rs`; `Ui::set_focus` says the ring keeps its state.
