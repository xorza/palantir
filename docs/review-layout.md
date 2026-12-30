# Who knows what in palantir's core

The passes and the crates are in the right order: no import in core points backwards, and no two
modules form a circle. What is left crosses by other ways. Core still knows the stock widgets by
their themes. One fact often has two half-owners, which are then handed down the stack together.
Two of these splits are bugs a person can meet.

This proposal gives each such fact one owner. Most long argument lists go with it, as a function
no longer has to be told what its own type can hold.

| | what is wrong | public API |
| --- | --- | --- |
| 1 | Core holds the look and the chords of the stock widgets | changes |
| 2 | The name of a layer decides who holds the focus (**bug**) | behavior of a bare layer |
| 3 | A `Leaf` takes children it cannot lay out (**bug**) | a new panic |
| 4 | A layout pass holds the whole engine | – |
| 5 | The measure snapshot is written by one type and read by another | – |
| 6 | Three systems spell what a subtree's layout stands on | – |
| 7 | What a pass recorded has no owner | – |
| 8 | The scopes open while recording are kept in three places | – |
| 9 | A text run is found by counting and described four times | – |
| 10 | A node's settings have three types, and its cell hangs off its bounds | – |

## Root causes

### 1. Core holds the look and the chords of the stock widgets

`Theme` in core has a field for each of 23 stock widgets and reads none of them. Core and the host
read five others: `text`, `focus_ring`, `window_bg`, `material_fallback` and `transition`. It is the
defect the panels had: core names what it should only carry.

A new stock widget therefore edits core. An app's widget cannot join the theme at all, so it gets no
blend on a scheme change, no check at load and no `scale_text`. Darkroom shows it: it keeps a theme
pair of its own beside palantir's. On a scheme change its canvas flips at once, while the buttons
and menus around it fade for 0.3 s.

```
before                                 after
palantir-core                          palantir-core
└─ Theme                               ├─ BaseTheme { the five }
   ├─ the five                         └─ ThemeSet
   └─ button, menu, tabs, … (23)          ├─ owns BaseTheme
                                          └─ owns one part of each type, of any crate
darkroom                               palantir-widgets
└─ Themes { light, dark }              └─ WidgetsTheme { button, menu, … }  a part
   picked by hand, never blended       darkroom
                                       └─ its canvas theme                  a part
```

Core blends, checks and scales parts without knowing what they are.

`KeyClass::Edit` is the same defect in small. Core lists the six chords the stock `TextEdit` binds,
and a test keeps the list in step with the widget's own. An app's code editor that binds Ctrl+D too
can only take every accelerator, the app's Ctrl+S among them. A scope should say which chords it
takes:

```rust
// before: core knows what a text field binds
widget.input_scope(KeyFilter::TEXT_FIELD)
// after: any widget says what it binds, and a plain filter still reads as before
widget.input_scope(KeyScope::new(KeyFilter::TEXT_FIELD).chords(&EditAction::CHORDS))
widget.input_scope(KeyFilter::SPACE | KeyFilter::ENTER)
```

### 2. The name of a layer decides who holds the focus

`Layer` is a paint rank, and an overlay's `Barrier` says what it takes from what lies under it. The
focus rules ignore the barrier and go by the layer's name: `Menu`, `Modal` and `Popup` trap Tab, and
`Modal` takes the focus.

So a popup that claims nothing, `click_outside(None)`, still traps Tab. With the focus on a button
in it, Tab goes round inside, and Escape does nothing. A throwaway test showed the focus go
`p2, p1, p2, p1, p2`, and stay on `p2` after Escape. A keyboard user cannot leave.

The scopes already know which overlay took the keys (`Scopes::blocking_root`), and that is the whole
rule:

```rust
// before: Cascade::tab_domain, a match on Layer::{Menu, Modal, Popup} over a second lookup
// after, in Scopes
fn tab_domain(&self, cascade: &Cascade) -> TabDomain {
    match self.blocking_root(cascade) {
        Some(root) => TabDomain::Root(root),
        None => TabDomain::Main,
    }
}
```

| The focus is in | Tab goes, today | Tab goes, after |
| --- | --- | --- |
| a popup that claims nothing | round the popup | to `Main`, as from no focus |
| the same, inside a dialog | round the popup | to the dialog |
| one of two popups that each claim | round that one | to the later one, which covers it |
| a menu, a dialog, a dropdown | round it | round it |

Which overlay takes the focus as it opens is the barrier's too: one whose own root is the barrier.
`Layer` is then a paint rank alone, and nothing past the record keeps the layer a root asked for.

