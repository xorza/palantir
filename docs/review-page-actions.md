# Proposal: an action type for each page (2027-01-01)

`ui.map(Action::Process, |ui| …)` runs a body whose rows give the page's own action, and wraps each
one on its way to `App::update`.

A prototype of the core part passes the action tests and two of its own, and the process page of
`first-light` runs on it. The full gate has not run on it.

## The problem

**A row has to give the action of the whole app, so each page names the app.** An app with an enum for
each page says the outer case at every row:

```rust
.on_change(ui, |volume| Action::Controls(Edit::Volume(volume)))
```

The showcase has 142 such rows in 24 pages, `first-light` 27. Such a page cannot be shown in another
app, or tested without its own.

## The API

```rust
impl<A: 'static> Ui<A> {
    /// Record `body`, whose rows give a `B`, and have `map` make this `Ui`'s action of each.
    pub fn map<B: 'static, R>(
        &mut self,
        map: impl ToAction<B, A>,
        body: impl FnOnce(&mut Ui<B>) -> R,
    ) -> R;
}
```

The app says the case once. A case of the page's enum is then the whole closure of a row:

```rust
// app.rs
ui.map(Action::Process, |ui| self.board.show(ui, &self.pictures, self.gathered()));

// process.rs
type Ui = palantir::Ui<ProcessAction>;

.on_change(ui, move |knob| ProcessAction::Turn(id, knob));
```

A case with more in it takes a closure, once for the body. Darkroom's palette writes this one out four
times today:

```rust
ui.map(
    move |action| UiAction::Canvas { graph, action: CanvasAction::Palette(action) },
    |ui| palette.body(ui, search),
);
```

- **Maps nest**, and an action goes out through them innermost first.
- **Every row in the body is mapped**: a widget's, a key's, one in a menu or a modal the body opens.
- **It adds no node and no id**, so putting a page under a map moves no widget's state.
- **The compiler infers `B` from `map`**, so no call names it.

A body's rows give its own action alone. For the app's action it returns the response, whose rows
outside the map are the app's:

```rust
let reset = ui.map(Action::Settings, |ui| settings::show(ui, …));
reset.on_click(ui, |_| Action::ResetSettings);
```

## What changes in the apps

**A helper that parts share can no longer take the app's `Ui`.** One that only shows takes
`&mut Recorder`, which every `Ui` coerces to. One with a row or a body is generic over the action:

```rust
fn readout<'a>(ui: &mut Recorder, name: &'static str, value: impl Into<TextInput<'a>>)
fn knob<T: Numeric + Display, A: 'static>(ui: &mut Ui<A>, …, edit: impl ToAction<T, A>)
```

| | rows | under a map | stays |
| --- | --- | --- | --- |
| showcase | 142 | 24 pages, a map each but for the focus page | the rail, the bar, the home page |
| `first-light` | 19 of 27 | the process page; the develop page and its split handle | the settings and the timeline |
| Darkroom | 6 | the node palette | the canvas, the viewer and the library chips, whose rows give many kinds |

**A demo of the showcase gives no action of its own.** Each page holds its demos, 96 in all, and today
each demo gives the app's `Copy` and `Unfold`, so a map could go no further out than one demo's body.
The code panel does both itself instead: a handler copies, and whether it is unfolded is its own state.
`Demo::show` is then generic over the action, and takes no `&Showcase`. The focus page, two of whose
knobs set the app's own policy and look, maps the bodies of its demos. Each page's `show` opens its own
map, as `PAGES` holds them all as one type of fn.

## How it works

`Ui<A>` names its action in its type alone. What it holds is the same for each, so `map` lends the one
it has as a `Ui<B>`, with no second recorder and no move.

```rust
// ui/mod.rs
#[derive(Debug, TransparentWrapper)]
#[repr(transparent)]
#[transparent(Held)]
pub struct Ui<A> {
    held: Held,
    action: PhantomData<fn() -> A>,
}

/// Crate-private, so no app reaches the insides through `TransparentWrapper`.
pub(crate) struct Held(pub(crate) UiParts);

// ui/ui_parts.rs
pub struct UiParts {
    pub recorder: Recorder,
    pub rows: RowStore,
}

// ui/routing/row_store.rs
pub struct RowStore {
    rows: TypeSlots<dyn Rows>,
    maps: TypeSlots<dyn Maps>,
    /// The map whose body is recording; `None` outside every one.
    within: Option<MapAt>,
}

#[derive(Clone, Copy)]
pub(crate) struct MapAt(Slot);

/// The rows of one closure type, a `Vec<Row<M>>`.
trait Rows: Any {
    fn clear(&mut self);
    fn run(&self, idx: u32, came: Came<'_>, window: &Window, way: Way<'_>);
}

/// The maps of one closure type, a `Vec<Map<B, M>>`.
trait Maps: Any {
    fn clear(&mut self);
    /// `action` is an `Option<B>`, taken out.
    fn run(&self, idx: u32, action: &mut dyn Any, way: Way<'_>);
}

struct Row<M> { make: M, within: Option<MapAt> }
struct Map<B, M> { map: M, within: Option<MapAt>, takes: PhantomData<fn(B)> }

/// The way of an action out to the app.
struct Way<'a> {
    maps: &'a TypeSlots<dyn Maps>,
    /// The app's `Vec<A>`.
    actions: &'a mut dyn Any,
}

impl RowStore {
    fn push<A: 'static>(&mut self, make: impl Fn(Came<'_>, &Window) -> Option<A> + 'static) -> Slot;
    /// Returns the map around it, for `close_map`.
    fn open_map<A: 'static, B: 'static>(&mut self, map: impl Fn(B) -> A + 'static) -> Option<MapAt>;
    fn close_map(&mut self, outer: Option<MapAt>);
    fn run<A: 'static>(&self, slot: Slot, came: Came<'_>, window: &Window, actions: &mut Vec<A>);
}
```

