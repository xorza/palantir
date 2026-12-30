# Layout: who owns what

Paths are under `crates/palantir-core/src/`, unless they name a crate.

## Proposal

The two passes, the public `Layout` and the split of `panels` from `layout` are right. What is
wrong is smaller and repeats: **a value and the thing that owns it live apart, so both are handed
down together.** The measure cache writes its snapshot, and the scratch reads it back. A pass
borrows the whole engine, and wraps its other two inputs in a struct. The grid carries an axis
beside the axis's own tracks. A new side table of the tree is told in eleven places.

Four bugs come from the same places, each shown by a test that fails today. They are fixed first.
Then each fact gets one owner. Twelve types that only carried values go and five come, and the
longest parameter list in layout goes from seven to three. The public API changes in one place: a
widget takes its tracks or its layout in the call that records it.

### Four bugs

- **A pane's content floor jumps after a popup moves**, from 40 px to 240 in the test, so a
  splitter will not shrink the pane until something else changes. On a run where only an overlay
  moved, a restored subtree leaves out its content sizes, and `PlaneLayout::finish` takes the
  pane's size for its floor.
- **A panel put nowhere, then placed again at width 0, has lost its text**, which panics in debug.
  By the code, a release build paints another run or panics. `capture_container_text` stores an
  empty list of runs for it, which reads as "these are its runs".
- **A grid lays out by another grid's tracks** when it records in a layer opened after its
  `grid_tracks`, or a frame later. The widget holds a bare index into the tables of one plane in
  one pass.
- **A panel that stops drawing text keeps its shaped buffers** until the widget leaves. Only a
  panel that has text is asked to drop the rows it no longer uses.

The first is a mode that should not exist: `cache_rebuild` decides whether a restore is complete.
A restore copies everything or it is no restore, so the flag goes.

The third is a gap in the public API. One call stores the tracks in the current layer's tree,
another records the widget, and whatever stands between them can change the layer or the frame. One
call leaves no between:

```rust
// before
panel.place_by(ui, None, layout);                // a row in the current layer's tree
panel.record(ui, None, body);                    // reads that row number in the tree of now
// after
panel.record_by(ui, None, None, layout, body);   // chrome, viewport, layout
```

### The snapshot is written by one type and read back by another

`MeasureCache` copies the engine's columns into the snapshot. `LayoutScratch` copies them back,
through a `CachedSubtree` of borrowed columns and a `RestoreTarget`. So `layout_scratch` and
`cache` import each other, and a new column is added in both.

```
before                                      after
MeasureCache::capture_tree(CaptureTreeInput)   MeasureSnapshot::capture_tree(tree, scratch, out)
MeasureCache::try_lookup -> CachedSubtree      MeasureSnapshot::subtree(key) -> CachedSubtree
LayoutScratch::restore_after_cache_hit(        CachedSubtree::restore(node, scratch, out)
    CachedSubtree, RestoreTarget)
layout_scratch <-> cache                       cache -> layout_scratch
```