A bare `ui.layer(Layer::Modal)` then neither traps Tab nor takes the focus, as it blocks nothing.
Its doc promises the trap today. An overlay that wants both uses `OverlayScope`, as every stock one
does.

### 3. A `Leaf` takes children it cannot lay out

`Leaf` is documented as "a widget with no children, or whose children take no part in its size and
get no place". The second half does not work. A child with text in a leaf panics in a debug build.
A release build has no such check: by reading, the child's text sizes the leaf, and the child then
paints another widget's text at the window's corner.

An app meets it through `Button::show_with`, whose body adds shapes to the button. Its doc says a
widget recorded there "is not laid out", where a `Text` in it panics today.

A child with no place is never seen, so the promise has no use. The record refuses the child
instead: `Tree::open_node` panics when the open node is a leaf, in every build and on the line that
records it. An overlay opened in the body stays fine, as it is a root of its own plane.

### 4. A layout pass holds the whole engine

`LayoutPass` and `IntrinsicPass` each borrow all of `LayoutEngine`. So the types let a walk write
the snapshot being captured or the last roots. Each question for a content size builds an
`IntrinsicPass` anew, and `PlaneInput` exists only to be handed over.

Between the pass and a panel stands `drivers`, from the time core knew several kinds of panel. It
has one kind left. Its three functions have one caller each, pass on what they got, and decide three
times whether a node is a leaf.

```
before                                      after
LayoutPass::measure(node, available)        LayoutPass::measure(node, available)
└ drivers::measure(pass, node, meta, room)  ├ viewport::room(pans, room)
  └ viewport::measure(pass, node, layout,   ├ PanelRun::measure(pass, room)
  │                   pans, room)           │  or measure_leaf(node, room)
  └ measure_inside(pass, node, layout, room)└ viewport::shown(pans, content)
    └ Placing::new(tree, node, layout)
      └ Placing::measure(pass, room)
```

A pass borrows the parts it uses. Measuring is asking for content sizes and writing the output, so
`LayoutPass` owns an `IntrinsicPass`. `drivers` goes, and the viewport's rule becomes arithmetic
with no pass in it.

The code that runs an app's layout stands on the wrong side, too: `scene::tree::stored_layouts`
takes scratch from the pool, builds the contexts and checks the answers. It uses nine modules of
`panels`, and of the scene only a `NodeId`. It moves to `panels`, and the tree keeps the
definitions.

### 5. The measure snapshot is written by one type and read by another

`MeasureCache::capture_tree` writes a frame's measure, and `LayoutScratch::restore_after_cache_hit`
reads it back. Five types carry columns between the two. A new column is spelled in about nine
places, and what a layout keeps for `place` is one: it lives among the stacks of `PlacingScratch`,
where the engine reaches in for it.

The snapshot does both. It can, once a pass borrows last frame's snapshot and the scratch apart (4).

"The last run stands" is kept twice as well. `forget_all` empties the snapshots and not
`last_roots`, and a compare of node counts repairs that. One `LayoutEngine::forget` clears both.

### 6. Three systems spell what a subtree's layout stands on

Three questions belong to layout, and others answer them or repeat them:

- **What did its layout read from outside?** The cascade calls into layout's drivers for it, and
  `Placing::place` works the same value out again. If the two ever differ, damage misses a change
  without a panic.
- **Under which offers does its measure hold?** The cascade copies layout's `OfferClass`, and damage
  copies it from the cascade, each with its own compare beside the first question's.
- **What is its measure keyed by?** The key holds all the node's flags, of which layout reads none.
  Turning `disabled`, `focusable` or `clip` measures the node and every ancestor again, for a
  change that moves no rect.

Layout answers the first two once, as one value a node, and its key holds what it reads:

```
before                                     after
cascade ─ drivers::outside_input           PlaneLayout::inside[node]: InsideStamp
        └ copies offer_classes               written once, by PlaneLayout::finish
damage  └ copies offer_class               cascade, damage ─ compare that one value
```

### 7. What a pass recorded has no owner

The rollups compare what this pass recorded with what the last did. Both are the same seven columns,
held as loose fields of `Tree` and again in `RollupInputs`. They are listed one by one in seven more
places. `RollupPass` borrows eleven things, `RecordedCols` exists to hand seven over, and
`ChildData` and `StoredLayouts` each have a method that clears one half, as the other is the
caller's.

```
before                                 after
Tree                                   Tree
├─ records, 3 tables, shape hashes,    ├─ owns Recorded   this pass's
│  layout defs, child rows             ├─ owns Recorded   the last pass's
└─ RollupInputs                        └─ SubtreeRollups
   └─ the same seven                   pre_record: swap the two, clear one
```

