# The API answers, built

Seven changes to the public API, each answering a question the API audit left open. They share one
aim: what an app gets wrong today without hearing of it, it can no longer write, or it is told.

## What is wrong

- **A GPU view shows a stale picture, or does its work again.** The app writes each frame's values
  into a shared painter and says by hand when to repaint. A forgotten `repaint(true)` shows nothing
  wrong but the picture. `init` runs once a view, so four views of one scene build its pipelines and
  upload its meshes four times, and a view that closes and opens again does both again.
- **An image says only that it is not there.** `is_resident` is `false` for an image still
  uploading, one lost with its device and one too large for the new device. Only the lost one is to
  be sent again.
- **A failure stays in the log, or nowhere.** An empty clipboard and a refused one look alike, a
  window that fails to open is a log line, and the closure that builds the app has to panic.
- **Some setters do nothing, or panic.** `RadioGroup::gap` and `child_align` do nothing on
  segments. `Scroll::zoom_config` and `RadioOption::show_with` panic in the wrong mode. The audit
  missed two: `Scroll::gap` does nothing on a scroll of both axes, and `decimals` nothing on a
  `DragValue` or a `Slider` of integers.
- **A second pass can be asked outright.** `expect_center` with `None` records a still frame twice,
  each frame.
- **An icon beside a label is placed by hand**, by a padding and a rectangle that must agree.
- **A test forces a frame by a command that does nothing**, and reads a copied image, or on an
  `OffscreenHost` copied text, through an app written for it.

## Target

### GPU views: one painter, many views

The app keeps a `GpuPainter`. It holds the app's half, `P`, and the device's half, `P::Shared`, once
for every view. A view adds what is its own.

```rust
// palantir-core, gpu_paint/mod.rs
pub trait GpuPaint: 'static {
    /// What one view shows: its camera, its shading. A view paints again where they moved.
    type Params: PartialEq + 'static;
    /// What every view draws with: pipelines, meshes.
    type Shared: 'static;
    /// What one view keeps on the device: a depth buffer of its size.
    type View: Default + 'static;

    /// Builds what the views share, from what `self` keeps, before the first paint on a device.
    fn init(&mut self, ctx: &GpuInitCtx<'_>) -> Self::Shared;

    fn paint(
        &mut self,
        shared: &mut Self::Shared,
        view: &mut Self::View,
        params: &Self::Params,
        ctx: &mut GpuFrameCtx<'_>,
    );
}

// gpu_paint/gpu_painter.rs
/// The app's one handle on a painter. No `Clone`, so its owner alone edits.
pub struct GpuPainter<P: GpuPaint> { cell: Rc<PainterCell<P>>, epoch: ContentEpoch }

impl<P: GpuPaint> GpuPainter<P> {
    pub fn read(&self) -> Ref<'_, P>;
    /// Every view of it paints again, in every window.
    pub fn edit(&mut self) -> RefMut<'_, P>;
}

// ui/assets.rs
impl Assets {
    pub fn load_painter<P: GpuPaint>(&mut self, paint: P) -> GpuPainter<P>;
}

// ui/recorder.rs
impl Recorder {
    pub fn gpu_view<P: GpuPaint>(&mut self, painter: &GpuPainter<P>, params: P::Params);
}

// palantir-widgets, gpu_view/mod.rs
pub struct GpuView<'a, P: GpuPaint> {
    widget: Widget,
    painter: &'a GpuPainter<P>,
    params: P::Params,
}

impl<'a, P: GpuPaint> GpuView<'a, P> {
    pub fn new(painter: &'a GpuPainter<P>, params: P::Params) -> Self;
}
```

A modeling app then reads so:

```rust
// update
self.scene.edit().move_vertex(vertex, to);      // all four views paint again

// record
GpuView::new(&self.scene, View { camera: self.cameras[i], shading }).show(ui);  // only its own
```

Inside core:

```rust
// gpu_paint/gpu_painter.rs
struct PainterCell<P: GpuPaint> {
    held: RefCell<Painter<P>>,
    /// Counts the edits.
    revision: Cell<u64>,
}
struct Painter<P: GpuPaint> { paint: P, shared: Option<OnDevice<P::Shared>> }

/// A value made on a device, and made again on another.
struct OnDevice<T> { device: wgpu::Device, value: T }

// common/content_epoch.rs
/// Counts what was rewritten under a name a retained tree draws by: an image updated or freed, a
/// painter edited. One for a host, held by `UiResources`, its image registry and each painter.
#[derive(Clone, Debug, Default)]
pub struct ContentEpoch(Rc<Cell<u32>>);

// gpu_paint/gpu_views.rs
pub struct GpuViewEntry {
    texture_id: TextureId,
    view: RefCell<Box<dyn ViewPaint>>,
    epoch: u64,
    recorded_at: PassStamp,
}

// gpu_paint/painted_view.rs
/// One view of a painter of any type.
pub trait ViewPaint: Any {
    fn paint(&mut self, init: &GpuInitCtx<'_>, frame: &mut GpuFrameCtx<'_>);
}

struct PaintedView<P: GpuPaint> {
    painter: Rc<PainterCell<P>>,
    params: P::Params,
    revision: u64,
    view: Option<OnDevice<P::View>>,
}
```

```
Assets::load_painter ─▶ GpuPainter<P> ── the app keeps it
                            │ Rc<PainterCell<P>>
Recorder::gpu_view(&painter, params)
  └▶ GpuViews::record ─▶ the row of the node
        same painter: compare params and revision ─▶ move the epoch where either moved
        another:      a new row and a new texture

GpuViewTargets::paint_gpu_views ─▶ ViewPaint::paint
        shared of another device, or none ─▶ GpuPaint::init
        view   of another device, or none ─▶ Default
        ─▶ GpuPaint::paint
```

- **Ownership.** The `Rc` is shared for a reason: the app holds the painter, and a row must paint it
  after `record` has returned. Only the app's handle can edit, in `update`, and the host alone
  paints, so the two borrows never meet.
- **Memory.** A view allocates once, as it first shows. A warm frame compares and allocates nothing.
- **Every window follows an edit**, as it follows `update_image`: the `ContentEpoch` takes the place
  of the image epoch in a frame's baseline. So a motion goes into `Params`, not into an edit.
- **One `Shared` serves every view**, as palantir gives each view a texture of one format.
- **`init` needs the whole scene**, as it runs again after a lost device. `P` therefore keeps what
  it uploads, or the means to make it.

`ViewContent`, `GpuView::repaint` and `GpuViewTargets`' `initialized` go.

### Images: four states

```rust
// palantir-core, image_registry/image_state.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageState {
    /// The device holds it. Always so for a recorder with no device.
    Ready,
    /// Its bands are still to land.
    Streaming,
    /// A lost device took it: `Assets::update_image` brings it back.
    Lost,
    /// A lost device took it, and the new one takes no texture of its size.
    TooLarge,
}

impl ImageHandle { pub fn state(&self) -> ImageState; }          // is_resident goes
pub trait ImageStore { fn state(&self, id: TextureId, size: UVec2) -> ImageState; /* holds goes */ }
```

The store derives it and keeps nothing new: a texture is `Ready`, a stream `Streaming`, and of the
rest the device's limit tells `Lost` from `TooLarge`. The showcase's `has_landed` goes, and so does
Darkroom's `FullImage::Uploading`.

### Failures reach the app

