# Panels on one API: an app's own, sized from their children, and palantir's

`Widget::placed` lets an app put children where it likes, in a box whose size comes from elsewhere.
This adds the other half: the app measures its children and answers the size. The two halves become
one trait, `Layout`, and palantir's own stacks, wrap stacks, layers and canvas move onto it, so what
they can do an app can. Facts and sources: `docs/research/2026-12-29-custom-panels.md`. Every name
here is a proposal: the public API waits for a go-ahead.

## Today

- **The children add nothing.** `Placing::measure` measures each at the widget's whole inner offer
  and answers `ContentMeasure::ZERO`: a placed widget that hugs is its padding.
- **The fn does not see what a child measured to.** `PlacedChildren` holds the widget's size, a
  viewport's content and the rects to fill.
- **A child cannot be offered less than the whole.** Text shapes in the width its leaf is offered,
  so text placed in a third of the width is still broken for all of it.
- **Both intrinsic sizes are zero**, so a `Hug` grid column gives such a widget no width.
- **The settings of a child do nothing**: its `Sizing`, its alignment, its maximum, its position and
  its cell are read by core's drivers alone.
- **A collapsed child gets a rect** to fill as any other, where every driver passes over it.

So a waterfall of cards, a dock, overlapping avatars or a box of a fixed ratio needs sizes known
before layout, or a `tracked_size` and a second record pass. And an `hstack` with one rule changed
cannot be written at all: the drivers reach into the layout pass, where no app gets.

## Target

```rust
/// How a `Widget::placed` sizes itself and puts its children.
pub trait Layout: Pod {
    /// What the methods work in, as a list of columns; `()` for nothing. It comes as an earlier run
    /// left it, so a run clears what it uses.
    type Work: Default + 'static;
    /// The size the children take, less the widget's padding. Nothing, unless written.
    fn measure(&self, work: &mut Self::Work, children: &mut MeasuredChildren<'_>) -> Measured {
        Measured::ZERO
    }
    /// Fills `children.rects`, once the size is known.
    fn place(&self, work: &mut Self::Work, children: &mut PlacedChildren<'_>);
}

/// A size, and the least of it that holds the content: what a child answers, and what a panel does.
pub struct Measured { pub size: Size, pub floor: Size }
impl From<Size> for Measured { /* gives way to nothing: the floor is the size */ }

/// The room a child gets along one axis.
pub enum Room {
    Exact(f32),
    /// All the panel has there, less this much.
    AllBut(f32),
}
impl Room { pub const ALL: Self = Self::AllBut(0.0); }
impl From<f32> for Room { /* Exact */ }

pub struct MeasuredChildren<'a> { /* private */ }
impl MeasuredChildren<'_> {
    pub fn count(&self) -> usize;
    pub fn child(&self, idx: usize) -> LayoutChild;
    /// The least child `idx` takes along `axis` without breaking: its longest word.
    pub fn min_content(&mut self, idx: usize, axis: Axis) -> f32;
    /// What it takes along `axis` with no bound: its text on one line.
    pub fn max_content(&mut self, idx: usize, axis: Axis) -> f32;
    /// Whether `need` fits in the room there is along `axis`.
    pub fn fits(&mut self, axis: Axis, need: f32) -> bool;
    /// The room there is along `axis`, infinite where nothing bounds it. Prefer `Room::AllBut` and
    /// `fits`: a panel that read it is measured again at each step of a resize.
    pub fn offer(&mut self, axis: Axis) -> f32;
    /// Measures child `idx`, once, in the room `w` by `h`, margin included.
    pub fn measure(&mut self, idx: usize, w: impl Into<Room>, h: impl Into<Room>) -> Measured;
}

pub struct PlacedChildren<'a> {
    pub size: Size,
    pub content: Option<Size>,
    pub measured: &'a [Measured],
    pub rects: &'a mut [Rect],
    /* private */
}
impl PlacedChildren<'_> {
    pub fn child(&self, idx: usize) -> LayoutChild;
    /// Where child `idx` stands in `slot` by its own size, bounds and alignment.
    pub fn fit(&self, idx: usize, slot: Rect) -> Rect;
}

/// What a child was set to, for its panel to read.
pub struct LayoutChild {
    pub size: SizeSpec,
    pub max_size: Size,
    pub margin: Spacing,
    pub align: Align,
    pub pos: Vec2,
    pub grid_cell: GridCell,
}

impl Widget {
    pub fn place_by<L: Layout>(&mut self, ui: &mut Recorder, viewport: Option<WidgetId>, layout: L);
}
```

`Layout`, `Measured`, `Room`, `MeasuredChildren` and `LayoutChild` come, the alias `Place` goes.
`Widget::placed`, `hstack` and the other constructors stay as they are.

### A waterfall, whole