`RollupPass` then borrows three things: `Recorded`, the shapes and the rollups. This is no bundle of
arguments: `Recorded` owns its buffers for two passes, clears them whole and answers what changed.

### 8. The scopes open while recording are kept in three places

A record is inside one strictly nested stack of layers and nodes. It is kept as a stack of planes, a
stack of open nodes for each plane, and a pending root for each plane. So each method of `Forest`
finds its plane, then indexes two tables by it, and debug asserts hold the three together.

One `RecordStack` holds the layers and the open nodes, both in the order they opened. It stays off
`Tree`, so a later pass still cannot reach it.

### 9. A text run is found by counting and described four times

A shaped text has no name. The cascade and the encoder pair texts with shapes by a cursor, which
must also advance over each text they skip. Leaf runs are shaped at measure and container runs after
arrange, so the snapshot keeps two columns of spans and captures text twice.

On the way in, layout takes a run apart into a slot, a request and a `RunBinding`, which
`TextSystem` puts together again as a `ReuseRow`. Layout also applies half of the wrap rule itself,
and an error message exists for the two halves having drifted apart.

The record numbers its runs, as already decided for the earlier plan. `PlaneLayout::runs[run]` is
the shaped text, or `None` for one never shaped. A subtree's runs are one slice, as they are
numbered in record order. One `RecordedRun` goes to the text system, which answers finished sizes.

### 10. A node's settings have three types, and its cell hangs off its bounds

`ChildSettings`, `OwnSize` and `PlacedChild` each hold the same two references to a node's settings.
One type holds the pair, and the other two hold it.

What a panel gave a child, a grid cell say, is an index inside the row of the child's size bounds.
So each cell takes a 24-byte row of default bounds to carry four bytes, and a layout primitive names
a type of `panels`. The index goes beside the three others in `ExtrasIdx`.

## Target

### Data structures

Layout:

```rust
// layout/intrinsic/intrinsic_pass.rs: asks for content sizes
pub(crate) struct IntrinsicPass<'a> {
    tree: &'a Tree,
    interned_text: InternedText<'a>,
    last: &'a MeasureSnapshot,      // last frame's, read-only
    scratch: &'a mut LayoutScratch,
    text: &'a mut TextSystem,
}

// layout/pass.rs: asks, and writes one plane's output
pub(crate) struct LayoutPass<'a> {
    intrinsics: IntrinsicPass<'a>,
    out: &'a mut PlaneLayout,
    origin: Vec2,
}
impl LayoutPass<'_> {
    pub(super) fn lay_out_root(&mut self, root: &RootSlot, surface: Rect) -> Rect;
    pub(super) fn shape_container_text(&mut self);
}

// layout/panel_run/mod.rs, from drivers/placing: one panel's run over its children
pub(super) struct PanelRun<'t> { node: NodeId, pans: ScrollAxes, run: LayoutRun<'t> }
impl<'t> PanelRun<'t> {
    fn new(tree: &'t Tree, node: NodeId) -> Option<Self>;           // None for a leaf
    fn measure(&self, pass: &mut LayoutPass<'_>, room: Size) -> ContentMeasure;
    fn intrinsic(&self, pass: &mut IntrinsicPass<'_>, query: IntrinsicQuery,
                 content: &mut IntrinsicSizes);
    fn arrange(&self, pass: &mut LayoutPass<'_>, inner: Size);
}

// layout/viewport.rs: the rule of a node that pans, as arithmetic
pub(super) fn room(pans: ScrollAxes, inner: Size) -> Size;
pub(super) fn shown(pans: ScrollAxes, content: ContentMeasure) -> ContentMeasure;
pub(super) fn inside(pans: ScrollAxes, shown: Size, content: Size) -> Size;

// layout/layout_scratch.rs: `kept` moves here from PlacingScratch, which keeps the stacks
pub struct LayoutScratch { /* … */ kept: KeptPool, placing: PlacingScratch }

// layout/cache/measure_snapshot.rs: writes itself, finds a subtree, puts it back
pub(super) struct SubtreeKey { widget_id: WidgetId, subtree_hash: ContentHash }   // no offer
impl SubtreeKey { fn of(tree: &Tree, node: NodeId) -> Self; }
impl MeasureSnapshot {
    fn capture_tree(&mut self, tree: &Tree, scratch: &LayoutScratch, out: &PlaneLayout);
    fn subtree(&self, key: SubtreeKey) -> Option<CachedSubtree<'_>>;
}
pub(super) struct CachedSubtree<'a> { snapshot: &'a MeasureSnapshot, desc: &'a SubtreeDesc }
impl CachedSubtree<'_> {
    fn intrinsics(&self) -> &IntrinsicSizes;
    fn measured_in(&self, available: Size) -> Option<NodeMeasure>;
    fn restore(&self, at: NodeId, scratch: &mut LayoutScratch, out: &mut PlaneLayout);
}

// layout/engine.rs: the last run stands only under the same offer, so a root keeps its own
struct RootRun { key: SubtreeKey, available: Size, plane: Plane, slot: Rect }
impl LayoutEngine { pub fn forget(&mut self); }   // the snapshots and the last roots

// layout/inside_stamp.rs: what the inside of a node stands on past its own rect:
// its offer's class, folded with what its layout read outside, where it reads any
pub(crate) struct InsideStamp(u64);
pub struct PlaneLayout {
    pub(crate) inside: Vec<InsideStamp>,          // for `offer_classes`
    pub runs: Vec<Option<ShapedText>>,            // by run, for `text_shapes` and `text_spans`
    /* … */
}

// panels/layout_store.rs, from scene/tree/stored_layouts.rs, unchanged:
// LayoutsOf, ListedLayout, EntryOf, RunMemory, LayoutStore
```