```text
WindowFrames<A> ─┬→ Ui<A> → Held → UiParts ─┬→ Recorder
                 │                          └→ RowStore   of the running record
                 └→ Dispatcher<A> ─┬→ Routing ×2 → RowStore   of the last two records
                                   └→ Vec<A>

record    Ui::map → RowStore::open_map → body(&mut Ui<B>) → RowStore::close_map
          on_*    → RowStore::push, which keeps the map it is within
dispatch  Dispatcher::give → RowStore::run → Rows::run → Way::give ─┬→ Maps::run → Way::give → …
                                                                    └→ Vec<A>
```

`UiParts`, `RowStore` and `Routing` lose their `A`; `Ui`, `Dispatcher` and `Commands` keep it.

## Decisions

- **`Ui::map` goes in, and every app moves onto it where it pays**, the showcase too, as a gallery that
  kept the long form would teach it. Elm's
  [docs](https://github.com/elm/html/blob/master/src/Html.elm) warn that most projects need no map, as
  passing things in as arguments is easier; here that argument is the closure of each row. Refused: the
  core without the showcase; no map, which ties each page to its app.
- **Two demos of a page may show their whole code at once**, as each keeps its own state; today one
  opened folds the other. Leaving the page folds all, as now: a widget that is gone keeps no state.
- **The app's type is checked at two downcasts, no longer by the compiler**: an action into its map, and
  the last one into the app's list. This is the real cost of the design. The signature of `map` still
  holds the types together for an app, and a mistake inside palantir panics.
- **The cast from `Ui<A>` to `Ui<B>` is `bytemuck`'s**, already a dependency, so palantir writes no
  `unsafe`. Its [derive](https://docs.rs/bytemuck/1.25.0/bytemuck/derive.TransparentWrapper.html)
  refuses a layout that does not hold.
- **Maps share a `Vec` by closure type, as rows do**, so a warm frame allocates nothing. An action goes
  out by one call a map, no deeper than the bodies were nested as they recorded.
- **Speed decides nothing here.** Over 10,000 rows on a laptop CPU, recording one takes 9.3 to 9.6 ns
  with the change and 9.2 to 9.4 without. Handing out an action takes 13.4 ns for 12.6, and 2 ns more a
  map. A frame hands out a few.
- **The name is `map`**, as [`Element::map`](https://docs.rs/iced_core/0.14.0/iced_core/struct.Element.html)
  in iced and `Html.map` in Elm. Refused: `map_action`, as
  [Xilem](https://docs.rs/xilem_core/0.4.0/xilem_core/fn.map_action.html) has it, for a `Ui` has
  nothing else to map; `scope`, which here is an input scope.
- **It maps the handle a body records through, not a value it returns**, as The Composable Architecture
  scopes the
  [`Store`](https://github.com/pointfreeco/swift-composable-architecture/blob/main/Sources/ComposableArchitecture/Store.swift)
  a view acts through. So the reason `ui/AGENTS.md` refuses a map, that it needs the subtree as a
  value, does not hold for it.
- **Refused: a `Ui<'_, A>` that borrows its recorder**, with a typed store in each map. The compiler
  then checks the whole way, but each helper of each app writes the lifetime, which `ui/AGENTS.md`
  refuses already.
- **Refused: to chain the closures at the row**, `Edit::Volume.then(Action::Controls)`, or a helper in
  each page. Every row still names the app.
- **Refused: a `map` on `Commands` too**, for what a page's `update` pastes. The apps have two such
  calls, and each wraps its closure by hand.

## Plan

Each batch leaves the gate green.

1. **Core**: `Ui`, `Held`, `UiParts`, `RowStore` and `Ui::map` as declared. Tests: maps in maps, a modal
   in the body, a row after the map, a response out of the map, a second record pass, and a warm frame
   with a map that allocates nothing. `cargo surface`. In `ui/AGENTS.md`, the decisions above replace
   **An app with an enum for each pane wraps it in the closure**, and **The compiler checks the
   action's type** says where a map erases it.
2. **`first-light`**: the shared helpers of `look` and `chart`, then the process and develop pages.
3. **The showcase's helpers**: `Demo` with its own copy and unfold, and `demo` and `style` over
   `Recorder` or any action. `Action::Copy`, `Action::Unfold` and `Showcase::unfolded` go. Tests: Copy
   puts the code on the clipboard, and a demo left unfolded is folded once its page opens again.
4. **The showcase's pages**: a map each, and the rows without the outer case.
5. **Darkroom**: the node palette.
6. **This file goes**, and its line in `TODO.md`.
