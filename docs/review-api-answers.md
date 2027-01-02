# The API answers, built

Changes to the public API, each answering a question the API audit left open. They share one
aim: what an app gets wrong today without hearing of it, it can no longer write, or it is told.

## What is wrong

- **A GPU view shows a stale picture, or does its work again.** The app writes each frame's values
  into a shared painter and says by hand when to repaint. A forgotten `repaint(true)` shows nothing
  wrong but the picture. `init` runs once a view, so four views of one scene build its pipelines and
  upload its meshes four times, and a view that closes and opens again does both again.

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

## Decisions

- **A painter's resources hang on a handle, not on its type.** iced keeps one pipeline for each
  primitive type
  ([`primitive.rs`](https://docs.rs/crate/iced_wgpu/0.14.0/source/src/primitive.rs)), which cannot
  keep two open scenes apart. egui's
  [`CallbackResources`](https://docs.rs/egui-wgpu/latest/egui_wgpu/trait.CallbackTrait.html) is one
  store for all callbacks, where two scenes need keys of their own.
- **An edit tells the views, not a number the app raises.** `GpuPainter::edit` is the one way to the
  painter's data, so a view cannot miss one. Refused: a scene revision in `Params`, which an app
  forgets to raise.
- **Images and painters share one epoch.** A window has the same to do for either: record again, as
  something it draws by name was rewritten.
- **How a pick read back from the GPU reaches the app stays open** (`docs/ISSUES.md`, "Decide").
## Plan

Each batch leaves both gates green. Darkroom follows in the same round, and `cargo surface` shows
only what the batch names.

5. **GPU views.** One `init` for two views, and for a view that closes and opens. An edit repaints
   both, a camera one. An edit in one window reaches the other. A new device builds both halves
   again. Both cubes are rewritten, and the alloc test holds a warm view to no allocation.

When a batch lands, its lasting decisions move to the `AGENTS.md` of their part, and this file goes
with the last.