Record:

```rust
// scene/tree/recorded.rs: what one pass recorded and the rollups read
#[derive(Default)]
pub struct Recorded {
    pub nodes: NodeRecords,
    pub bounds: Vec<BoundsExtras>,
    pub transforms: Vec<TranslateScale>,
    pub chrome: Vec<ChromeRow>,
    pub(crate) shape_hashes: Vec<ContentHash>,
    pub(crate) layout_defs: Vec<LayoutDef>,
    pub(crate) child_data: ChildData,             // rows and bytes
    rolled: bool,                                 // the rollups were made from these columns
}
impl Recorded {
    fn clear(&mut self);                          // destructured: a new column must be cleared
    fn change_from(&self, last: &Self) -> RollupChange;
    fn changed_nodes<'a>(&'a self, last: &'a Self) -> ChangedNodes<'a>;
}
pub struct Tree {
    pub cur: Recorded,
    last: Recorded,
    pub shapes: Vec<ShapeRecord>,
    pub(crate) run_shapes: Vec<u32>,              // the shape of each run, ascending
    pub(crate) layouts: TypeSlots<dyn LayoutStore>,
    pub rollups: SubtreeRollups,                  // takes `container_text` in
    /* focus_ring, roots, paint_animations, backdrops, fingerprint */
}
struct RollupPass<'a> {
    cur: &'a Recorded, shapes: &'a [ShapeRecord], rollups: &'a mut SubtreeRollups,
}

// scene/record_stack.rs, owned by Forest
pub(crate) struct RecordStack { layers: Vec<OpenLayer>, frames: Vec<OpenFrame> }
struct OpenLayer { plane: Plane, root: PendingRoot, first_frame: usize }
impl RecordStack {
    fn plane(&self) -> Plane;                     // Main with no layer open
    fn parent(&self) -> Option<&OpenFrame>;       // None at a layer's own root
    fn inherited(&self) -> Inherited;
}

// the open node's last shape is the one just added: `AddedShape` borrows the recorder
impl Forest {
    fn add_draw(&mut self, draw: Draw<'_>, resolve: Resolve<'_>) -> bool;   // whether it paints
    fn animate_last(&mut self, animation: PaintAnimation);                  // `AddedSlot` goes
}

// primitives/layout/node_settings.rs, for ChildSettings
pub(crate) struct NodeSettings<'a> { core: &'a LayoutCore, bounds: &'a BoundsExtras }
pub struct OwnSize<'a>(NodeSettings<'a>);         // its public methods stay
pub(crate) struct PlacedChild<'a> { settings: NodeSettings<'a>, measured: Measured, rigid: BVec2 }
pub struct ExtrasIdx { bounds, transform, chrome, child_data: Option<NonMaxU32> }
```

Text:

```rust
// text/recorded_run.rs, for TextShapeInput, RunBinding and ReuseRow
pub struct RecordedRun<'a> {
    slot: TextRunSlot, request: TextShapeRequest<'a>, wrap: TextWrap, halign: HAlign,
}
impl TextSystem {
    fn content(&mut self, run: &RecordedRun<'_>) -> RunContent;         // { min, max }
    fn measure(&mut self, run: &RecordedRun<'_>, available_w: Option<f32>) -> RunMeasure;
}
pub struct RunMeasure { shaped: ShapedText, size: Size, stable_from_w: f32 }
```

