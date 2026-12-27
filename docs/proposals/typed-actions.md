# Typed actions

What a person does reaches the app as a list of its own enum, ahead of the record; the record then
runs once and only shows. Every name here is a proposal: the public API waits for a go-ahead.

## Today

- **T1. An action is read where its widget records.** The first pass reads the click and writes the
  state, by then half drawn, so a frame with a click, a key or a drag's end records again
  (`EventOutcome::settles`).
- **T2. What records ahead of a dragged slider shows its old value**, as a drag's moves ask for no
  second pass.
- **T3. An edit a widget raises leaves no pass for the layout it needs**, so in Darkroom a wire is
  off a moved port for one frame.
- **T4. Work that must not replay asks which pass it is in** (`RecordPass`).
- **T5. A key wakes the window only if the last record read it** (`Watches`), so a read skipped in
  one frame is deaf in the next.
- **T6. An overlay that closes has to give its keys back by hand** (`Ui::withdraw_input_scope`), as
  it closes in a record whose keys were routed with it open.
- **T7. A save waits for the open field by way of a queue**: `TextEdit::request_commit` commits as
  the field next records, so Darkroom holds the ask until then (`HeldAsk`).
- **T8. A full input queue lands every held event in one frame**, where a new press hides the end
  before it from `Response` (`InputQueue`).
- **T9. `Ui` is two things in one type**: what a window keeps, and the record in progress. 83 of its
  97 public methods touch only the first. So `request_relayout`, `tracked_size` and `inspect` each
  guard the phase with a panic, and `Harness::ui_mut` hands out a recorder with no record open.
- **T10. A setting made in the record comes late**: a scale or a scheme takes the next frame, and a
  theme that snaps colors only the widgets recorded after the call, and asks for another frame.

## The shape

**Two halves of a frame, each writing one side.** `update` writes the app and reads the window; the
record writes the window and reads the app. What `update` wants done outside the app it asks for,
with a command that palantir carries out between the two. A widget has the same two halves: a
`Behavior` that turns its input into its state and an event, and `show`, which records it.

| | the app | the window | a widget's state | hands over |
|---|---|---|---|---|
| `Behavior::update` | not seen | `&Window` | `&mut State`, its own | events, `UiCommands` |
| `App::update` | `&mut self` | `&Window` | not seen | `Commands` |
| `App::record` | `&self` | `&mut Ui` | through its widget | settings, the tree, its rows |

```rust
enum Action { Save, Delete(NodeId), Find, Gamma(f64), Rename(NodeId, String), ZoomIn }
type Ui = palantir::Ui<Action>;

impl App for Editor {
    type Action = Action;

    fn update(
        &mut self,
        window: &Window,
        actions: Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        for action in actions {
            match action {
                Action::Save => self.save(),    // the text of an open field came just before
                Action::Find => commands.focus(search_id()),
                /* every change to the app's state */
            }
        }
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let ui = frame.begin(WindowSettings { user_scale: self.scale, ..self.settings.clone() });
        Button::new().label("Delete").show(ui).on_click(ui, move |_| Action::Delete(id));
        Slider::new(self.gamma, 0.0..=4.0).show(ui).on_change(ui, Action::Gamma);
        TextEdit::new(&self.name).show(ui).on_commit(ui, move |s| Action::Rename(id, s.into()));
        ui.on_shortcut(Shortcut::ctrl('S'), |_| Action::Save);
        ui.on_shortcut_with(ZOOM_IN, OpenEdit::Keep, |_| Action::ZoomIn);
    }
}
```

### Declarations

