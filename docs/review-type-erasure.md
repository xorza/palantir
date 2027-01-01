# Proposal: type erasure in a few files (2027-01-01)

`Any`, `TypeId` and their downcasts move into six files of core, and clippy keeps them out of the
rest. Three containers that do one job become one, the render pass loops over iterators, and the
watches of macOS and Windows share one callback. No public item changes.

A prototype of steps 1 and 2 and of the schedule passes every test but the pinned sizes of `Ui` and
`WindowFrames`, which grow by 80 bytes. The rest is not prototyped.

## What the audit found

Most of the `dyn` in palantir is right: an app picks the types of its rows, events, states, layouts
and theme parts, so those sets are open. Core erases no type with `unsafe`, and a warm frame boxes
nothing. What is wrong is where the erasure sits:

- **One container is written three times.** `TypeSlots`, `TypedStores` and the list in `LayoutReads`
  each keep a boxed store for each type and find it by that type. They differ in details nobody
  needs: a `Keep`/`Drop` switch, an `is_empty` one of two users calls, a linear search.
- **Casts are spread over the callers.** A caller of `TypeSlots` passes `|store| store` so that it
  can cast, and `WorkPool` casts again by itself. An event is cast in `came.rs` and
  `handler_store.rs`, a theme part in `theme_part.rs` and `theme_set/mod.rs`. Thirteen casts stand
  in nine files, each with its own message for the same broken contract.
- **The render pass walks through callbacks.** `Schedule::for_each_step` takes a `&mut dyn
  FnMut(RenderStep)`, and `RasterPass::for_each_draw` beside it an `impl FnMut(RasterDraw)`. Each
  has one caller in the frame, which could loop, and a test that pushes into a list.
- **The macOS watches box one callback four times.** An Objective-C class cannot be generic, so each
  observer boxes its own closure, which only wraps the one `send` they all share. The memory watch
  boxes its box. `OnQuery` on Windows boxes a fifth.
- **Nothing holds the boundary.** A new `downcast` can go anywhere.

## The target

| file | what it erases | who names the type again |
| --- | --- | --- |
| `common/type_slots.rs` | a store for each type | the caller of `store_of`, `find`, `at_mut` |
| `ui/routing/erased_event.rs` | an event, and the events of one run | the route, by its `EventType` |
| `ui/routing/row_store.rs` | an action on its way out | the map around the row, then the app's list |
| `theme/part_slot.rs` | a theme part | the widget that reads it |
| `panels/child_data.rs` | nothing: tags bytes with their type | unchanged |
| `primitives/effect/effect_types.rs` | nothing: compares two types | unchanged |

Two more places hash a `TypeId` into an id, `layout_def.rs` and the singletons of `window/mod.rs`.
They erase nothing. Each spells `std::any::TypeId` in full, so its one statement carries the
exception and no import does. The test helper `internals/panic_probe.rs` reads a panic's payload and
already carries one.

### One container

```rust
// common/type_slots.rs

/// What `TypeSlots` asks of a trait its stores stand behind: the way back to their type. Called on
/// a store, never on its `Box`, which is an `AsAny` of its own.
pub(crate) trait AsAny: Any {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}
impl<T: Any> AsAny for T { … }

pub(crate) struct TypeSlots<S: ?Sized> {
    by_type: FxHashMap<TypeId, u32>,
    stores: Vec<Box<S>>,
}

impl<S: ?Sized + AsAny> TypeSlots<S> {
    /// The store `T` and its index, a default one the first time.
    fn store_of<T: Default + 'static>(&mut self, erase: fn(Box<T>) -> Box<S>) -> (u32, &mut T);
    fn find<T: 'static>(&self) -> Option<&T>;
    fn find_mut<T: 'static>(&mut self) -> Option<&mut T>;
    /// The store at the index `store_of` gave for `T`.
    fn at_mut<T: 'static>(&mut self, store: u32) -> &mut T;
    fn get(&self, store: u32) -> &S;
    fn get_mut(&mut self, store: u32) -> &mut S;
    fn iter(&self) -> impl Iterator<Item = &S>;
    fn iter_mut(&mut self) -> impl Iterator<Item = &mut S>;
    fn len(&self) -> usize;
}
```

Each user says in a small private trait what it does to every store, and names no `Any`:

```rust
trait StateRows: AsAny     { fn sweep(&mut self, removed: &WidgetIdSet); }  // StateMap
trait AnimationRows: AsAny { fn sweep(&mut self, last: PassStamp); }        // AnimationMap
trait ReadList: AsAny      { fn clear(&mut self); fn is_stale(&self, window: &Window) -> bool; }
struct WorkPool(TypeSlots<dyn AsAny>);                                      // has nothing to ask
```

`Rows`, `Maps`, `Handling` and `LayoutStore` keep their methods over `AsAny`. A call reads:

```rust
// before
.store_of::<Vec<Row<M>>>(|| Box::new(Vec::<Row<M>>::new()), |store| store)
// after
.store_of::<Vec<Row<M>>>(|rows| rows)
```

`TypedStores`, `TypedStore` and `Drained` go.