Focus and keys:

```rust
// primitives/input/claim.rs: what an overlay takes from the planes below it
pub(crate) enum Claim {
    None,           // Barrier::None, or a bare layer
    Keys,           // Barrier::Surface
    KeysAndFocus,   // Barrier::Root: the focus too, as it becomes the topmost such
}
// primitives/input/key_scope.rs: the keys a widget takes while the focus is in it
pub struct KeyScope { filter: KeyFilter, chords: &'static [Shortcut] }
impl KeyScope {
    pub const fn new(filter: KeyFilter) -> Self;
    pub const fn chords(self, chords: &'static [Shortcut]) -> Self;
}
impl From<KeyFilter> for KeyScope {}
trait Configure { fn input_scope(self, takes: impl Into<KeyScope>) -> Self; }   // for KeyFilter

pub(crate) struct ScopeRow { plane: Plane, id: WidgetId, keys: KeyScope, claim: Claim }
impl ScopeRow {
    fn takes(&self, press: KeyPress) -> bool;     // by its class, or an accelerator by the chords
}
pub struct RootRow { pub plane: Plane, pub id: WidgetId }      // `layer` goes, from RootSlot too
impl Scopes {
    fn tab_domain(&self, cascade: &Cascade) -> TabDomain;      // as keys were routed
}
impl Cascade {
    fn focus_root(&self) -> Option<WidgetId>;                  // of this frame, for `modal_root`
}
// KeyClass::Edit, KeyFilter::EDIT and EDIT_CHORDS go: such a chord is an accelerator as any other
```

Theme, only what crosses between the crates; the inside is designed as its batch starts:

```rust
// palantir-core/theme
pub struct BaseTheme { text, focus_ring, window_bg, material_fallback, transition }
pub trait ThemePart: Clone + Debug + PartialEq + Lerp + ThemeSlots + 'static {
    fn stock(scheme: ColorScheme) -> Self;        // stands in where a set holds no such part
}
pub struct ThemeSet { base: BaseTheme, parts: Vec<Rc<dyn ErasedPart>> }   // one of each type
impl ThemeSet {
    pub fn new(base: BaseTheme) -> Self;
    pub fn with<T: ThemePart>(self, part: T) -> Self;
}
impl Assets {
    pub fn load_theme(&mut self, theme: impl Into<ThemeSet>)
        -> Result<LoadedTheme, ThemeEffectError>;
}
impl Window { pub fn theme(&self) -> &BaseTheme; }
impl Recorder { pub fn theme_part<T: ThemePart>(&mut self) -> Rc<T>; }

// palantir-widgets/theme; each slot's type is in its widget's folder
pub struct WidgetsTheme { pub button: ButtonTheme, /* …, */ pub panel_clip: ClipMode }  // a part
pub struct Theme { pub base: BaseTheme, pub widgets: WidgetsTheme }       // what a file holds
impl From<Theme> for ThemeSet {}
```

`ThemeSlots` is today's `ThemeWalk`, public with its derive. `Rc<dyn ErasedPart>` stays shared: a
widget holds its part across the `&mut Recorder` it records with, as it holds an `Rc<Theme>` today.

### Ownership graph

```
Forest
├─ owns RecordStack ─ owns Vec<OpenLayer>, Vec<OpenFrame>
├─ owns SeenIds ─ owns the collisions it found
├─ owns RecordStore
└─ owns PerPlane<Tree>
   └─ Tree
      ├─ owns Recorded cur ─ handle LayoutDef → layouts, ExtrasIdx → its tables and child_data
      ├─ owns Recorded last
      ├─ owns shapes, run_shapes ─ handle run → shape
      ├─ owns TypeSlots<dyn LayoutStore>
      └─ owns SubtreeRollups

LayoutEngine
├─ owns LayoutScratch ─ owns MeasureCols, KeptPool, PlacingScratch (stacks alone)
├─ owns TextSystem
├─ owns MeasureCache ─ owns MeasureSnapshot prev, cur
└─ owns last_roots

LayoutPass, one a plane
├─ owns IntrinsicPass
│  ├─ borrows Tree, InternedText
│  ├─ borrows MeasureCache::prev
│  └─ borrows mut LayoutScratch, TextSystem
└─ borrows mut PlaneLayout
     MeasureCache::cur and last_roots stay with LayoutEngine::run

Window
└─ owns a ThemeSet for each scheme, and the blend of the two while it moves
   └─ shares Rc<part> with the widget that records
```

### Call graph