```rust
// palantir-core, ui/commands.rs
impl<A> Commands<A> {
    pub fn paste_text(
        &mut self,
        map: impl FnOnce(Result<Option<String>, ClipboardError>) -> A + 'static,
    );
    pub fn paste_image(
        &mut self,
        map: impl FnOnce(Result<Option<Image>, ClipboardError>) -> A + 'static,
    );
    pub fn open_window(
        &mut self,
        token: WindowToken,
        config: WindowConfig,
        map: impl FnOnce(Result<(), OpenWindowError>) -> A + 'static,
    );
}

pub enum Ask<A> {
    /* Send, Screenshot as today */
    PasteText(Answer<Result<Option<String>, ClipboardError>, A>),
    PasteImage(Answer<Result<Option<Image>, ClipboardError>, A>),
    OpenWindow(Box<OpenAsk<A>>),
}

// window/window_commands.rs
/// A window to open, with the action its outcome becomes. `Answer` moves beside it.
pub struct OpenAsk<A> {
    /// The window that asked.
    pub from: WindowToken,
    pub token: WindowToken,
    pub config: WindowConfig,
    pub map: Answer<Result<(), OpenWindowError>, A>,
}

pub enum WindowOp<A> {
    Open(Box<OpenAsk<A>>),
    /// An open that a later close took back: it only answers.
    Withdrawn(Box<OpenAsk<A>>),
    Close(WindowToken),
}

/// In the order they came, so `WindowOutbox<A>` and the runtime's queue take the parameter too.
pub struct WindowCommands<A> { ops: Vec<WindowOp<A>> }

// window/error.rs
#[derive(Debug)]
pub enum OpenWindowError {
    /// The window is open already; the ask changed nothing.
    AlreadyOpen,
    /// A later command closed it before it opened.
    Withdrawn,
    /// The system or the device gave no window; its source says why.
    Refused { source: Box<dyn Error + Send + Sync> },
    /// An `OffscreenHost` opens none. Its owner reads the ask in `window_commands`.
    NoWindows,
}

// palantir-host, winit/winit_host_builder.rs
pub fn build(
    self,
    create_app: impl FnOnce(Assets, HostHandle<T>) -> Result<T, Box<dyn Error + Send + Sync>>
        + 'static,
) -> Result<WinitHost<T>, WinitHostError>;

// winit/error/mod.rs, WinitHostError
CreateApp { source: Box<dyn Error + Send + Sync> },
```

A window opens after the frame that asked, so its answer comes in a later one:

```
update ─▶ Commands::open_window ─▶ UpdateRounds ─▶ WindowOutbox<A> ─▶ the runtime's queue
WinitRuntime::drain_window_requests, each op in turn
   Open      ─▶ spawn_window ─▶ Ok, AlreadyOpen or Refused
   Withdrawn ─▶ Withdrawn
   Close     ─▶ close_window
   each ask  ─▶ (ask.map)(outcome) ─▶ WindowFrames::answer(action) on the window `from`
                                       which owes a frame, whose `update` takes the action
```

- **An ask carries its own answer**, a `FnOnce`, so it is answered once and no table matches the
  two. An answer to a window that closed goes with it, as a screenshot's does.
- **Two opens of one token each run.** The second finds the window open and hears `AlreadyOpen`, as
  it does a frame later. Today the second replaces the first's config, in one frame alone.
- **A `Harness` answers `Ok`**, or `AlreadyOpen`, and an `OffscreenHost` `NoWindows`. What they list
  in `window_commands` stays as it is.