```rust
/// Equal columns; each child goes under the column that ends first.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Waterfall { columns: u32, gap: f32 }

impl Waterfall {
    fn gaps(&self) -> f32 { self.gap * (self.columns - 1) as f32 }
    fn column(&self, width: f32) -> f32 { (width - self.gaps()) / self.columns as f32 }
    /// Takes `height` in the column that ends first: which one, and where it starts there.
    fn take(&self, ends: &mut [f32], height: f32) -> (usize, f32) {
        let mut at = 0;
        for idx in 1..ends.len() {
            if ends[idx] < ends[at] { at = idx; }
        }
        let y = ends[at];
        ends[at] += height + self.gap;
        (at, y)
    }
}

impl Layout for Waterfall {
    /// Where each column ends.
    type Work = Vec<f32>;

    fn measure(&self, ends: &mut Vec<f32>, children: &mut MeasuredChildren<'_>) -> Measured {
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
        let column = self.column(children.offer(Axis::X));
        let (mut widest, mut bottom) = (0.0_f32, 0.0_f32);
        for idx in 0..children.count() {
            let child = children.measure(idx, column, f32::INFINITY).size;
            let (_, y) = self.take(ends, child.h);
            widest = widest.max(child.w);
            bottom = bottom.max(y + child.h);
        }
        Size::new(widest * self.columns as f32 + self.gaps(), bottom).into()
    }

    fn place(&self, ends: &mut Vec<f32>, children: &mut PlacedChildren<'_>) {
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
        let column = self.column(children.size.w);
        for idx in 0..children.rects.len() {
            let height = children.measured[idx].size.h;
            let (at, y) = self.take(ends, height);
            let slot = Rect::new(at as f32 * (column + self.gap), y, column, height);
            children.rects[idx] = children.fit(idx, slot);
        }
    }
}

let mut cards = Widget::placed().id(id).size(SizeSpec::FILL_W);
cards.place_by(ui, None, Waterfall { columns: 3, gap: 12.0 });
cards.record(ui, None, |ui| /* the cards */);
```

It names no unbounded width and no minimum. Offered no bound, its columns are as wide as the widest
card; offered nothing, each card answers its longest word, and the waterfall's minimum is three of
the longest.

### `zstack`, as core will have it

```rust
impl Layout for Layers {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let child = children.measure(idx, Room::ALL, Room::ALL);
            all.size = all.size.max(child.size);
            all.floor = all.floor.max(child.floor);
        }
        all
    }

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let slot = Rect { min: Vec2::ZERO, size: children.size };
        for idx in 0..children.rects.len() {
            children.rects[idx] = children.fit(idx, slot);
        }
    }
}
```

### What each of palantir's panels takes

| Panel | What it takes of the API |
| --- | --- |
| `hstack`, `vstack` | a child's fill weight, maximum and margin; its content sizes, to share a width before the measure; its floor, to share a height after; `fits`, for a row nothing squeezes; work lists for the shares |
| `wrap_hstack`, `wrap_vstack` | `fits`, for a single line; a work list of sizes, as the longest child sets what lines break at |
| `zstack` | `Room::ALL` |
| `canvas` | a child's position; `Room::AllBut` it; an answer that gives way, along an axis it does not hug |

All of them take `fit`. **The grid stays a driver**: its tracks are a list of any length, which no
fixed-size layout holds, and what `measure` solved of them is kept for `place` and with the measure
cache. **The scroll stays one** too: it is a window over a layout, with an extent for the next frame
and a pan. It runs the stack or the layers inside it as layouts. An app has both as widgets.

## Decisions

### The shape

- **A trait of two methods**, as WPF, SwiftUI, Compose, Masonry and iced each have an interface that
  a panel implements. It holds the two halves of one layout together and gives the first a default.
  Refused: a `measure_by` beside today's `place_by(ui, viewport, props, place)`, by which the props
  go in twice and one layout's `measure` can stand beside another's `place`.
- **Its name is `Layout`**, SwiftUI's for the same thing, and free in `palantir::widget`. Refused:
  `Panel`, WPF's, which is palantir's framed container.
- **Measure, then place**, as WPF and SwiftUI split them, and as core's own drivers do. The size a
  widget gets is not always the one it asked for: a `Fill` grows in arrange. Refused: one fn that
  sizes and places, as Compose and iced have, whose rects would be those of the size asked for; one
  fn run in both passes, whose second run would read sizes measured at another offer.
- **The app's code asks for each child's size, at an offer it picks**, as in every toolkit that
  sizes from children. A dock's second child gets what its first left. Refused: core measures all
  the children first and hands over the sizes, which leaves out every panel of columns; a list of
  offers answered ahead, which leaves out the dock.