```
LayoutEngine::run(&mut self, &Forest, surface, &mut FrameLayout)
├─ compare_last_run(&Forest, surface) -> LastRun
└─ per plane: LayoutPass::new(last, scratch, text, tree, interned, out)
   ├─ per root: lay_out_root(&RootSlot, surface) -> Rect
   │  ├─ measure(node, available) -> NodeMeasure
   │  │  ├─ last.subtree(SubtreeKey::of(tree, node)) -> Option<CachedSubtree>
   │  │  │  └─ measured_in(available), then restore(node, scratch, out)
   │  │  ├─ intrinsics.query(node, IntrinsicQuery) -> &IntrinsicSizes
   │  │  │  └─ PanelRun::intrinsic(..) | TextSystem::content(&RecordedRun) -> RunContent
   │  │  └─ PanelRun::measure(pass, room) -> ContentMeasure
   │  │     │  └─ dyn LayoutStore::measure(..) -> Measured          [panels]
   │  │     └─ or TextSystem::measure(&RecordedRun, width) -> RunMeasure
   │  └─ arrange(node, slot)
   │     └─ PanelRun::arrange(pass, inner)
   │        └─ dyn LayoutStore::place(..)                           [panels]
   ├─ shape_container_text()
   ├─ cache.cur.capture_tree(tree, scratch, out)      after the last text, so once
   └─ out.finish(&scratch.measure, tree)              writes `inside`

Widget::record(ui, chrome, layout, body)
├─ WidgetLayout::store(forest) -> NodeLayout          checks the viewport and the parent
├─ Forest::open_node(resolved, &Node, NodeLayout, NodeChrome)
│  ├─ Tree::open_node(parent: Option<&OpenFrame>, NodeCols, NodeChrome, &mut RecordStore)
│  └─ SeenIds::record_endpoint(resolved, Endpoint)
├─ body
└─ Forest::close_node()

Input::traversal(KeyPress) ─ Scopes::tab_domain(&Cascade) -> TabDomain
Focus::reconcile ─ Cascade::focus_root() -> Option<WidgetId>      the new frame's: the scopes
                                                                   still hold the last one's
```

### Module layout

```
layout/     engine, pass, viewport, inside_stamp, intrinsic/, panel_run/, cache/, …
            drivers/, plane_input.rs, intrinsic/intrinsic_range.rs, text/ go
panels/     + layout_store.rs
scene/      + record_stack.rs, tree/recorded.rs
            tree/recording_scratch.rs, tree/rollup_inputs.rs go
text/       + recorded_run.rs
theme/      BaseTheme, ThemeSet, ThemePart, ThemeSlots; palette, metrics, look/, text styles
palantir-widgets/
  widgets/button/   mod.rs, button_theme.rs (its slots and recipe), tests.rs; so each widget
  theme/            WidgetsTheme, Theme, what several recipes share, the tests that sweep every slot
```

The order of the modules stays as it is, and so does its test.

## Decisions