### One home for an event

```rust
// ui/routing/erased_event.rs

pub(crate) struct EventType(TypeId);                 // EventSource holds it in place of a TypeId
impl EventType { const fn of<E: 'static>() -> Self; }

pub(crate) struct ErasedEvent<'a>(&'a dyn Any);      // Came::Event holds it in place of a &dyn Any
impl<'a> ErasedEvent<'a> {
    fn event_type(self) -> EventType;
    fn get<E: 'static>(self) -> &'a E;
}

/// The events of one run of a handler.
pub(super) struct EventBatch(Box<dyn Events>);
impl EventBatch {
    fn new<E: 'static>() -> Self;
    fn events<E: 'static>(&mut self) -> &mut Vec<E>;
    fn get(&self, idx: usize) -> Option<ErasedEvent<'_>>;
    fn clear(&mut self);
}
trait Events: Any { fn event(&self, idx: usize) -> Option<ErasedEvent<'_>>; fn clear(&mut self); }
```

The handlers then hold one closure each, which reads the input or the event, as a row does. The `fn`
pointer kept beside each list for that goes, so the store has a default like the others:

```rust
struct Handlers<P, S, E, H> {       // H: Fn(&mut P, &mut S, Came<'_>, &mut HandlerCtx<'_, E>)
    list: Vec<(P, H)>,
    spare: Vec<EventBatch>,
    runs: PhantomData<fn(S) -> E>,
}
```

### One home for a theme part

`PartSlot`, with its `PartialEq`, and `ErasedPart` move out of `theme_set/mod.rs` and
`theme_part.rs`. The public `ThemePart` stays where it is, and `ThemeSet` is a plain list of slots.

```rust
// theme/part_slot.rs

pub(crate) struct PartSlot { id: TypeId, part: Rc<dyn ErasedPart> }

impl PartSlot {
    fn new<T: ThemePart>(part: T) -> Self;
    /// The part, `None` for one of another type. Inlined, as each widget reads its part.
    fn get<T: ThemePart>(&self) -> Option<Rc<T>>;
    fn is_like(&self, other: &Self) -> bool;
    fn copied(&self) -> Self;
    fn stock_of(&self, scheme: ColorScheme) -> Self;
    fn fill(&mut self, from: &Self);
    fn blend(&mut self, from: &Self, to: &Self, t: f32);
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>));
    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>));
}

// theme_set/mod.rs
pub fn part<T: ThemePart>(&self) -> Option<Rc<T>> {
    self.parts.iter().find_map(PartSlot::get)
}
```

The tests' `part_mut` goes through a `PartSlot::get_mut` in the file's `internals`.

### The render pass loops

```rust
// render, gpu/frame/schedule/mod.rs
impl<'a> Schedule<'a> { pub(crate) fn steps(self) -> Steps<'a>; }

pub(crate) struct Steps<'a> {
    runs: slice::Iter<'a, DrawRun>,
    /// What the walk may paint: the damage, or the viewport.
    area: URect,
    /// The damage to set ahead of every other step.
    opening: Option<URect>,
    /// The step that follows the scissor given last.
    held: Option<RenderStep>,
    /// The scissor in force once the steps given so far ran.
    scissor: Option<URect>,
}
impl Iterator for Steps<'_> { type Item = RenderStep; }

// render, gpu/raster/raster_pass.rs
impl RasterPass { pub(super) fn draws(&self, batch_idx: usize) -> Draws<'_>; }

pub(super) struct Draws<'a> {
    cuts: slice::Iter<'a, SpunCut>,
    /// The flat quads no draw gave yet.
    flat: Span,
    /// The turned quads that follow the flat ones given last.
    held: Option<Span>,
}
impl Iterator for Draws<'_> { type Item = RasterDraw; }
```

The painter writes `for step in schedule.steps()`, and a test collects. The `PassState` of
`schedule/mod.rs`, which only held the callback, goes; the trait of that name in `pass_recorder`
stays.

### One sink for the system's events

```rust
// host/winit/system_report.rs, in place of the trait `WatchSink`

/// Takes each `WatchEvent`, from any thread the platform tells on, a clone for each of its watches.
#[derive(Clone)]
pub(super) struct WatchSink(Arc<dyn Fn(WatchEvent) + Send + Sync>);

impl WatchSink {
    fn new(send: impl Fn(WatchEvent) + Send + Sync + 'static) -> Self;
    fn send(&self, event: WatchEvent);
}
```

`SystemFollow::start` and `SystemWatch::follow` take one. The three observers and the memory watch
on macOS, and `OnQuery` on Windows, hold a clone and send their own event; the C context of the
memory watch is a `Box<WatchSink>`. Five boxed closures go, and the double box.

Linux boxes nothing: its follows borrow a closure each, which lets a follow send its own kind of
event alone. They stay as they are, over `&WatchSink`.

### Who calls what