- **A child is measured once a pass**, and a second time panics, as Compose throws. A leaf adds its
  text to the frame as it measures, and a grid keeps its tracks. What a panel must know sooner it
  asks of `min_content` and `max_content`, any number of times, as Compose's intrinsics and as an
  `hstack` does. Refused: SwiftUI's and Masonry's any number of measures, where the cost of nested
  panels multiplies.
- **A child it does not measure is measured at the widget's own offer**, as today, and counts for
  nothing. So a layout with no `measure` of its own is today's placed widget, the scroll's bars
  among them.
- **A collapsed child is not among the children**, as in CSS, where `display: none` makes no box,
  and as in every driver of core. It stands at the inner corner with no size. Refused: today's rect
  for it, with which each panel must know to spend no gap on it.
- **A room under zero is no room**, a NaN one panics: columns less their gaps go under zero in a
  narrow box. A child that a negative margin pulls out past its own size may still get less than
  nothing, down to that margin, as `LayoutPass::measure` takes it.
- **An answer has a finite size and a floor no larger, or the frame panics**, in every build, as WPF
  throws and as `place`'s rects do; one under zero counts as none. An unbounded offer is ordinary: a
  parent that hugs or scrolls makes one.
- **A layout names what it works in**, `type Work`, and core keeps one for each type and depth, so a
  list grows once and a panel inside its like has its own. As SwiftUI's `Cache`, which its docs
  offer for "working storage, like temporary Swift arrays". It carries nothing from `measure` to
  `place`: a kept measure runs no `measure`. Refused: lists of the layout's own, an allocation at
  each run; one list of numbers for all, in which a share, its floor and whether it is settled are
  three loose numbers; a list on the stack, which bounds how many children or columns there are.
- **`place` reads `measured`, and measures nothing.** A width there has no give, as in every driver:
  the text in it is shaped. `measure` reads no viewport: a stack may measure the viewport after it.

### Palantir's own panels

- **The stacks, wrap stacks, layers and canvas are layouts like an app's**, and their drivers go. As
  SwiftUI's `HStackLayout`, Compose's `RowMeasurePolicy` and Flutter's `RenderFlex` stand on what an
  app gets. What one of them needs is then a public call, as the widgets' rule has it (top
  `AGENTS.md`, **Crates**). Refused: core's drivers kept, and the panels written again in a test
  that compares the rects, two copies of each rule; a smaller API of plain sizes, by which no app
  writes an `hstack`.
- **They live in a module `panels` between `primitives` and `scene`**, with the arithmetic they
  share with the grid, so the test of the module order holds them to `Layout`: they can name no
  pass, no tree and no scratch. They may use core's arithmetic that is not public, as `Axis::main`,
  which reads no child. Refused: in `palantir-widgets`, where the compiler would hold them, but
  `Widget::hstack` and core's own overlay need them below.
- **Core runs them by the `LayoutMode` a node has**, each built from the node's gaps, justification
  and size as the pass reaches it, so `Widget::hstack()` still needs no `Recorder` and nothing goes
  through the store of the layouts that apps give.
- **A child and a panel answer alike, a size and a floor**, so a panel can pass on what a scroll or
  a row in it can give up. A plain `Size` converts, and gives way to nothing, as a `wrap_hstack`,
  whose lines would break elsewhere in less. Refused: a size alone, with which a column over a list
  that scrolls overflows its box.
- **A child's settings are `LayoutChild`**, the ones a widget has already: a dock reads `align` as
  its edge, a flex row the weight of `Sizing::fill`. As Compose's `parentData` and SwiftUI's values
  of a subview. Refused: settings of an app's own type on each widget, a side table and a type
  parameter on every record, for what six fields say so far.
- **`fit` puts a child in a slot as every driver does**: `Fill` and `Stretch` take the slot, the
  rest its own size, aligned, within its bounds. WPF has a child align itself in the slot its panel
  gives; here a layout may also set a rect as it likes, as the scroll's bars do. Refused: `fit`
  always, by which a bar would need sizes that agree with the rects.
- **The panel's own gap and justification are the layout's own bytes**, as SwiftUI's `HStackLayout`
  holds its `spacing`. Its `child_align` reaches `fit`.

### What core works out by itself

- **The minimum and natural sizes are `measure`, run again**, so an app writes nothing for them, and
  a `Hug` grid column or a squeezed row treats its panel as any other. For the natural size along an
  axis the offer there is infinite; for the minimum it is zero, and the answer's floor counts. The
  other axis has no bound in either. Each child answers its own natural or minimum size, whatever it
  is offered. As SwiftUI asks with zero, and CSS lays out min-content. Refused: Compose's unbounded
  offer for the minimum too, by which a panel that wraps reports one long line as its least and
  never wraps; methods of their own, which each app would have to keep in step with `measure`; zero,
  today's answer, which hands a panel in a `Hug` column no width.