- **The theme opens to parts.** `AGENTS.md` keeps `theme` in core "as `masonry_core` holds the app,
  the passes and the widget base". Masonry's core holds no theme: it has
  [`DefaultProperties`](https://raw.githubusercontent.com/linebender/xilem/main/masonry_core/src/core/default_properties.rs),
  a map by widget type, and the look of its buttons is in
  [`masonry`](https://raw.githubusercontent.com/linebender/xilem/main/masonry/src/theme.rs). iced
  keeps each widget's style in [the widgets'
  crate](https://raw.githubusercontent.com/iced-rs/iced/master/widget/src/button.rs). Flutter's
  [`ThemeExtension`](https://api.flutter.dev/flutter/material/ThemeExtension-class.html) lets an app
  add a part with a `lerp` of its own. Refused: a list for apps beside today's `Theme`, which mends
  Darkroom's flip and leaves two routes and a core that names every widget.
- **The stock widgets have one part, not 23.** A widget pays one lookup, and a slot left out of the
  recipe still does not compile.
- **A widget's theme lives in the widget's folder**, as `button/button_theme.rs`, as iced keeps a
  button's style beside the button. The two change together, and an app's own widget is laid out the
  same way. A theme that several widgets wear goes to the one it is named for: `ToggleTheme` to
  `toggle_row`, `SegmentedTheme` and `RadioTheme` to `radio_group`, `MenuItemTheme` to `menu`.
  Refused: `theme.rs` in each folder, two dozen files of one name, where a file is named after its
  type; a folder of all the themes, which only copies core's.
- **What a stock recipe needs of core is public, or moves with it.** The recipes call five private
  helpers today. `Metrics::row_padding`, `Palette::accent_wash` and the codec of a duration serve
  recipes alone and move. `FloatMaterial::try_dress`, with the check of the float it needs, becomes
  public, as an app's part frosts a surface the same way. So the stock part stands on what an app's
  does.
- **A scope says its chords, in one value with its classes.** Flutter's
  [`Shortcuts`](https://api.flutter.dev/flutter/widgets/Shortcuts-class.html) "owns the map of
  shortcuts", and GTK's
  [`ShortcutController`](https://docs.gtk.org/gtk4/class.ShortcutController.html) holds a widget's
  own list. Refused: an enum of the edit chords in core, which still leaves it one widget's key map;
  a second setter for the chords, by which a widget with no scope sets some that nothing reads.
- **The overlay that takes the keys holds Tab.** A modal dialog keeps Tab inside
  ([APG](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)), and a popover is
  ["always non-modal"](https://developer.mozilla.org/en-US/docs/Web/API/Popover_API). The APG lets a
  non-modal dialog hold its Tab sequence too, but then a key must lead out, and palantir has none:
  Escape is not such an overlay's, and
  [WCAG 2.1.2](https://www.w3.org/WAI/WCAG22/Understanding/no-keyboard-trap.html) forbids a focus
  that keys cannot move. Refused: a `TabOrder` view in `input` that borrows the cascade, for a rule
  of one line.
- **A dialog takes the focus as it becomes the topmost, not as it opens.** Two dialogs opened in one
  frame need it: as the upper one closes, the focus would go back to the page under the lower.
- **A leaf refuses children**, as an HTML [void
  element](https://developer.mozilla.org/en-US/docs/Glossary/Void_element) "cannot have any child
  nodes". Refused: putting them nowhere, by which a child vanishes with nothing said; a scope type
  for a leaf's body, which rules children out at compile time and copies every drawing call of
  `Recorder` onto a second type.
- **The shapes stay out of `Recorded`, and the stores of the layouts too.** A shape record is 144
  bytes, and only its hash is compared, so a second buffer of them would be paid for and not read.
  Swapped stores would be numbered in another order.
- **Runs are found by a search of `run_shapes`, not by a column a node.** A cache hit needs one
  search, and `NodeRecord` stays at its pinned size.
- **`MeasureChild` stays a trait object**, as `docs/PERF.md` records a generic child list as
  slower.
- **A node's paint rows stay numbered at record and rebuilt by the cascade.** The two agree by a
  debug assert at every node. Refused: one iterator for both, as the cascade takes the chrome in
  another space than the shapes, and its loop runs for every node.

## Plan

Each batch leaves the gate green. One marked *bench* is measured before and after with the cases it
names, and an item that costs time there is dropped.

**Batch 1: the two bugs.** `input/`, `cascade/`, `scene/`, `widget_core/`
- [ ] `autofocus` is a field of `Node`, not a bit of a column no node of the tree sets. It frees the
  bit that `Claim` takes.
- [ ] A test first: a popup with `click_outside(None)` and the focus on its button, where Tab
  reaches `Main`. Then one for each other row of the table in section 2.
- [ ] `Claim` for `blocks_below`, two bits of the flags. The flag word of `hash_cascade_static`
  grows from 24 bits to 25, of which it has five to spare.
- [ ] `Scopes::tab_domain` and `Cascade::focus_root` for `Cascade::tab_domain` and `modal_root`.
- [ ] `layer` goes from `RootRow`, `RootSlot` and `PendingRoot`, and from the cascade's key;
  `overlay_root_of` compares the plane.
- [ ] The docs of `Recording::layer` and `input/AGENTS.md` say that the claim decides. The tests in
  `tab.rs` that raise a bare layer for its trap claim it instead.
- [ ] `Tree::open_node` refuses a child of a `Leaf`. Tests: a child of a leaf, and one of
  `Button::show_with`, panic; an overlay opened in a leaf's body records. The docs of `Leaf`,
  `NodeLayout::Leaf` and `Button::show_with` say so.
- [ ] Delete the two entries of `docs/ISSUES.md`.

**Batch 2: levels that hold nothing.** `layout/`, `scene/`
- [ ] `IntrinsicRange` and its three methods go: the one reader takes `max` by `query`.
- [ ] `Placing::place` reads `pass.measured(child)`, not a whole `PlacedChild` with a lookup of its
  bounds.
- [ ] The parent of a layout beside a viewport is checked in `Forest::push_layout`, with the two
  other rules; `LayoutDef::check_parent` and its lookup for each stored layout go.
- [ ] `Forest::animate_last` for `AddedSlot`.
- [ ] `SeenIds` keeps the collisions it finds; the closure of `record_endpoint` goes.
- [ ] `LayoutEngine::forget`; `holds_nodes` goes, as with no last roots `compare_last_run` answers
  `Differs` for any forest that has a root. Every bench and test that calls
  `cache.forget_all()` moves in the same change, else the forced-miss benches time a kept run.
- [ ] The tests in `multi_run.rs:79`, `viewport.rs:69` and `frames.rs:273` forget the last run, so
  they reach the cache they name.

**Batch 3: moves alone.** No change of behavior.
- [ ] `layout/drivers/placing/` → `layout/panel_run/`, `Placing` → `PanelRun`.
- [ ] `LayoutsOf`, `ListedLayout`, `EntryOf`, `RunMemory` and `LayoutStore` →
  `panels/layout_store.rs`.

**Batch 4: the passes.** `layout/`, `cascade/`, `damage/`. *Bench: `deep/forced_miss`,
`deep/resizing`, `integration/measure_cache`.*
- [ ] `IntrinsicPass` and `LayoutPass` over what they use; `PlaneInput` goes.
- [ ] `drivers` goes, `viewport` is arithmetic. A level of nesting must cost no more stack.
- [ ] `InsideStamp`, written by `finish`; `outside_input` and `CascadeInputHash`'s `outside` go.
- [ ] The measure key holds no flags, which go into the paint half. The test in `node_hash.rs` that
  asserts the opposite flips, and a new one shows that `disabled` on a leaf keeps its ancestors'
  measure.

**Batch 5: the snapshot.** `layout/cache/`, after batch 4. *Bench: `integration/measure_cache`.*
- [ ] `kept` to `LayoutScratch`.
- [ ] `MeasureSnapshot` captures and restores; `CaptureTreeInput`, `RestoreTarget` and
  `restore_after_cache_hit` go.
- [ ] `SubtreeKey` loses the offer, which a lookup reads apart and `RootRun` holds, still compared
  bit for bit. One `SubtreeKey::of` for each place that pairs the id and the hash.

**Batch 6: the record.** `scene/`. *Bench: `atomic/record`.*
- [ ] `RecordStack` for `plane_stack`, `RecordingScratch` and the pending roots.
- [ ] `Recorded` twice in `Tree`; `RollupInputs`, `RecordedCols`, `RollupCheck` and the half-clears
  go. The rename of `tree.records` at its readers is a commit of its own.

**Batch 7: a node's settings.** `primitives/layout/`, `panels/`. *Bench: `atomic/record`, a grid.*
- [ ] `NodeSettings` in `OwnSize` and `PlacedChild`.
- [ ] `child_data` from `BoundsExtras` to `ExtrasIdx`.

**Batch 8: text runs.** `text/`, `layout/`, `cascade/`, and the encoder. After batches 5 and 6.
*Bench: `atomic/record`, `integration/measure_cache`, `text_shape/reuse_layer`.*
- [ ] `RecordedRun`, and `TextSystem` answers finished sizes.
- [ ] Runs numbered at record; `TextRuns`, both columns of spans and the second capture go.

**Batch 9: chords.** *Public API.*
- [ ] `KeyScope`, and `ScopeRow::takes` a press. The grants of `Scopes` ask by the press, where one
  is at hand, and by its class for committed text, which has none.
- [ ] The chords stand in a column of the tree that only a node with chords has a row in, and enter
  the static hash: a pass routes keys by the last scopes while that hash holds.
- [ ] `KeyClass::Edit` goes, and the test that keeps the two lists in step. Tests: a field takes its
  six chords and leaves Ctrl+Shift+A to the app; an app's widget takes Ctrl+D and leaves Ctrl+S.
- [ ] `input/AGENTS.md`: the entry on a field's chords names no count and says who lists them.

**Batch 10: the theme.** *Public API; a project of its own. Bench: `integration/frame/cpu`, its
`theming` cases among them.*
- [ ] Design the inside first: the blend of parts in place, the form of the file, the derive of
  `ThemeSlots`, and the move of the recipes with their contrast tests and private helpers.
- [ ] Move each widget's slots to the widget's folder in `palantir-widgets`, by itself.
- [ ] The recipe of `PopupTheme` reads an ink off `MenuItemTheme`, while a menu is a popup. That ink
  moves to what the recipes share, so the two folders form no circle.
- [ ] `ThemeSet` and its parts. A stock scheme change shows the same frames as before.
- [ ] Darkroom's canvas theme as a part, so the whole window fades as one.
- [ ] `AGENTS.md`, "Four crates and a facade": core keeps the base theme and carries the parts.