- **`UiCommands::open_window` goes**, with its `Command::OpenWindow`.
- **`build` takes one error type**, so `?` works on any error and a closure that cannot fail ends in
  `Ok(app)`. A type parameter would leave that closure's error for the app to name. eframe's
  [`AppCreator`](https://docs.rs/eframe/latest/src/eframe/epi.rs.html) is the same.

### Modes are types

```rust
// palantir-widgets, scroll/mod.rs: the modes of `Panel<L>`
pub struct Scroll<'a, L = Stack> { /* as today, with `layout: L` for `gap` and `child_align` */ }

impl<'a> Scroll<'a, Stack>  { vertical, horizontal, gap, child_align, and every fn by id }
impl<'a> Scroll<'a, Layers> { both, child_align, zoom_config }
impl<'a, L: WidgetLayout> Scroll<'a, L> { every other setter, show }

// radio_group/mod.rs
pub enum RadioLook<'a> { Pip(PipLook<'a>), Segment(Option<&'a SegmentedTheme>) }

#[derive(Clone, Copy, Debug, Default)]
pub struct PipLook<'a> { style: Option<&'a RadioTheme>, gap: f32, child_align: Align }

impl<'a> PipLook<'a> {
    pub fn with_style(self, style: &'a RadioTheme) -> Self;
    pub const fn with_gap(self, gap: f32) -> Self;
    pub fn with_child_align(self, align: impl Into<Align>) -> Self;
}
```

```rust
// bound_num/mod.rs, sealed as `Numeric` is: `f32` and `f64`
pub trait Fractional: Numeric {}

impl<T: Fractional> DragValue<'_, T> { pub const fn decimals(self, n: usize) -> Self; }
impl<T: Fractional> Slider<'_, T>    { pub const fn decimals(self, n: usize) -> Self; }
```

`Scroll::offset(ui, id)` and its like stay as they are written: they sit in one `impl`, so the
compiler finds the mode by itself. The assert in `zoom_config` goes, and so does the branch on the
axes in `show`.

### One leading icon

```rust
// palantir-widgets, widgets/glyph.rs
/// What stands before a label, in a square of the label's line height.
#[derive(Clone, Copy)]
pub enum Glyph<'a> {
    /// An icon of the registry, in the label's ink.
    Icon(IconHandle),
    /// Drawn by the app, handed the label's style.
    Painted(&'a dyn Fn(&mut Recorder, &TextStyle)),
}
impl From<IconHandle> for Glyph<'_>;

impl<'a> Button<'a>      { pub fn icon(self, icon: impl Into<Glyph<'a>>) -> Self; }
impl<'a> TextEdit<'a>    { pub fn icon(self, icon: impl Into<Glyph<'a>>) -> Self; }
impl<'o> RadioOption<'o, '_, T> { pub fn icon(self, icon: impl Into<Glyph<'o>>) -> Self; }
// ButtonTheme and TextEditTheme gain `gap: f32`. RadioOption::show_with goes.
```

```rust
Button::new("Open").icon(icons.open).show(ui);
Button::new("Open").icon(Glyph::Painted(&|ui, text| folder(ui, text.color))).show(ui);
```

With no icon a button stays one node. With one it becomes a row, as a segment does today, and
`text_align` places the two together. A field clips what it holds to its padding, so an icon there
would be cut away. With one, the text and its clip move into a node of their own past the icon, as a
`Scroll` holds its viewport. The icon stays as the text pans, and a press on it is one on the field.

`Button::show_with` stays. It paints over the whole face, which is another job. Darkroom's toolbar
chips keep it, as their icon has a size of its own.

### No `expect_center`

Darkroom asks whether each port stands where its wire was drawn, through `tracked`:

```rust
// darkroom, canvas_geometry/mod.rs
#[derive(Clone, Copy)]
struct Taken { widget: WidgetId, within: WidgetId, center: Option<Vec2> }

/// Two places on a large canvas round apart by less than this.
const PLACE_SLACK: f32 = 1.0 / 32.0;

impl Taken {
    /// A widget the layout does not hold stands nowhere else.
    fn holds(&self, window: &Window) -> bool {
        let rects = window.layout_rect(self.widget).zip(window.layout_rect(self.within));
        rects.is_none_or(|(widget, within)| {
            let now = widget.center() - within.min;
            self.center.is_some_and(|taken| (now - taken).abs().max_element() <= PLACE_SLACK)
        })
    }
}

ui.tracked(taken, Taken::holds);
```

`CanvasGeometry::rebuild` opens each pass by reading every place the last layout holds, so the
answer starts at `true`. A layout that puts a port elsewhere, or a new node anywhere, turns it to
`false`, and the frame records again. An app that never fills its place in gets `false` both times,
and no second pass. The cost is one more read a port as it records, two hash lookups.

`LayoutReads::centers`, `CenterRead` and core's `PLACE_SLACK` go.

### Test hosts

```rust
impl<A> Harness<A> {
    /// The window owes a frame that runs the app.
    pub fn request_repaint(&mut self) -> &mut Self;
    pub fn clipboard_image(&self) -> Option<Image>;
}
impl<A> OffscreenHost<A> {
    pub fn request_repaint(&mut self) -> &mut Self;
    pub fn clipboard_text(&self) -> Result<Option<String>, ClipboardError>;
    pub fn clipboard_image(&self) -> Result<Option<Image>, ClipboardError>;
}
```

An `OffscreenHost` may read the system's clipboard, which can refuse. A `Harness` reads its own.

## Decisions

- **A painter's resources hang on a handle, not on its type.** iced keeps one pipeline for each
  primitive type
  ([`primitive.rs`](https://docs.rs/crate/iced_wgpu/0.14.0/source/src/primitive.rs)), which cannot
  keep two open scenes apart. egui's
  [`CallbackResources`](https://docs.rs/egui-wgpu/latest/egui_wgpu/trait.CallbackTrait.html) is one
  store for all callbacks, where two scenes need keys of their own.
- **An empty clipboard is no error.** It is a normal answer to a paste, so it is `Ok(None)`, as the
  clipboard itself answers.
- **One `icon` takes a registry icon or a drawn one.** Darkroom draws each of its icons with shapes,
  and Compose's
  [`leadingIcon`](https://developer.android.com/reference/kotlin/androidx/compose/material3/TextField.composable)
  takes any content too. Refused: registry icons alone, which leaves such an app to place its icons
  by hand, and a second setter for drawn ones, which an app can set beside the first.
- **A drawn glyph is borrowed, not a type parameter.** A parameter would show in the type of every
  button and field for what few of them have. The cost is one dynamic call an icon, and a closure
  written in the statement that shows the widget.
- **An edit tells the views, not a number the app raises.** `GpuPainter::edit` is the one way to the
  painter's data, so a view cannot miss one. Refused: a scene revision in `Params`, which an app
  forgets to raise.
- **Images and painters share one epoch.** A window has the same to do for either: record again, as
  something it draws by name was rewritten.
- **Opening a window is the app's alone.** Its answer is an action, so it sits on `Commands` and not
  on the `UiCommands` a widget's handler gets. Refused: one without an answer there, a second route
  that fails unheard.
- **How a pick read back from the GPU reaches the app stays open** (`docs/ISSUES.md`, "Decide").
- **A radio group keeps its look as a value.** Refused: the look as a type parameter, as for
  `Scroll`. An app may choose the look at run time, which a type cannot.

## Plan

Each batch leaves both gates green. Darkroom follows in the same round, and `cargo surface` shows
only what the batch names.

1. **`tracked` alone, and the test hosts.** Darkroom's tests hold a wire to its port as a node
   resizes, appears by an undo, and in a window's first frame. If one fails after the change, the
   batch stops and `expect_center` stays. Core's test of a center moves to `tracked` and gains the
   place never filled in: one pass a frame. Darkroom's empty commands become `request_repaint`.
2. **Image states.** One table: loaded, streaming, landed, device lost, lost under a stream, a
   smaller device.
3. **Failures.** A paste of text, of nothing and refused. A window opened, open already, withdrawn
   in the same update, and refused. Two windows that ask for one token: one `Ok`, one `AlreadyOpen`.
   The tests that open a window through `Harness::command` ask in an `update`. An app that fails to
   build ends `run` with `CreateApp`.
4. **Modes and icons.** The wrong combinations no longer compile, so their panic tests go, each for
   a `compile_fail` doc example. The icons of Darkroom's start page take their label's line height,
   where they are 18 px today. New tests hold an iconed button's and field's layout to exact places,
   the field's while its text pans, and a press on the icon to the focus.
5. **GPU views.** One `init` for two views, and for a view that closes and opens. An edit repaints
   both, a camera one. An edit in one window reaches the other. A new device builds both halves
   again. Both cubes are rewritten, and the alloc test holds a warm view to no allocation.

When a batch lands, its lasting decisions move to the `AGENTS.md` of their part, and this file goes
with the last.