- **A minimum height is that of an unbounded width**, as core takes it for a stack and a text, which
  only get taller as they narrow. A box of a fixed ratio gets shorter, so it answers a floor of no
  height, or it is held as tall as its widest.
- **A panel says how it used its room, and core works out where the answer holds.** `Room::AllBut`
  holds while the child does, a `fits` that is true from the need up, and `offer`, or a `fits` that
  is false, at that offer alone; each axis for itself. So a stack that nothing squeezes keeps its
  measure through a resize, as today, and no app can get it wrong. In a scratch copy whose stacks
  and layers held at their offer alone, a resize frame took 11 % longer. No toolkit read for this
  has it: it serves palantir's measure cache. Refused: a plain offer, as WPF's and SwiftUI's, at
  that cost; a bound the app declares, a wrong one of which shows a stale layout.

### How it is built

- **`MeasuredChildren` holds a `&mut dyn MeasureChild`**, a private trait with two implementors, the
  measure pass and the intrinsic pass. The record's tree stores the layouts of apps, and `panels`
  stands before `layout` in the module order, so neither can name a pass. Refused: moving the store
  into `layout`, which the record would then import. Cost: an indirect call for each child measured.
- **`fit` is the drivers' rule, and the grid's still**: `PlacedChild::arrange` moves to
  `primitives::layout`, which both read. `place` gets a row of settings and measure for each child,
  so it needs no way back to the pass; inside a scroll the row has no give along the axes it pans.
- **Two names in core make room**: the private `Measured` becomes `NodeMeasure`, and the frame's
  `Layout`, which only `parts` exports, `FrameLayout`.
- **A layout is hashed by its type and its bytes.** Today the fn's address stands for the type.
- **No allocation in a frame.** The rows of a panel's children go on a stack in the layout scratch
  that nested panels share (`DepthScratch`), as `placed_rects` does; the works stand beside it, in
  place of `StackScratch` and `WrapScratch`.
- **The cost is a run of `measure` for each size asked for**, at most four intrinsic ones and one in
  the pass, each kept by the intrinsic slots and the measure cache. A panel that nothing changed in
  runs none.

### Not in it

- **Palantir's layouts for an app to wrap**, as SwiftUI exports `HStackLayout`: a widget around an
  `hstack` serves so far.

## Steps

Each leaves the gate green.

1. **Renames and moves alone**: `Measured` to `NodeMeasure`, `Layout` to `FrameLayout`;
   `axis_share`, `fill_item`, `hug_item` and `justify_offsets` to `panels`, which joins
   `CORE_ORDER`; the rule of `PlacedChild::arrange` to `primitives::layout`.
2. **`Layout` with `Work` and `place`**, in place of `Place`: `Placings` stores layouts, `place_by`
   takes one, and the scroll's bars, the tests, the allocation fixture and `LayoutRig::place_by`
   move over. No change in behavior.
3. **`fit`, `child` and `measured` in `place`**, and a collapsed child left out. Tests: `fit` over
   each sizing, alignment and bound, by hand; a collapsed child between two others moves neither.
4. **`measure`, `Room` and `MeasuredChildren`**, with `Placing::measure` and a new
   `Placing::intrinsic`. Tests, each with exact sizes:
   - a hugging panel is its answer and its padding; a filling one is placed at the size it got;
   - text wraps in the column it was offered, and `measured` holds that height;
   - the panel in a `Hug` grid column, in a squeezed row and in a scroll: the widths by hand;
   - a panel that wraps has its longest child as its minimum; a floor of no height has no minimum
     height;
   - where a measure holds: after `Room::AllBut`, a true and a false `fits`, and an `offer`, on each
     axis, by the runs of `measure` at an offer just past the bound and just short of it;
   - the panics: a child twice, a NaN room, an infinite size, a floor past its size;
   - a waterfall inside a waterfall keeps a work of its own.
5. **Palantir's panels move**, a commit each: the layers, the canvas, the wrap stacks, the stacks,
   the scroll running the first and the last. Each driver goes with its scratch. The tests of the
   drivers and `random_trees` hold as they are, and the `measure_cache/*/resizing` benches assert
   that the whole scene is still restored. An ABBA run of `frame/cpu`, `measure_cache` and
   `layout/cpu/forced_miss` before and after: a resize costs what it did, and a case that slows past
   the noise is shown to the user before the commit.
6. **The waterfall in the showcase's Extend page**, an allocation fixture, and an `atomic` bench of
   it beside a `wrap_hstack` of as many children.
7. **The decisions fold** into the module doc of `panels` and, the panels' stand on the public API,
   into the top `AGENTS.md` under **Crates**, with the module order; the TODO entry and this file
   go.