```rust
pub trait App {
    type Action: 'static;
    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Self::Action>,
        commands: &mut Commands<Self::Action>,
    );
    fn record(&self, frame: Frame<'_, Self::Action>);
    fn is_busy(&self) -> bool { false }
}

/// A frame about to be recorded. Its settings are the one way to its `Ui`. Derefs to
/// `Window`, whose token says which window this is.
pub struct Frame<'a, A>(&'a mut Ui<A>);
impl<'a, A> Frame<'a, A> {
    pub fn begin(self, settings: WindowSettings) -> &'a mut Ui<A>;
}

/// How a window is themed, scaled and paced, as the app's state says. The default is the stock one.
#[derive(Clone, Default)]
pub struct WindowSettings {
    pub light: LoadedTheme,
    pub dark: LoadedTheme,
    pub preferences: UiPreferences,
    pub user_scale: UserScale,
    pub vsync: Vsync,
    pub focus_policy: FocusPolicy,
    pub debug_overlay: DebugOverlayConfig,
}

/// A window as its last frame showed it, and what widgets keep in it. An app only reads it.
pub struct Window { /* theme, memory, input, frame runtime, host seam, token */ }

/// What `update` asks for, carried out in order before the record. Derefs to `UiCommands`.
pub struct Commands<A> { /* private */ }

/// The commands that name no action: all a `Behavior` and a call such as `Menu::open` need.
pub struct UiCommands { /* private */ }

/// A record in progress, for a widget that runs no body of its caller. In `palantir::widget`.
/// Derefs to `Window`, for reading alone.
pub struct Recorder {
    window: Window,
    forest: Forest,
    overlays: OverlayStack,
    layout_reads: LayoutReads,
    routes: Vec<Route>,
    behaviors: TypedStores<..>,
}

/// A record in progress whose rows give an `A`. Derefs to `Recorder`.
pub struct Ui<A> { recorder: Recorder, actions: ActionTable<A> }

/// Fonts, icons, images, effects and themes, shared by all windows. The host's `build` closure
/// hands it to the app, which keeps it. A load takes `&mut self`.
pub struct Assets(Rc<..>);

/// A widget as it stands, and the type of the events it makes. A container's `show` gives
/// `InnerResponse<R, E>`, this beside what its body returned.
pub struct Response<E = Infallible> { /* id, rects, hovered, held, focused, disabled, drag */ }
```

What each type offers, under the names of today's `Ui` methods unless said:

| type | methods |
|---|---|
| `Window` | `token`, `geometry` (was `window_geometry`), `display`, `rect(id)`, `layout_rect(id)`, `state(id)`, `focused` (was `focus`), `is_window_open`, `system_color_scheme`, `system_reductions`, `waker` |
| `UiCommands` | `focus(id)`, `clear_focus`, `focus_within`, `commit_edit`, `change_state(id, ..)`, `open_window`, `close_window`, `copy_text`, `copy_image`, `paste_into(id)` |
| `Commands` | those, and `send(action)`, `paste_text(map)`, `paste_image(map)`, `screenshot(region, map)`, `skip_record` |
| widgets | `Scroll::offset(&Window, id)`, `Menu::open(&mut UiCommands, id)`, `Scroll::set_offset(&mut UiCommands, id, ..)`, and the like |
| `Recorder` | nodes, shapes, layers, text, `theme`, `response_for`, `pointer_pos`, `modifiers`, `key_held`, `drop_target`, `ime_preedit`, `with_state`, `animate`, `now`, `request_cursor`, `request_ime_area`, `request_relayout`, `tracked_size`, `request_repaint`, `request_repaint_after` |
| `Assets` | `load_font`, `load_icons`, `load_image`, `stream_image`, `update_image`, `load_effect`, `load_theme`, `has_effect`, `max_image_dimension` |

A row is made where the widget is shown. `A` is the app's action, each `map` is `Fn(..) -> A` and
`'static`. Each method of a response takes `ui: &mut Ui<A>` first and gives the response back, so
rows chain.

| on | method | `map` takes |
|---|---|---|
| any `Response<E>` | `on_click`, `on_double_click`, `on_secondary_click` | `Click` |
| | `on_press(button, ..)`, `on_drag(button, ..)` | `Click`, `Drag` |
| | `on_hover`, `on_focus` | `bool`: it came or went |
| | `on_scroll` | `ScrollDelta`: the frame's scroll and zoom |
| | `on_event` | `&E`, for a widget of the app's own |
| `Response<Edit<T>>` | `on_change`, `on_commit` | `T` |
| `Response<TextEvent>` | `on_change`, `on_commit`, `on_end` | `&str`, `&str`, `EditEnd` |
| `Response<OverlayClose>` | `on_close` | `OverlayClose` |
| `Response<DockOperation>`, the tabs' like | `on_operation` | the operation |
| `Ui` | `on_shortcut`, `on_key`, `on_keys(KeyboardWake, ..)` | `KeyPress` |
| | `on_key_release(Key, ..)` | nothing |
| | `on_pointer(PointerWake, ..)` | `PointerEvent` |
| | `on_close_request` | nothing |