The snapshot now fills itself and answers from itself, and the cache is only the pair of them, last
frame's and this one's. A pass reads the one while `run` fills the other, so a plane needs one pass
where today it builds two. The scratch is plain columns. Taffy does the same: its
[`Cache`](https://docs.rs/taffy/latest/taffy/tree/struct.Cache.html) has the `get` and the `store`.

The key of a subtree, its widget id and hash, is also put together in four places. It gets one
constructor.

### A pass borrows the engine instead of what it uses

`LayoutPass` and `IntrinsicPass` each hold `&mut LayoutEngine` and a `PlaneInput`, a struct that
only bundles a reference to the tree and one to the text. `LayoutPass` builds a new
`IntrinsicPass` for each content size a panel asks for, and forwards four methods to it.

```
before                                 after
LayoutPass                             LayoutPass
├─ &mut LayoutEngine  (all of it)      ├─ owns IntrinsicPass
├─ PlaneInput {&Tree, &InternedText}   │   ├─ &MeasureSnapshot   last frame's, read only
├─ &mut PlaneLayout                    │   ├─ &mut LayoutScratch
└─ origin                              │   ├─ &mut TextSystem
  builds an IntrinsicPass per query    │   ├─ &Tree
                                       │   └─ InternedText
                                       ├─ &mut PlaneLayout
                                       └─ origin
```

Measuring is asking for content sizes plus writing the output, so the pass that does both owns
the one that asks. Flutter splits the two the same way: a dry layout computes a size "without
changing any internal state"
([`computeDryLayout`](https://api.flutter.dev/flutter/rendering/RenderBox/computeDryLayout.html)).
The borrows now also say that a run reads last frame's snapshot and never writes it.

### The grid hands its axis around in pieces

An axis of the grid is five values: which axis it is, its tracks, their ranges, the lists it works
in, and the lists its tracks share a line through. Each method takes the ones it needs:

```rust
// before
fn fill_share(self, axis: Axis, grid_axis: GridAxis<'_>, ranges: TrackRanges<'_>,
    work: &mut AxisWork, shares: &mut TrackShares, children: &mut MeasuredChildren<'_>) -> f32
// after
fn fill_share(&mut self, axis: GridAxis<'_>, children: &mut MeasuredChildren<'_>) -> f32
```

`GridAxis` learns which axis it is and whether the grid hugs along it. `AxisWork` owns the share
lists. It sorts the tracks into them once, by `load`, and answers `wants`, `gives_way` and `share`
from them. Today `wants`, `gives_way` and `solve` each sort the tracks anew, by rules that must
agree.

### A child is described twice

`ChildSettings` and `PlacedChild` hold the same two references. To read what a child measured to,
arrange builds a whole `PlacedChild`, bounds lookup included, and drops all but one field.
`PlacedChild` gets the settings as a field and moves to `panels`, where its one rule belongs. The
pass answers `measured(node)` directly.

### A run of any panel is called a placing

`Placing` once ran the widgets an app places. It now runs every panel, while `Placings`,
`PlacingDef` and `PlacingId` still mean the app's alone. The run becomes `PanelRun`, and its
scratch `PanelScratch`.

### The tree's side tables have no owner

`Tree` holds five side tables as loose fields. They are listed again in `RecordedCols`,
`RollupInputs`, `RollupPass`, and in every function that swaps, clears, compares or hashes them.

```
before                                   after
Tree ── 5 tables                         Tree         ── owns SideTables
RollupInputs ── the same 5, last pass's  RollupInputs ── owns SideTables, last pass's
RecordedCols ── &mut to 8 columns        (gone)
RollupPass   ── 12 borrows               RollupPass   ── 4 borrows
```

### Shaped text is found by counting

Shaped runs are appended in the order they happen to be shaped: leaves in measure, panels after
arrange. So the cascade and the encoder each walk a node with a cursor that must advance on every
text it meets, and the snapshot holds a panel's runs apart from a leaf's. Nothing says whether a run
was shaped at all, which is how a panel lost its text.

A run gets its number as it is recorded, and everything of it is found by that number:

```
before                                        after
TextRuns: the n-th text of this node          ShapeRecord::Text { run } → PlaneLayout.runs[run]
text_spans, container_spans                   NodeRecord.runs: the runs of a subtree, one slice
two captures, before and after panel text     one capture, once all is shaped
Some(empty span): shaped, or never?           None: never shaped
```

A panel's run is kept from the last frame when its row was shaped at the width it has now.

### A text run is described three times

A recorded run is read as a `TextShapeInput`. The pass takes it apart into a `TextRunSlot`, a
request and a `RunBinding`, and the text system puts them together again as a `ReuseRow`. The pass
also works out what a run's wrapping makes of its size, which is the text system's business. One
`RecordedRun` goes all the way, and the text system answers sizes.

### Data structures

Layout:

```rust
// layout/layout_scratch.rs: one plane's working columns, by node. No mode, no cache.
pub struct LayoutScratch {
    pub counters: LayoutCounters,            // takes `restores` from MeasureCache
    pub measure: MeasureCols,
    pub(super) local: Vec<Vec2>,
    pub(super) kept: KeptPool,               // beside the columns, as the snapshot copies it
    pub(super) arrange_src: Vec<Option<NonMaxU32>>,
    pub(super) replay_origins: Vec<ReplayOrigin>,
    pub(super) panels: PanelScratch,
}

// layout/panel_scratch.rs: the stacks the panels of a run nest on. Empty between runs.
pub(crate) struct PanelScratch {
    free_lists: Vec<Vec<OfferedChild>>,
    pub(super) rows: Vec<PlacedRow>,
    pub(super) works: WorkPool,
}
impl PanelScratch {
    pub(super) fn open(&mut self, tree: &Tree, node: NodeId) -> Vec<OfferedChild>;
    pub(super) fn close(&mut self, offered: Vec<OfferedChild>);
}

// layout/cache/subtree_key.rs: what a subtree is, whatever it is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SubtreeKey { widget_id: WidgetId, subtree_hash: ContentHash }
impl SubtreeKey {
    pub(crate) fn of(tree: &Tree, node: NodeId) -> Self;   // the one constructor
}

// layout/cache/measure_snapshot.rs: one frame's measure; every read of it is here.
pub struct SubtreeDesc {                      // `available` goes: the row of `nodes.start` has it
    pub subtree_hash: ContentHash,
    pub nodes: Span,
    pub(super) kept: Span,
    pub runs: Span,
}
pub struct MeasureSnapshot {                  // as now, but for its text:
    pub(super) runs: Vec<Option<ShapedRun>>,  // every plane's; `text_spans`, `container_spans` go
    kept_bounds: Vec<Span>,                   // what a capture works in
}
impl MeasureSnapshot {
    /// Once the plane's text is shaped, its panels' too.
    pub(super) fn capture_tree(&mut self, tree: &Tree, scratch: &LayoutScratch, out: &PlaneLayout);
    pub(crate) fn subtree(&self, key: SubtreeKey) -> Option<CachedSubtree<'_>>;
    pub(crate) fn arranged_size(&self, row: usize) -> Option<Size>;
    pub(crate) fn arranged(&self, base: usize, len: usize) -> ArrangedRows<'_>;
}

// layout/cache/cached_subtree.rs: a subtree found in the snapshot, its hash checked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CachedSubtree<'a> { snapshot: &'a MeasureSnapshot, desc: &'a SubtreeDesc }
impl<'a> CachedSubtree<'a> {
    pub(crate) fn intrinsics(self) -> &'a IntrinsicSizes;
    /// Its measure, where that holds under `available`.
    pub(crate) fn measured_in(self, available: Size) -> Option<NodeMeasure>;
    /// Every column, on every run. Names each column, so a new one does not compile without it.
    pub(crate) fn restore(self, at: NodeId, scratch: &mut LayoutScratch, out: &mut PlaneLayout);
}

// layout/cache/mod.rs: the pair of snapshots, and their turn.
pub struct MeasureCache {
    pub prev: MeasureSnapshot,
    pub cur: MeasureSnapshot,
    pub snapshot_rebuilds: BenchOnly<u32>,
}
impl MeasureCache {
    pub(super) fn begin_frame(&mut self);
    pub(super) fn end_frame(&mut self);
    pub(super) fn forget_all(&mut self);      // `LayoutEngine::forget` alone calls it
}

// layout/engine.rs
pub struct LayoutEngine { scratch, text, cache, last_roots: Vec<RootRun> }   // as now
struct RootRun { subtree: SubtreeKey, available: Size, plane: Plane, slot: Rect }
impl LayoutEngine {
    pub fn run(&mut self, forest: &Forest, surface: Rect, out: &mut FrameLayout);
    /// Drops the snapshots and `last_roots`, so the next run compares as `Differs`.
    pub fn forget(&mut self);
}

// layout/intrinsic/intrinsic_pass.rs: content sizes; no output in reach.
pub(crate) struct IntrinsicPass<'a> {
    pub(crate) last: &'a MeasureSnapshot,
    pub(crate) scratch: &'a mut LayoutScratch,
    pub(crate) text: &'a mut TextSystem,
    pub(crate) tree: &'a Tree,
    pub(crate) interned_text: InternedText<'a>,
}
impl IntrinsicPass<'_> {
    pub(crate) fn query(&mut self, node: NodeId, query: IntrinsicQuery) -> &IntrinsicSizes;
}

// layout/pass.rs
pub(crate) struct LayoutPass<'a> {
    pub(super) intrinsics: IntrinsicPass<'a>,
    pub(super) out: &'a mut PlaneLayout,
    origin: Vec2,
}
impl<'a> LayoutPass<'a> {
    pub(super) const fn new(intrinsics: IntrinsicPass<'a>, out: &'a mut PlaneLayout) -> Self;
    /// Measures and arranges one root. A collapsed one is not measured: it has no size, at the
    /// corner of the slot it would have. Answers the slot.
    pub(super) fn lay_out_root(&mut self, root: &RootSlot, surface: Rect) -> Rect;
    pub(super) fn shape_container_text(&mut self);
    pub(super) fn measure(&mut self, node: NodeId, available: Size) -> NodeMeasure;
    pub(super) fn arrange(&mut self, node: NodeId, slot: Rect);
    /// What `node` measured to, as a parent places it: its width kept.
    pub(super) fn measured(&self, node: NodeId) -> Measured;
}

// layout/shaped_run.rs: a run as it was shaped, and the width it was offered.
#[derive(Clone, Copy, Debug)]
pub struct ShapedRun { pub shaped: ShapedText, pub offered_w: f32 }

// layout/plane_layout.rs
pub struct PlaneLayout {                      // as now, but for its text:
    pub runs: Vec<Option<ShapedRun>>,         // by run of the plane; `None` where none was shaped
}
impl PlaneLayout {
    /// What a painted text shows. Panics where the run was not shaped.
    pub fn shaped(&self, run: u32) -> &ShapedText;
    /// From `drivers`, for the pass and the cascade. The match stays exhaustive.
    pub(crate) fn outside_input(&self, tree: &Tree, mode: LayoutMode) -> Option<Size>;
}
```

Panels:

```rust
// layout/drivers/panel_run/mod.rs: one panel, and the layout that runs it.
pub(super) struct PanelRun<L> {
    node: NodeId,
    layout: L,
    viewport: Option<NodeId>,
    rigid: BVec2,
}                                             // `child_align` goes: `Node::cols` resolves a grid's

// panels/run_layout.rs: the layout by value, so no caller keeps one alive to lend it.
pub(crate) struct Given<'t, L: Layout> { pub(crate) layout: L, pub(crate) list: &'t L::List }

// panels/measured_children.rs: one method in place of two; the public pair stays.
pub(crate) trait MeasureChild: Debug {
    fn content_size(&mut self, node_idx: u32, axis: Axis, req: LenReq) -> f32;
    // fits, offer, measure, keep, works: as now
}

// panels/placed_child.rs, from primitives/layout/
pub(crate) struct PlacedChild<'a> {
    pub(crate) settings: ChildSettings<'a>,
    pub(crate) measured: Measured,
    pub(crate) rigid: BVec2,
}
impl PlacedChild<'_> {
    pub(crate) fn arrange_rect(self, fallback: Align, slot: Rect) -> Rect;
    pub(crate) fn arrange_size(self, slot: Size) -> Size;
}

// panels/hug_item, panels/fill_item: `idx: usize` for `key: K`; no other key was ever used.
pub(crate) struct HugItem { pub(crate) idx: usize, pub(crate) size: f32, lo: f32, hi: f32 }

// panels/grid/grid_axis.rs: one axis as it was set. Copy.
pub(super) struct GridAxis<'t> {
    pub(super) axis: Axis,
    pub(super) tracks: &'t [Track],
    pub(super) gap: f32,
    /// Whether the grid hugs along it.
    pub(super) hugs: bool,
}

// panels/grid/axis_work.rs: one axis as a run sizes it.
#[derive(Debug, Default)]
pub(super) struct AxisWork {
    pub(super) sizes: Vec<f32>,
    pub(super) extents: Vec<f32>,
    pub(super) offsets: Vec<f32>,
    /// The tracks as they share the line, from `load`: those that give way, and the Fill ones.
    hugs: Vec<HugItem>,
    fills: Vec<FillItem>,
    /// What the other tracks and the gaps take of it.
    fixed: f32,
    /// A span's own share, apart from `fills`, which outlive it.
    pub(super) span_fills: Vec<FillItem>,
}
impl AxisWork {
    /// Sorts the tracks by what they hold. Every answer below reads that.
    pub(super) fn load(&mut self, axis: GridAxis<'_>, ranges: TrackRanges<'_>);
    pub(super) fn line(&self, axis: Axis, children: &mut MeasuredChildren<'_>) -> f32;
    pub(super) fn share(&mut self, line: f32);
    pub(super) fn fill_share(&mut self, axis: GridAxis<'_>, children: &mut MeasuredChildren<'_>)
        -> f32;
    pub(super) fn set_offsets(&mut self, gap: f32);
}
pub(crate) struct GridWork {
    cells: GridCells,
    cols: AxisWork,
    rows: AxisWork,
    measured: Vec<Measured>,
}                                             // TrackShares goes
```

`share` runs twice on one `load`, so `FillItem::distribute` starts by thawing its items.

Tree:

```rust
// scene/tree/side_tables.rs: the rows nodes point into, by what most nodes lack.
#[derive(Debug, Default)]
pub struct SideTables {
    pub bounds: Vec<BoundsExtras>,
    pub panels: Vec<PanelExtras>,
    pub chrome: Vec<ChromeRow>,
    pub(crate) grid_tracks: Vec<Track>,
    pub(crate) grid_defs: Vec<GridDef>,
    pub(crate) placing_defs: Vec<PlacingDef>, // the layouts they name stay on the tree
}
impl SideTables {
    /// Takes the rows of `live` and leaves it empty, every buffer traded.
    pub(super) fn take_from(&mut self, live: &mut Self);
    pub(super) fn same_structure(&self, last: &Self) -> bool;
    pub(super) fn same_values(&self, last: &Self) -> bool;
}

// scene/tree/placings.rs: the layouts an app gave, a store a type. No longer the definitions.
pub(crate) struct Placings(TypeSlots<dyn LayoutStore>);
impl Placings {
    pub(super) fn clear(&mut self);
    pub(super) fn push<L: Layout>(&mut self, viewport: Option<PlacingViewport>, layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>) -> PlacingDef;
    pub(crate) fn layout(&self, def: PlacingDef) -> PlacedLayout<'_>;
}

// scene/tree/subtree_rollups.rs: gains the bit set filled with the hashes.
pub struct SubtreeRollups { pub node, pub subtree, pub layout_subtree, pub container_text: BitSet }

// scene/tree/rollup_pass.rs
pub(super) struct RollupPass<'a> {
    records: &'a NodeRecords,
    shapes: &'a Shapes,
    tables: &'a SideTables,
    rollups: &'a mut SubtreeRollups,
}

// scene/tree/text_run_site.rs: where a run was recorded. By its number, in `Tree::text_runs`.
#[derive(Clone, Copy, Debug)]
pub struct TextRunSite { pub node: NodeId, pub shape_idx: u32, pub ordinal: u16 }

// scene/tree/node_record.rs: two columns more, written as `shape_span` is.
pub struct NodeRecord {                       // as now, and
    pub runs: Span,                           // every run of the subtree
    pub own_runs: u16,                        // the node's alone, for the rows it no longer uses
}

// shape/record/mod.rs: the number `Tree::push_shape` gives it, which no hash reads.
ShapeRecord::Text { run: u32, .. }

impl Tree {
    pub(crate) fn recorded_run<'a>(&'a self, text: &InternedText<'a>, run: u32) -> RecordedRun<'a>;
}
```

The one call, in place of `grid_tracks`, `place_by` and `place_by_list`:

```rust
// widget_core/widget/mod.rs
impl Widget {
    pub fn record_grid<U: Recording, R>(self, ui: &mut U, chrome: Option<&Chrome>,
        rows: &[Track], cols: &[Track], body: impl FnOnce(&mut U) -> R) -> R;
    pub fn record_by<U: Recording, L: Layout<List = ()>, R>(self, ui: &mut U,
        chrome: Option<&Chrome>, viewport: Option<WidgetId>, layout: L,
        body: impl FnOnce(&mut U) -> R) -> R;
    pub fn record_by_list<U: Recording, L: Layout<List = [T]>, T: NoUninit, R>(self, ui: &mut U,
        chrome: Option<&Chrome>, viewport: Option<WidgetId>, layout: L,
        list: impl IntoIterator<Item = T>, body: impl FnOnce(&mut U) -> R) -> R;
}
```

Text:

```rust
// text/recorded_run.rs: one run as a node recorded it, and the row that answers for it.
#[derive(Clone, Copy, Debug)]
pub struct RecordedRun<'a> {
    pub slot: TextRunSlot,
    pub request: TextShapeRequest<'a>,        // unbounded: every bounded key is made from it
    pub wrap: TextWrap,
    pub halign: HAlign,
}

// text/system.rs
pub struct RunContent { pub min: Size, pub max: Size }
pub struct RunMeasure { pub shaped: ShapedText, pub size: Size, pub(crate) stable_from_w: f32 }
impl TextSystem {
    pub(crate) fn content(&mut self, run: &RecordedRun<'_>) -> RunContent;
    pub fn measure(&mut self, run: &RecordedRun<'_>, available_w: Option<f32>) -> RunMeasure;
}
```

`layout/text/` goes: the walks over a node's shapes give way to `runs`, and `Tree::recorded_run`
makes the run. It is the tree's, as `text` stands below `scene`.

### Ownership

```
Window
├─ owns LayoutEngine
│  ├─ owns LayoutScratch
│  │  ├─ owns MeasureCols, local, KeptPool, arrange_src    by node of the plane being laid out
│  │  └─ owns PanelScratch ── owns WorkPool                stacks, by depth of nesting
│  ├─ owns TextSystem
│  ├─ owns MeasureCache
│  │  ├─ owns MeasureSnapshot (prev)                       SubtreeDesc: spans into its columns
│  │  └─ owns MeasureSnapshot (cur)
│  └─ owns Vec<RootRun>
├─ owns FrameLayout ── owns PlaneLayout per plane          what the cascade and encoder read
└─ owns Forest
   └─ owns Tree per plane
      ├─ owns NodeRecords ── index → SideTables rows, span → text runs
      ├─ owns Vec<TextRunSite>                             by run, as PlaneLayout.runs
      ├─ owns SideTables ── PlacingDef: slot → Placings
      ├─ owns Placings                                     the pass's layouts, by type
      ├─ owns SubtreeRollups
      └─ owns RollupInputs ── owns NodeRecords, SideTables of the last pass

LayoutPass (one plane, inside run)
├─ owns IntrinsicPass
│  ├─ borrows &MeasureSnapshot (prev)
│  ├─ borrows &mut LayoutScratch, &mut TextSystem
│  └─ borrows &Tree, InternedText
└─ borrows &mut PlaneLayout
```

Nothing here is shared: no `Rc` and no `RefCell`, before or after.

### Calls

```
LayoutEngine::run(forest, surface, out)
├─ compare_last_run(forest, surface) -> LastRun            Same: return
├─ MeasureCache::begin_frame()                             Differs only
├─ per plane, one LayoutPass over cache.prev
│  ├─ LayoutPass::lay_out_root(root, surface) -> Rect      each root
│  │  ├─ measure(node, available) -> NodeMeasure
│  │  │  ├─ MeasureSnapshot::subtree(key) -> Option<CachedSubtree>
│  │  │  │  └─ measured_in(available), then restore(node, scratch, out)     a hit ends here
│  │  │  ├─ IntrinsicPass::query(node, query) -> &IntrinsicSizes
│  │  │  └─ drivers::measure(pass, node, mode, inner)
│  │  │     └─ PanelRun::measure(pass, inner)
│  │  │        └─ RunLayout::run_measure(children) ── Layout::measure(ctx)
│  │  │           └─ MeasuredChildren::measure ── LayoutPass::measure
│  │  └─ arrange(node, slot)
│  │     ├─ PlaneLayout::outside_input(tree, mode) -> Option<Size>
│  │     ├─ replay_arranged(node, base, rendered)                           a hit ends here
│  │     └─ drivers::arrange(pass, node, mode, inner)
│  │        └─ PanelRun::arrange ── Layout::place(ctx), then LayoutPass::arrange each child
│  ├─ LayoutPass::shape_container_text()                   each run of a panel
│  │  └─ TextSystem::measure(run, available_w) -> RunMeasure     not where its row has this width
│  ├─ MeasureSnapshot::capture_tree(tree, scratch, out)    Differs only, into cache.cur
│  └─ PlaneLayout::finish(measure)
└─ MeasureCache::end_frame()                               Differs only

Cascade ── PlaneLayout::outside_input(tree, mode)          no longer imports `drivers`
Cascade, encoder ── PlaneLayout::shaped(run)               no cursor

Widget::record_by(ui, chrome, viewport, layout, body)
├─ Recorder::push_placing(viewport, layout, []) -> PlacingId
└─ record as now, with that mode                           same plane, same pass
```

### Modules

```
layout/
  engine, pass, plane_layout, shaped_run, layout_scratch, panel_scratch, measure_cols, kept_pool, …
  intrinsic/  intrinsic_pass, intrinsic_query, intrinsic_sizes (with SLOT_COUNT and `slot`)
  cache/      mod, measure_snapshot, cached_subtree, subtree_key, node_arenas
  drivers/    mod, scroll/, panel_run/{mod, pass_children, intrinsic_children}     private
panels/       as now, with placed_child and grid/axis_work

engine → {pass, cache}
{pass ↔ drivers ↔ intrinsic_pass}          one recursion, kept whole
  → {cache, plane_layout, panel_scratch}
cache → {layout_scratch, plane_layout}
layout_scratch → {panel_scratch, measure_cols, kept_pool}
```

## Decisions

- **A pass borrows the parts it uses, not the engine.** The types then say that a run reads the
  last snapshot and does not write it, and that `last_roots` is `run`'s alone. Refused: a struct
  for the shared inputs, which is one more name for the same arguments.
- **A forgotten engine has no last run.** `forget` clears `last_roots` with the snapshots, so a
  font load compares as `Differs`. Refused: comparing node counts to notice an empty snapshot.
- **The pass skips no collapsed node but a root.** A panel leaves its collapsed children out, so
  only a root can be one. `lay_out_root` handles it, and `measure`, `arrange` and the content-size
  walk assert it. `replay_arranged` keeps its check, as it walks nodes and not children.
- **A widget takes its tracks or its layout in the call that records it.** SwiftUI's
  [`Layout`](https://developer.apple.com/documentation/swiftui/layout) and Flutter's
  [custom layout](https://api.flutter.dev/flutter/widgets/CustomMultiChildLayout-class.html) take
  the layout and the children together too. A grid over a material splits off its frame first, with
  `split_frame`. Refused, as each leaves the mistake to a panic at run time: a stamp of the pass in
  the widget, by which every widget grows from 128 bytes to 136, buttons and labels included; the
  widget's id in the stored row, by which storing it fixes the id.
- **An app's layouts stay on the tree, apart from the side tables.** A definition names its store
  by number. Two sets of stores filled in another order would number them otherwise, so if the
  stores were traded with the rows, an unchanged frame would never compare as one.
- **A text run has a number from its record on.** Refused: runs in the order they are shaped, which
  each reader must count along, and which cannot tell a run never shaped from no run.
- **No hash reads a run's number.** One text more would else change every text after it, and
  repaint them all. A shape's hash names each field it leaves out, so this one is named.
- **A snapshot fills itself.** Refused: the cache as the writer, which holds both snapshots, so a
  pass that reads the one keeps `run` from filling the other.
- **A panel measured afresh with no text drops its text rows**, as a leaf does. That is one map
  lookup for a panel that is measured, none for one restored, and none while no text is held.
- **`min_content` and `max_content` stay the public pair**, though the trait behind them has one
  method. A call reads better by them. Refused: a public `content_size` beside them, a second way.
- **A layout does not read its own widget's `gap` or `justify`.** They are the layout's own
  settings, as SwiftUI's
  [`HStackLayout`](https://developer.apple.com/documentation/swiftui/hstacklayout) takes its
  spacing, and an app's layout has fields for them. So the grid stays a mode, which hands it the
  gaps of its widget.
- **The four matches over `LayoutMode` stay**, and so do the type-erased store of an app's layouts
  and the copy of the snapshot. Each was weighed before, and nothing new speaks against it.
- **A batch that costs time is not kept for its looks.** The restructured paths are the hot ones:
  each batch is measured against the one before it, and an item that loses is dropped and noted in
  `PERF.md`.

## Plan

Bench cases are of `atomic/layout`, `integration/measure_cache` and `atomic/record`.

### 1. Three bugs

`layout/{engine,layout_scratch,pass}.rs`, `layout/cache/mod.rs`, palantir-tests
`internals/oracle.rs`, `ui/tests/`.

- [ ] `restore_after_cache_hit` (`layout_scratch.rs`) and `replay_arranged` (`pass.rs`) copy every
  column on every run. `cache_rebuild` becomes a local of `run`. Test: a pane over a wrap stack of
  40 px blocks keeps its `content_floor` of 40 as a size-capped popup moves.
- [ ] `assert_layout_matches_cold` compares `content_floors` too, for each node whose width a cold
  run asks for.
- [ ] `capture_container_text` skips a node in `nowhere`. Test: a text in the empty stack of
  `a_page_put_nowhere_is_gone_with_all_in_it`.
- [ ] `LayoutPass::measure` trims the text rows of a missed panel whose `container_text` bit is
  unset. Test:
  `a_widget_recording_fewer_runs_loses_the_rows_above_its_count` with a panel going from 1 run to 0.

### 2. The one call

`widget_core/widget/`, `scene/node/`, palantir-widgets, both showcases, palantir-tests. A public
change: it ends with `cargo surface` and a shot of both showcases' custom panels.

- [ ] `record_grid`, `record_by` and `record_by_list`; `grid_tracks`, `place_by` and `place_by_list`
  go. The callers are `Grid`, `Splitter`, the segment track, the scroll bars, the showcases'
  waterfall and gallery, and tests.
- [ ] `Grid::show` reads its response, then calls `record_grid`, as `Widget::show` does in its
  place.
- [ ] The segment track lends its tracks and its memory to one call, so it takes the tracks out of
  the memory for that call and puts them back, buffer kept.
- [ ] `Node::set_mode` accepts a `PendingGrid` or a `PendingPlacing` alone, as a widget gets its
  mode once. The test that refines a scroll by it goes.
- [ ] Test: a grid and a placed widget configured outside a layer and recorded in it lay out by
  their own tracks and layout, `x` of the second child 100 and not 7.
- [ ] The doc examples of `Widget::placed` and `KeptData`.

### 3. Moves and renames, no change in behavior

- [ ] `drivers/placing/` → `drivers/panel_run/`, `Placing` → `PanelRun`.
- [ ] `drivers/placing/placing_scratch.rs` → `layout/panel_scratch.rs`, `PlacingScratch` →
  `PanelScratch`, the scratch's field `placing` → `panels`.
- [ ] `primitives/layout/placed_child.rs` → `panels/placed_child.rs`.
- [ ] `SLOT_COUNT` and `LenReq::slot` → `intrinsic/intrinsic_sizes.rs`, whose array they index, the
  latter as a free fn of `axis` and `req`. Only `intrinsic/` reads them.

### 4. The snapshot

`layout/{engine,layout_scratch}.rs`, `layout/cache/`. Bench: `deep`, `broad`, `list`, cached,
resizing and forced miss.

- [ ] `LayoutRig` gets `cache_hit(id)`, `stable_from(id)` and `intrinsics(id)`, and the tests that
  read `scratch.measure` and `scratch.counters` move onto them, ahead of the change.
- [ ] `KeptPool` moves from `PanelScratch` onto `LayoutScratch`.
- [ ] `capture_tree` and, until batch 9, `capture_container_text` on `MeasureSnapshot`, with the
  bounds they work in; `CaptureTreeInput` goes.
- [ ] `CachedSubtree` as declared, in its own file; its `restore` takes the body of
  `restore_after_cache_hit` and stays out of line. `RestoreTarget`, `try_lookup` and
  `root_intrinsics` go.
- [ ] `SubtreeKey` in its own file, with `of` at its four sites; `RootRun` gets `available`;
  `SubtreeDesc` loses it.
- [ ] The reads by row move from `MeasureCache` to `MeasureSnapshot`; `restores` to
  `LayoutCounters`, where it keeps counting over runs.
- [ ] `LayoutEngine::forget`; `holds_nodes` and `forget_measures` go. **Every bench and test that
  calls `cache.forget_all()` moves to it.** With `holds_nodes` gone, an emptied cache under a kept
  last run reads as an unchanged frame, and the forced-miss benches would time a skipped layout.
  `forget_all` narrows to `pub(super)`, so no other crate can call it. Test: a run after
  `forget` restores nothing and lays out every node.

### 5. The passes

`layout/{engine,pass}.rs`, `layout/intrinsic/`, `layout/drivers/`, `cascade/engine.rs`. Bench: the
same, and `atomic/layout`.

- [ ] `IntrinsicPass` and `LayoutPass` as declared. `PlaneInput`, `IntrinsicRange`, `single`,
  `range` and the forwards `intrinsic`, `intrinsic_range` and `intrinsic_pass` go.
- [ ] `lay_out_root` and `shape_container_text` take the two loops of `run`, on one pass a plane.
- [ ] `measured(node)` in place of `placed`, `desired` and `floor`; the accessors only `run` called
  (`rect`, `is_nowhere`) go.
- [ ] The collapse checks of `measure`, `arrange` and `walk` become asserts. Test: a collapsed root
  has no size and stands where it stood before, for a hugging, a filling and a leaf one.
- [ ] `PlaneLayout::outside_input`, with its test; `drivers` becomes private to `layout`.

### 6. The panel run and its children

`layout/drivers/`, `panels/{run_layout,child_settings,placed_child,measured_children}.rs`,
`scene/node`. Bench: every `*_forced_miss`, and the stack a level takes.

- [ ] `Given` holds its layout by value; `drivers` makes a whole `PanelRun` for each mode, and
  `grid_layout` folds into `grid`.
- [ ] `Node::cols` gives a grid's `child_align` its stretch, so `PanelRun` has none. Each grid then
  has a row of 20 bytes in the panel table.
- [ ] `PlacedChild` holds a `ChildSettings`; `rigid_on` on it goes. `Tree::bounds` reads through
  `SettingsTables`, so one place says that no row means the defaults.
- [ ] `MeasureChild::content_size` in place of the pair. The measure pass still asks for both sizes
  of an axis where a layout asks for the most, as the least is asked for next.
- [ ] `run_measure`, `run_content_size` and `run_place` take one `(L::Work, L::Kept)` from the pool
  in place of two works.

### 7. The grid's axes

`panels/grid/`, `panels/{hug_item,fill_item,axis_share}`. Bench: `grid_forced_miss`, `grid`.

- [ ] `HugItem` and `FillItem` with `idx: usize`; `axis_share::solve` is generic no more.
- [ ] `GridAxis` with `axis` and `hugs`; `AxisWork` as declared, in its own file. `TrackShares`,
  the free fn `line`, `wants`, `gives_way` and `fill_cap` go. The sums then run in another order,
  so a width a measure holds from may differ in its last bit.
- [ ] `distribute` thaws its items first. Test: a second share of the same items at another line
  equals a first one.
- [ ] `grid_axis` becomes private to `grid`.

### 8. The side tables

`scene/tree/`, palantir-tests' `recording.rs` and `repainting.rs`. Bench: `atomic/record`.

- [ ] `SideTables` as declared; `RecordedCols` goes, and `RollupInputs` holds a `SideTables`.
  `Placings` keeps the layouts alone.
- [ ] `container_text` moves into `SubtreeRollups`; `RollupCheck` is then a `SubtreeRollups`.
- [ ] `RollupPass` with four borrows; `ChangedNodes` borrows `SideTables`.
- [ ] Test: with two types of layout first used in another order on alternate frames, an unchanged
  frame still compares as `RollupChange::Nothing`.

### 9. The text runs' numbers

`scene/tree/`, `shape/record/`, `layout/`, `cascade/paint_rect.rs`, palantir-render's
`encoder/plane_ctx.rs`. Bench: `atomic/record`, `text_shape/reuse_layer`, `list`, the cascade, the
encoder and `integration/frame`. No one has measured this shape. If it loses, it is dropped whole,
and batch 10 keeps the walks of `text_shape_input.rs`.

- [ ] `TextRunSite`, `Tree::text_runs`, `NodeRecord::{runs, own_runs}` and the number in
  `ShapeRecord::Text`, given by `Tree::push_shape`. `NodeRecord` grows from 72 bytes to 80, in
  columns that measure and arrange do not read. Test: a text recorded ahead of others leaves their
  hashes and paint rows as they were.
- [ ] `PlaneLayout::{runs, shaped}` in place of `text_shapes` and `text_spans`. The cascade and the
  encoder read by number; `TextRuns` and `ShapeItem::shaped` go. The tests that index by span take
  a node's runs through one helper.
- [ ] A cache hit copies the subtree's slice of `runs`. `capture_tree` runs once the panels' text is
  shaped; `capture_container_text`, `CachedContainerText`, `replay_container_text`, `text_spans` and
  `container_spans` go. `NodeRuns` then serves the kept words alone and loses its type parameter.
- [ ] `shape_container_text` loops over `Tree::text_runs` and shapes the run of a panel in
  `container_text`, outside `nowhere`, whose row is `None` or has another width bit for bit. The
  loop never walks a panel's children. Tests: the one of the second bug still holds, and a panel
  shown after its parent was hidden shapes its text.
- [ ] A missed node trims its text rows to `own_runs`, leaf and panel alike, in place of the bit
  batch 1 reads. A hidden panel then keeps its buffers.

### 10. The text run

`text/`, `scene/tree/`, both passes. Bench: `text_shape/reuse_layer`, `list/forced_miss`.

- [ ] `RecordedRun` from `Tree::recorded_run` to the text system; `TextShapeInput`, `RunBinding`,
  `ReuseRow` and `layout/text/` go.
- [ ] `TextSystem::content` answers a `RunContent` in place of `natural`; `measure` answers `size`.
  The wrap's say in a size leaves the passes.
- [ ] Tests: a leaf of several runs takes the largest of them, and `EllipsisMiddle` joins the table
  of wrap policies.

### 11. Tests and comments

- [ ] Three tests never reach the cache they name, as an unchanged frame keeps the last run whole.
  Each calls `forget_last_run` first and asserts its hit:
  `multi_shape_text_per_leaf_round_trips_through_measure_cache` and
  `encoded_buffer_stable_across_cache_hit_boundary` of palantir-tests, and
  `layout_output_survives_across_runs` of the scroll driver.
- [ ] The tests that only drive a `LayoutRig` (`hug_cols.rs`, `no_overlap.rs` of palantir-tests)
  move to core.
- [ ] The three "holds while it fits" tests, of the canvas, the stack and the wrap stack, share one
  helper.
- [ ] Stale comments: "layer" for a plane (`plane_layout.rs`, `pass.rs`), "ignored elsewhere" on
  `Node::grid` and its setter, which an app's layout reads too, `layout::drivers::scrollbars` in
  palantir-widgets' `cold_mount.rs`, and the lifecycle list of `LayoutScratch`, which its fields
  now show.
- [ ] The module docs of `layout` and `panels` take the lasting decisions above, and this file goes.