```text
StateMap  AnimationMap  LayoutReads  WorkPool  Tree  RowStore  HandlerStore
    └──────────┴─────────────┴───────────┴──────┴───────┴──────────┘
                              TypeSlots<dyn …>        owns each store

Dispatcher ─ HandlerStore::run ─▶ EventBatch          out of its store while it is handed on
           ─ EventBatch::get ───▶ ErasedEvent ─▶ Came::Event ─▶ the row or handler, get::<E>()

ThemeSet, ThemePair, ThemeTransition ─▶ PartSlot ─▶ Rc<dyn ErasedPart>
```

## Decisions

- **Erasure has a file for each kind of value, not one for all.** A store, an event, an action and a
  theme part are handed back to their type by different rules, so one file would hold four unrelated
  systems. egui does keep one,
  [`IdTypeMap`](https://docs.rs/egui/latest/src/egui/util/id_type_map.rs.html), but for one job, its
  widget memory.
- **`AsAny` is a supertrait, though Rust upcasts by itself since
  [1.86](https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/).** The language does it for a trait it
  can see, and `TypeSlots` is generic over the trait. Cost: a second virtual call a lookup, 2.4 ns
  against 2.1 in a loop of 10,000 pushes over eight types. Refused: the closure each caller passes
  today, which saves that and keeps the cast at every call.
- **A drained animation store stays.** It costs a walk of no rows a frame, and the next animation of
  its type allocates nothing. Refused: dropping it, which needs the switch and allocates again each
  time. Cost: the map keeps its capacity, for at most one map a type.
- **`Ui` grows by 80 bytes**, 3784 to 3864, as three fields take the larger container. Refused:
  boxing them, a pointer more on each read of a state.
- **The system's events go through one shared callback.** The watches outlive each other and tell on
  threads of their own, so none of them can own it. Cost: a watch could send another's event.
  Refused: a boxed closure a watch, which states its kind and boxes what the others box too.
- **clippy holds the boundary.** `std::any::Any` and `std::any::TypeId` go in `disallowed-types`, as
  wgpu's types are, and each file of the table carries an `expect`. Checked: it catches a use, an
  import and a supertrait bound. There is no such lint for `dyn` or `Box`, and both are ordinary
  elsewhere.

## What stays, and why

- **`ThemeSlots` keeps its visitor, `&mut dyn FnMut`.** A list would let a check return early, but
  it would borrow the theme, so its buffer could not be kept and each theme change would allocate,
  which a test forbids. It would also change a public trait and its derive.
- **A theme part stays an `Rc` that is copied on write.** The app, the window and a widget's body
  hold it for lifetimes of their own. The copy is what dyn-clone's
  [`rc_make_mut`](https://docs.rs/crate/dyn-clone/latest/source/src/lib.rs) does; std's
  `Rc::make_mut` takes a `dyn` only through
  [`CloneToUninit`](https://doc.rust-lang.org/std/clone/trait.CloneToUninit.html), which is
  unstable.
- **`SystemClipboard::write` keeps its `Box<dyn Error>`.** The error is only logged, no caller tells
  one from another, and core cannot name arboard's type. Refused: `ClipboardError` with the log in
  the host, which each system clipboard would then write again, and the test of the log goes.
- **Two callbacks over several events stay**, both generic: the translator's `emit`, which changes
  its own state between events, and `EffectRegistry::drain_changes`, which clears what it read.
- **The two casts of an action in `row_store.rs`** hold what `ui/AGENTS.md` decided, in one file.
- **A boxed closure that runs once stays**: a command's answer, a state change, a job of the worker,
  a task sent to the event loop, `QuitReply`. Each is sent away to run later, and its type is its
  caller's.
- **The traits that keep a layer below another stay**: `Listens`, `MeasureChild`, `SystemClipboard`,
  `ImageStore`, `GpuPaint`.
- **The pinned futures of the Linux watch stay boxed**, as each has to drop when it ends, ahead of
  the others.

## Plan

Each step leaves the gate green.

1. **One container.** `AsAny` and the calls above on `TypeSlots`; state, animations, layout reads,
   works, layouts, rows, maps and handlers move onto it, the handlers with their one closure each;
   `typed_stores.rs` goes. Tests: a store found before and after its first use, and two types
   apart; the eviction tests count rows instead of stores; the two size pins.
2. **Events.** `erased_event.rs`, with `Came`, `EventSource` and the handlers' batches over it.
   Test: an event read as another type panics.
3. **Move.** `PartSlot` and `ErasedPart` to `theme/part_slot.rs`, as they are.
4. **Theme parts.** The calls of `PartSlot` above, and `ThemeSet` over them. The tests of
   `theme_set` cover it.
5. **The render pass.** `Steps` and `Draws`, under the tests and the bench case there are.
6. **The watches.** `WatchSink` as a struct. The tests of the watches it changes pass a sink where
   they passed a closure; the quit test on macOS counts in an atomic, as a sink is `Sync`. CI alone
   builds Windows and Linux.
7. **The boundary.** The two entries in `clippy.toml` and the `expect`s. The decisions above go to
   `AGENTS.md`, `ui/AGENTS.md` (whose entry on closures of one type names `TypedStores`) and
   `theme/AGENTS.md`, and this file goes.