```rust
pub struct Click { pub count: u8, pub at: Vec2, pub local: Vec2, pub mods: Modifiers }
pub struct Drag {
    pub phase: DragPhase,          // Started, Moved, Stopped, Cut
    pub travel: Vec2,
    pub at: Vec2,
    pub over: Option<WidgetId>,    // the drop target under the pointer
    pub mods: Modifiers,
}
```

A widget's own update, in `palantir::widget`:

```rust
/// What a widget does with its input, ahead of the record. It holds what the widget was shown with,
/// a slider's range, step and value, and moves the value on, so two keys in one frame add up.
pub trait Behavior: 'static {
    /// What the widget keeps from frame to frame; its own, by the id it was recorded under.
    type State: Default + 'static;
    /// What it hands over: `Edit<f64>` for a slider.
    type Event: 'static;
    fn update(
        &mut self,
        state: &mut Self::State,
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        events: &mut Vec<Self::Event>,
    );
}

/// A drag's move changes, its release commits, a key does one and then the other.
pub enum Edit<T> { Changed(T), Committed(T) }

/// One edge that reached the widget, in the types the rows hand over.
pub enum WidgetInput<'a> {
    Press(PointerButton, Click),
    Click(PointerButton, Click),   // a key of the widget's `Activation` too
    Drag(PointerButton, Drag),
    Scroll(ScrollDelta),
    Hover(bool),
    Focus(bool),
    Key(&'a KeyPress),             // where the widget's scope is granted it
    Pasted(&'a str),               // answers `paste_into`
    Commit,                        // hand over the draft; the edit goes on
}

impl Widget {
    /// Record this widget with `behavior`, whose events the response then makes.
    pub fn respond<B: Behavior>(&mut self, ui: &mut Recorder, behavior: B) -> Response<B::Event>;
}
```

### Who owns what

```
WindowFrames<A>             the frame cycle, as today; crate-private
├─ Ui<A>                    lent to `App::record` alone
│  ├─ Recorder              routes: id, edge kind, key reader, slot, in record order;
│  │  │                     behaviors: one Vec for each type of them
│  │  └─ Window             lent to `App::update` as `&Window`
│  │     └─ Input           FrameEdges: the frame's edges, in the order admitted
│  └─ ActionTable<A>        maps: one Vec for each closure type; list: Vec<A>
├─ Commands<A>              lent to `App::update`, its `UiCommands` to each `Behavior`
└─ the engines of layout, cascade and damage
```

Each record pass rebuilds the routes, the behaviors and the maps. `src/ui/` holds `window.rs`,
`recorder.rs`, `commands.rs`, `frame.rs`, `window_settings.rs`, `assets.rs` and `action_table/`;
`behavior.rs` is in `src/widget_core/`.

### A frame

1. The scopes resolve and Tab moves the focus, as `pre_record` does today.
2. Each edge, in order, runs its widget's behavior, whose commands are carried out as it returns,
   then the rows of the edge and of each event. A shortcut or a close request first commits the open
   edit.
3. `update` takes the list.
4. The commands run, in order. One that raises an edge or an action, as a commit, a focus that
   leaves a field or a `send`, goes through 2 and 3 again, in the same frame.
5. The record runs, unless `update` skipped it and nothing a widget's look reads moved.
6. Layout and cascade, then one more record if the layout left a read stale or a modal cancelled an
   overlay recorded ahead of it. `update` does not run again.

## Decisions

### Who writes what

- **`update` writes the app and reads the window; the record writes the window and reads the app.**
  `&mut self` with `&Window`, then `&self` with `&mut Ui`: the borrows say the rule, so a widget
  shown in `update`, a focus moved in the record and an app changed in it do not compile. As iced's
  `update(&mut State, Message) -> Task` and `view(&State)`
  ([`application.rs`](https://github.com/iced-rs/iced/blob/master/src/application.rs)). React asks a
  render to be pure and puts each effect in an event handler ([keeping components
  pure](https://react.dev/learn/keeping-components-pure)), and Compose "side-effect free", as it may
  run a function again ([mental
  model](https://developer.android.com/develop/ui/compose/mental-model)); a relayout runs the record
  again here. Refused: one `&mut Window` for both, with which `update` changes what the record is
  about to write; a panic out of phase, as GPUI's in debug builds.
- **What `update` wants done to the window is a command**, carried out in order after it returns. A
  focus, a menu opened from a shortcut, a scroll to a row, a window: each is a widget's or the
  host's state, which has one writer, palantir. Until it returns `update` sees one frame, unchanged.
  As iced's `Task` (`focus`, `scroll_to`, `window::close`), Bevy's `Commands`, whose queue is
  applied in sequence later
  ([docs](https://docs.rs/bevy_ecs/latest/bevy_ecs/system/struct.Commands.html)), and Makepad's
  `set_key_focus`, which sets the next focus and not the present one. Refused: `Window::set_focus`,
  a write to the record's side from `update`; the focus as a field of the app the record reads, as
  SwiftUI's [`@FocusState`](https://developer.apple.com/documentation/swiftui/focusstate), two
  owners of one focus that a person's Tab and the app both move.
- **A behavior's commands are carried out as it returns, `update`'s as `update` does.** So the edge
  after a paste, or after a focus a widget moved, meets what they left.
- **Commands go to an out-param, not a return value.** The list is kept, so a frame allocates
  nothing. Refused: iced's returned `Task`, a boxed stream.
- **A shortcut and a close request commit the open edit first** (T7), so a save has the text and the
  app has nothing to remember. The field stays open, as with `TextEdit::request_commit` and AppKit's
  [`commitEditing`](https://developer.apple.com/documentation/appkit/nseditor). One that reads no
  value says `OpenEdit::Keep`: a zoom must not apply half a number. Darkroom's `Command::keeps_edit`
  is this list, 5 commands against all the rest. A click follows the focus, whose loss commits.
  Refused: `commit_edit` and `send` in each such action, where the one forgotten saves the old text.
- **What a command brings back is an action, in the same frame**: the commit of a field a `focus`
  leaves, a pasted text, a `send`. `commit_edit` then `send(Land)` is for what comes from outside, a
  document the desktop hands over. At most 8 rounds a frame, then the rest takes the next one, and a
  run of such frames is a loop for `LoopPolicy`. Masonry runs its passes again the same way, to a
  static limit ([pass
  system](https://github.com/linebender/xilem/blob/main/masonry_core/src/doc/pass_system.md)).
- **The clipboard is written and read by command**, and what is read comes back: to an app as an
  action, to a field as `Pasted`, from its chord and its menu alike. As the DOM's paste event brings
  its
  [`clipboardData`](https://developer.mozilla.org/en-US/docs/Web/API/ClipboardEvent/clipboardData).
  Refused: a handle from `Window`, with which a record could wait on another program.
- **`record` takes `&self`**, the other half of the rule: with `&mut self` nothing would hold the
  record off the app. A cache a record fills, as Darkroom's canvas geometry, moves to widget state
  or to `update`; the showcases' pages, which keep their state in `with_singleton`, move it into
  their app. A closure as an app becomes a `Fn`; a harness still takes a `FnMut`, which it holds in
  a cell. Refused: `&mut self`, as GPUI's `render`, which lets a second record change the app twice.
- **A window's settings are the one way to its `Ui`** (T10): theme, scale, preferences, vsync,
  handed to `Frame::begin`, which takes the frame. So a widget ahead of the settings, or settings
  said twice, does not compile. Each record states them anew, so they are a function of the app's
  state, as the theme at the root of a Flutter tree
  ([`MaterialApp`](https://api.flutter.dev/flutter/material/MaterialApp/theme.html)). Layout and
  cascade read the scale after the record, so the frame that changes a setting shows it. All of it
  is per window; `AppSettings` keeps only what the system reports. Refused: a hook of its own, as
  iced's `theme` and `scale_factor`, a second function of the same state; `ui.settings(..)`, whose
  order only a panic holds; a command, a second copy of what the app holds.
- **A theme is loaded, as an image is**: `Assets::load_theme(theme) -> Result<LoadedTheme,
  ThemeEffectError>`, so no record can state one that names an effect nobody loaded.
- **What all windows share is `Assets`, which the app owns** and whose loads take `&mut self`. So a
  load in `record` does not compile, where it would decode a file in the middle of a frame, and
  again in each. The host's `build` closure gives it, in place of today's `&mut Ui`; Darkroom's
  checkerboard, loaded as it first records, loads there. Not `Clone`, or a clone would open the
  record again. Refused: a handle from `Window`, which the record reads; a third parameter of each
  hook, as GPUI's `App`.
- **A widget that opens with the focus says so**: `Configure::autofocus(true)`, for the frame it
  first shows, as HTML's `autofocus`
  ([spec](https://html.spec.whatwg.org/multipage/interaction.html#the-autofocus-attribute)). It
  takes the place of `if response.opened { ui.set_focus(..) }`, and `opened` leaves the public API.

### Types and names

- **The lasting half is named `Window`** (T9), as GPUI's, which "holds the state for a specific
  window" ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). It carries its
  token, so the hooks need none beside it. The winit host's private `Window` becomes `NativeWindow`.
  Refused: `Context`, which names no owner and is `std::task`'s too; `WindowCtx`, a context of what
  is the window itself.
- **`Ui` derefs to its `Window` for reading alone**, with no `DerefMut`: a write is a method of the
  recorder. Makepad's `Cx2d` derefs to its `Cx` so, though mutably
  ([`cx_2d.rs`](https://github.com/makepad/makepad/blob/main/draw/src/cx_2d.rs)). `request_relayout`
  and `tracked_size` need no panic, as only a record has them; `inspect`, which reads the last tree,
  goes to the hosts.
- **The compiler checks the action's type: `Ui<A>`**, as iced's `Element<'a, Message>`. An app names
  it once, in an alias. Refused: a check as the row is made, which finds the mistake only when the
  widget first shows; Makepad's actions are a `Box<dyn ActionTrait>` its reader casts
  ([`action.rs`](https://github.com/makepad/makepad/blob/main/platform/src/action.rs)).
- **What names no `A` is a type of its own below, `Recorder` and `UiCommands`**, which `&mut Ui<A>`
  and `&mut Commands<A>` coerce to. So a widget without a body compiles once, in palantir; only what
  runs a caller's body names `A`, about 40 signatures, each generic over the body already. GPUI's
  `Context<'a, T>` derefs to its `App` so
  ([`context.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/app/context.rs)). Refused: `A` on
  every widget, which compiles each again in each app.
- **`Ui` owns its `Window` between records too**, and the frame cycle lends each out by phase.
  Refused: a `Ui<'w, A>` that borrows the `Window` for one record, which writes `Ui<'_, _>` in each
  helper and adds a pointer to each read. `Harness::ui_mut` and `OffscreenHost::ui_mut` go; both
  hand out a `&Window` and take commands.
- **`Ui` has no default for `A`**, so a helper that forgets it says so at its own line. Refused:
  `Ui<A = Infallible>`, where `&mut Ui` in a helper means a type no app has.
- **`with_state` and `with_singleton` are a sealed trait's**, for `Recorder` and `Ui<A>`, so the
  body gets back the type it was called on and may go on recording. Every other method is inherent,
  on one type. Cost: an import. Refused: one on each type, two homes for one method.
- **One response, `Response<E>`**, whose event type says which rows it has: `on_change` on a button
  does not compile. It takes the place of `ValueResponse`, `TextEditResponse`,
  `EditableLabelResponse`, `OverlayResponse`, `TabStripResponse`, `TabbedViewResponse`,
  `ExpanderResponse` and `TooltipResponse`. A level such as whether a label is being edited is a
  read by id, as `Menu::is_open` and `Scroll::offset` are. Refused: a struct for each widget, each
  with its own fields for the same edges.
- **What types do not hold is short.** Two widgets with one id, and a wrong `skip_record`, panic. An
  action whose target is gone is `update`'s to drop. A `Cell` in the app still changes under
  `&self`, which only its author can refuse.
- **`Action` is the app's word**: palantir's own `Action`, a step the driver plays, becomes
  `PlayStep`, beside its `PlayError`.

### Rows

- **A row is a widget's id, an edge and a closure**, made by the record and kept until the next, as
  the tree is, over paint-only frames too. An edge meets the rows of the frame on screen, as GPUI
  calls the listeners of its `rendered_frame`
  ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). So an action means what
  the person saw, and `update` checks that its target still exists.
- **The closure hangs on the response, not on the builder.** The response has the id, so every
  widget takes one, a custom one too, and `if button.show(ui).clicked() { push(x) }` becomes
  `button.show(ui).on_click(ui, |_| x)` in the same place. Refused: a setter on each builder, a type
  parameter or a box on each widget.
- **A closure, not a value.** It runs only when hit, so an action may own a `String` and a frame
  builds none. iced has both, `on_press` and `on_press_with`, the second for a message slow to make
  ([`button.rs`](https://github.com/iced-rs/iced/blob/master/widget/src/button.rs)). It is
  `'static`: it takes ids, never a borrow of the app.
- **Closures of one type share one `Vec`**, found by `TypeId` as `TypedStores` finds a widget's
  state, so a warm frame allocates nothing and no `unsafe` is needed. A spike on a laptop, 1000 rows
  of 40 closure types: 2.9 ns a row, 8.6 ns with a `Box` each, 0.12 µs to find the last row.
- **A key row keeps the place it was recorded at**, its `KeyReader`, as a press is granted by plane
  and scope. Refused: the id of the focused widget alone, which lets a chord through a modal.
- **A closure always gives an action.** One that means nothing here is an action `update` drops.
  Refused: a closure that gives an `Option<A>`, as each row would spell `Some`.
- **Several rows for one id and edge all run, in record order**, as two reads of one click both see
  it today. A disabled widget's rows do not, as `pointer_actions` skips it.

### Edges and levels

- **Input that decides is an action; input that only draws is a read of the record.** A click, a
  drag's step, a chord, a changed value reach `update` alone. Hovered, held, focused, the pointer's
  place, the modifiers are read in the record, for a look, as CSS's `:hover` and the `Status` iced
  hands a style.
- **An action carries the input around it**: the modifiers, the pointer's place, the drop target. So
  `Window` has no `pointer_pos`, `modifiers` or `key_held`: `update` would read them as the frame
  ends, not as the click came. A hover or a focus that matters to the app is `on_hover` and
  `on_focus`, a key held `on_key` and `on_key_release`.
- **Where things are stays a read of `Window`**: a rect, a scroll's offset, the window's geometry. A
  rubber band or a wire that snaps needs the rects of widgets no event names, as a DOM handler
  measures a node. Refused: a rect by a command and an action, as iced's operations, a round for
  each number.
- **`clicked()` and the other edge reads go, and so do the `&mut` values** (`Checkbox::new(&mut
  bool)`). Refused: keeping both, which leaves small apps their `if clicked()` at the cost of two
  ways for each widget and of the second pass, which only the reads need.
- **The edges are kept in the order the queue admits them.** `Save` then a click on `Delete` in one
  frame reach `update` so, and a queue that flushes hides none (T8). Moves and scrolls stay one sum
  a frame, at the place of the last. The list is bounded by the queue's `MAX_HELD` and the rows an
  edge meets.
- **palantir's own looks still read a press edge**, as a ripple starts at its point (`PressEdge`).
  It stays crate-private.
- **Rows and level reads are the wake list.** An event that meets no row and moves nothing the
  record read starts no frame. The edge half of `Watches` goes, and `InputPolicy` with it: what it
  names raw input for is an `on_pointer` row. The level half stays, as a key held is watched by the
  read of it.

### Widgets

- **A widget has an update of its own, `Behavior`**, run before its rows. One mechanism serves a
  value, a widget's own state and an activation key. As iced's `Widget::update(&mut self, tree,
  event, .., shell)`, with the widget's state in the tree and its messages in the shell
  ([`button.rs`](https://github.com/iced-rs/iced/blob/master/widget/src/button.rs)). Masonry keeps
  the widget's part and the app's apart as well: `on_pointer_event` changes the widget, and what it
  hands `submit_action` goes to the app
  ([`button.rs`](https://github.com/linebender/xilem/blob/main/masonry/src/widgets/button.rs)).
  Refused: a closure beside a rule for values, two mechanisms for one moment.
- **A behavior names its state and its event as types**, so it is handed its own state and no other.
  Another widget's is `change_state`, which needs that state's type, private to its widget: `Menu`
  opens a menu by `Menu::open`. While it is lent, a read of the same state by id panics. Refused: a
  context with `with_state`, through which a behavior reaches any widget.
- **A behavior runs once for each edge that reaches it**, in the order of the edges: `WidgetInput`
  is an enum, in the types the rows hand over, as iced and Masonry hand a widget one event. Moves
  and scrolls are one sum already. Refused: one run a frame with all its input, a struct whose
  fields mostly hold nothing and say no order.
- **A value's type is the one bound**: `Slider<T>` over a sealed trait for `f32`, `f64`, `i32` and
  `i64`, as egui's `Numeric`, converted at the edge so one body compiles. `BoundNum` goes.
- **A choice hands over the option itself**, so `T: Clone + 'static` for `ComboBox` and
  `RadioGroup`. Refused: an index, which the app has to look up in a list that may have changed.
- **A text field edits a draft of its own** and follows its value while nothing is typed, as
  `TextEdit::buffered` does now, which becomes the only way. Its event carries
  no text and its rows borrow the draft, so a key in a long text copies nothing.
- **A splitter's size comes a frame after its drag**, as now: only layout knows the floor its
  content sets. The divider itself follows the pointer at once.
- **`Response::closes_overlay(ui)` makes a click close the overlay recording now**, in place of
  `Ui::close_overlay`, which reads the click in the record. The overlay's own `on_close` tells
  the app.
- **`withdraw_input_scope` goes** (T6). An overlay closes ahead of the record, so the record is
  without it and the next event meets that.

### The app

- **`update` runs in each frame that may record, with an empty list too**, so what a worker or
  the host handed over is taken there, and in the frame a window records to follow another.
  `App::update` was removed because each read was written twice, apart from its widget; here the
  read stays at the widget and only its meaning moves.
- **Input that comes before a window's first frame waits for it.** `update` runs with an empty list,
  then the warmup's record and the frame's. So setup has one place, and no early event meets the
  warmup's discarded rows. Refused: `update` twice in a cold frame.
- **A close request with a row asks the app; one without closes the window.** Where the app answers
  with no `close_window`, the window comes to the front, as `keep_open` does today. As iced's
  `exit_on_close_request(false)` with `close_requests`. `close_requested`, `keep_open` and
  `request_close` go: a Quit in a menu gives the same action.
- **A screenshot is a command with a closure**, whose image comes back as an action, as iced's
  `window::screenshot`.
- **`commands.skip_record()` skips the record**, if every round asked so, no behavior and no other
  command ran, no hover, press, focus or watched level moved, and no repaint, animation or change of
  scheme is due. The other windows then do not follow either. An app that never calls it is always
  right. A harness records anyway and panics where the cascade's key or the damage differs, so a
  wrong skip fails a test. Refused: a value `update` returns, which each app writes for a gain few
  need; the app asking for each record, as GPUI's `notify`, where a forgotten call is a stale
  window. Cost: a click seldom skips, as the release changes the button's look; a refused chord
  does.
- **A closure is still an app**, a `Fn(&mut Ui<Infallible>)` with the stock settings, so a row in it
  does not compile.
- **A harness is `Harness<A>`** and `Harness::take_actions()` hands the list over, as a test's
  closure has no `update`. Its constructors give `Harness<Infallible>`, as `HashMap::new` settles
  the hasher, and `HarnessBuilder::actions::<A>()` sets another.
- **An app with an enum for each pane wraps it in the closure**,
  `move |_| Action::Pane(pane, PaneAction::Fit)`. Refused: a `map` over a subtree, as iced's
  `Element::map`, which needs the subtree as a value.

## What it opens

- **An action log**: a test, the driver or a replay sends `Action::Delete(id)` with no pixel aimed.
- **AccessKit**: a node states the actions it supports, and a request names a node and an action
  ([`ActionRequest`](https://docs.rs/accesskit/latest/accesskit/struct.ActionRequest.html)), which
  is a row.
- **One inbox**: a worker's result as an action, as Makepad's `Cx::post_action`.

## Cost

- **palantir's API stops being immediate mode on its input side.** A form of 40 fields needs 40
  cases, or one with a field id.
- **The port is wide.** About 290 functions in palantir, 550 in the showcases and 220 in Darkroom
  take a `Ui` today. Lines that read an edge: about 140 in the widgets, 190 in the two showcases,
  100 in Darkroom, 500 in palantir's tests. Lines that bind a `&mut`: 330 of palantir's tests, 145
  in the showcases, 13 in Darkroom.
- **[The rich text editor's proposal](rich-text-editor.md) changes with it**: `TextEditor::new(&mut
  doc)` takes `&doc` and hands over its transaction.

## Steps

**A widget moves whole**, with its behavior, its rows, its tests and every place that uses it, so no
widget has two ways at any time. Until step 13 an edge that met a row asks for no second pass, and
one that met none works as today. Each step ends green, with `docs/API_SURFACE.md` regenerated.

1. **Renames**: the winit host's `Window` to `NativeWindow`, the driver's `Action` to `PlayStep`.
2. **`Assets`, `Frame` and `WindowSettings`** (T10): the loads move to the app, themes load, the
   setters go. Test: a changed scale and scheme show in the frame that states them. A
   `compile_fail` doctest each for a widget ahead of `begin` and a second `begin`.
3. **`Window` out of `Ui`** (T9): the fields and the reads move verbatim, `with_state` becomes the
   trait's, `App::record` loses its token. The phase panics and their tests go; writes stay on `Ui`
   until `Commands` takes them. No other change in behavior.
4. **The order of edges** (T8): `FrameEdges` in `Input`; input ahead of the first frame waits.
   Tests: a chord and a click in one frame keep their order; a flush of two presses gives both.
5. **`Ui<A>` over `Recorder`**: `App::Action`; widgets without a body take a `Recorder`. No change
   in behavior.
6. **The table**: `update`, `ActionTable`, `Behavior`, `Response<E>`, `Commands`; the rows of `Ui`'s
   keys and the close request, with `OpenEdit`; buttons and menu rows, with their activation keys,
   `closes_overlay` and `autofocus`; the harness's check and `take_actions`. `commit_edit` marks the
   field, as `request_commit` does, until step 10 gives the field its behavior. Tests: each row
   meets exactly its edge; a chord under a modal does not; a disabled widget gives nothing; a click
   records once; commands run in order, and a `send` in each round stops at 8; a skip records
   nothing, and a wrong one panics in a harness. `compile_fail` doctests: a row of another type,
   `on_change` on a button, a row that borrows the app.
7. **Darkroom's commands, menus and buttons.** Its `Requests` queue drains in `update`. Then
   `integration/editor_frame` is measured, with a click added. **Here you decide whether to go on**;
   steps 1 to 4 are worth having either way.
8. **Overlays** (T6): `Popup`, `Modal`, the context menu, the menu bar. `withdraw_input_scope` goes.
   Test: a click that closes a menu, and one after it on what was beneath, both land.
9. **Values** (T2): the toggles, `RadioGroup`, `ComboBox`, `Slider`, `DragValue` but its editor, the
   color widgets, `Splitter`, `Expander`. Tests: text recorded ahead of a slider shows the new
   value in the frame of the move; two arrow keys in one frame move it two steps.
10. **Text** (T7): `TextEdit`, `EditableLabel`, `DragValue`'s editor, `commit_edit`. Darkroom's
    `HeldAsk` goes. Tests: a save chord in an open field saves what was typed, a zoom chord leaves
    it open; a paste, then a letter, land in that order.
11. **Containers**: `TabbedView`, the dock, `Scroll`. Test: each `DockOperation` a drag gives.
12. **Streams** (T3): `on_drag`, `on_scroll`, `on_pointer`; Darkroom's canvas gestures. Test: a wire
    is on its port in the frame the port moves.
13. **The old way goes** (T1, T4, T5): the edges of `Response`, `Ui`'s edge reads, `RecordPass`, the
    second pass for an action, the edge half of `Watches`, `InputPolicy`; `record` takes `&self`.
    `README.md`, `AGENTS.md` and the doc comments that refuse handlers and `App::update` say the new
    way; the decisions here move to `src/ui/AGENTS.md` and `src/widgets/AGENTS.md`, and this file
    goes.

## Open

Nothing. The next call is yours at step 7.
