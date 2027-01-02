# Actions

How what a person does reaches the app: as a list of its own enum, ahead of the record, which then
runs once and only shows.

| | the app | the window | a widget's state | hands over |
|---|---|---|---|---|
| a widget's handler | not seen | `&Window` | `&mut State`, its own | events, `UiCommands` |
| `App::update` | `&mut self` | `&Window` | not seen | `Commands` |
| `App::record` | `&self` | `&mut Ui` | through its widget | settings, the tree, its rows |

A frame hands each edge, in order, to the edge's rows, then to its widget's handler and the rows of
each event it made; then `update` takes the list and its commands run; then the record, layout and
cascade.

## Who writes what

- **`update` writes the app and reads the window; the record writes the window and reads the app.**
  `&mut self` with `&Window`, then `&self` with `&mut Ui`: the borrows say the rule, so breaking it
  does not compile. As iced's `update(&mut State, Message) -> Task` and `view(&State)`
  ([`application.rs`](https://github.com/iced-rs/iced/blob/master/src/application.rs)), and as React
  asks a render to be pure ([keeping components
  pure](https://react.dev/learn/keeping-components-pure)). Refused: one `&mut Window` for both, with
  which `update` changes what the record is about to write; a panic out of phase, as GPUI's in debug
  builds.
- **What `update` wants done to the window is a command**, carried out in order after it returns. A
  focus, a menu opened from a shortcut, a scroll to a row, a window: each is a widget's or the
  host's state, which has one writer, palantir. As iced's `Task` and Bevy's `Commands`
  ([docs](https://docs.rs/bevy_ecs/latest/bevy_ecs/system/struct.Commands.html)). Refused:
  `Window::set_focus`, a write to the record's side from `update`; the focus as a field of the app
  the record reads, as SwiftUI's
  [`@FocusState`](https://developer.apple.com/documentation/swiftui/focusstate), two owners of one
  focus.
- **A handler's commands are carried out as it returns, `update`'s as `update` does.** So the edge
  after a paste, or after a focus a widget moved, meets what they left.
- **Commands go to an out-param, not a return value.** The list is kept, so a frame allocates
  nothing. Refused: iced's returned `Task`, a boxed stream.
- **What a command brings back is an action, in the same frame**: the commit of a field a `focus`
  leaves, a pasted text, a `send`. The rounds of a frame are bounded, then the rest takes the next
  one, and a run of such frames is a loop for `LoopPolicy`, as Masonry runs its passes again to a
  static limit ([pass
  system](https://github.com/linebender/xilem/blob/main/masonry_core/src/doc/pass_system.md)).
- **The clipboard is written and read by command**, and what is read comes back: to an app as an
  action, to a field as `Pasted`, from its chord and its menu alike. As the DOM's paste event brings
  its
  [`clipboardData`](https://developer.mozilla.org/en-US/docs/Web/API/ClipboardEvent/clipboardData).
  Refused: a handle from `Window`, with which a record could wait on another program.
- **What a command may fail at comes back with it**, so no failure is a line in the log alone. An
  empty clipboard is no failure: it is a normal answer to a paste, `Ok(None)`.
- **Opening a window is the app's alone.** Its answer is an action, so it sits on `Commands` and not
  on the `UiCommands` a widget's handler gets. The ask carries its answer, so a window that is open,
  taken back or refused is told once, in a later frame. Refused: an open without an answer on
  `UiCommands`, a second route that fails unheard.
- **`record` takes `&self`**, the other half of the rule: with `&mut self` nothing would hold the
  record off the app. A cache a record fills is a widget's state or the `update`'s. A harness
  takes a `FnMut`, which it holds in a cell. Refused: `&mut self`, as
  GPUI's `render`, which lets a second record change the app twice.
- **A window's settings are the one way to its `Ui`**: theme, scale, preferences, vsync, handed to
  `Frame::begin`, which takes the frame. So a widget ahead of the settings, or settings said twice,
  does not compile. Each record states them anew, so they are a function of the app's state, and the
  frame that changes one shows it. Refused: a hook of its own, as iced's `theme` and `scale_factor`,
  a second function of the same state; `ui.settings(..)`, whose order only a panic holds; a command,
  a second copy of what the app holds.
- **A theme is loaded, as an image is**: `Assets::load_theme(theme) -> Result<LoadedTheme,
  ThemeError>`, so no record can state one that names an effect nobody loaded.
- **What all windows share is `Assets`, which the app owns** and whose loads take `&mut self`. So a
  load in `record` does not compile, where it would decode a file in the middle of a frame, and
  again in each. The host's `build` closure gives it. Not `Clone`, or a clone would open the record
  again. Refused: a handle from `Window`, which the record reads; a third parameter of each hook, as
  GPUI's `App`.
- **A texture a widget computes is filled in its record**, by a `TexelSurface` in its state: nothing
  is read or decoded, and only a moved key or size fills. The fill is a plain fn of the key, so it
  cannot read what the key leaves out and miss a move of it. Refused: `Assets` in the record, for the
  reason above; a closure, which captures what the key does not hold.
- **A setting holds for the window whose record says it**, preferences and scale too, so nothing is
  written app-wide in the middle of a frame; an app says the same in each window.
- **What a record measures of itself stays in the window**, by `with_state`: a curve sampled from an
  animation, a mesh built anew, a theme made from a page's knobs.
- **What a record needs ready is readied in the update**: a page's state opened, what the clock
  moves, what it loads; the record reads all by reference. Refused: a default built in each record,
  which allocates; a `RefCell`, a write in the record again.

## Types

- **The lasting half is named `Window`**, as GPUI's, which "holds the state for a specific window"
  ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). It carries its token, so
  the hooks need none beside it. The winit host's own window is `NativeWindow`. Refused: `Context`,
  which names no owner and is `std::task`'s too; `WindowCtx`, a context of what is the window
  itself.
- **`Ui` derefs to its `Window` for reading alone**, with no `DerefMut`: a write is a method of the
  recorder. Makepad's `Cx2d` derefs to its `Cx` so, though mutably
  ([`cx_2d.rs`](https://github.com/makepad/makepad/blob/main/draw/src/cx_2d.rs)). A call out of
  phase does not compile, so none panics.
- **What a host, a test or an agent reads between two records is a `ShownFrame`**: the window, which
  says how a widget stands (`response_for`), and the widgets it holds (`inspect`). Refused:
  `inspect` on the recorder, whose record has cleared the widgets it reads; a `response_for` of its
  own beside the window's, as the two drifted apart once.
- **`Window::response_for` serves a widget's handler**, which gets a `Window` alone and has to know
  how its widget stands. An `update` reads the action instead, as the level a `Response` shows is one
  the edge has left by then.
- **The compiler checks the action's type: `Ui<A>`**, as iced's `Element<'a, Message>`. An app names
  it once, in an alias. Refused: a check as the row is made, which finds the mistake only when the
  widget first shows; Makepad's actions are a `Box<dyn ActionTrait>` its reader casts
  ([`action.rs`](https://github.com/makepad/makepad/blob/main/platform/src/action.rs)).
- **What names no `A` is a type of its own below, `Recorder` and `UiCommands`**, which `&mut Ui<A>`
  and `&mut Commands<A>` coerce to, as GPUI's `Context<'a, T>` derefs to its `App`. So a widget
  without a body compiles once, in palantir. Refused: `A` on every widget, which compiles each again
  in each app.
- **`Ui` owns its `Window` between records too**, and the frame cycle lends each out by phase.
  Refused: a `Ui<'w, A>` that borrows the `Window` for one record, which writes `Ui<'_, _>` in each
  helper and adds a pointer to each read. The harness and `OffscreenHost` hand out a `&Window` and
  take commands.
- **`Ui` has no default for `A`**, so a helper that forgets it says so at its own line. Refused:
  `Ui<A = Infallible>`, where `&mut Ui` in a helper means a type no app has.
- **What hands a record on to a body is a sealed trait's, `Recording`**, for `Recorder` and `Ui<A>`:
  `with_state`, `with_singleton`, `layer`. The body gets back the type it was called on, and a
  container's `show` is generic over it, as palantir's own widgets put a `Popup` or a `Scroll` in a
  bare `Recorder`. Every other method is inherent, on one type. Cost: an import, and `ui.recorder()`
  where code generic over it calls the rest. Refused: one on each type, two homes for one method.
- **A read inside a write takes a line of its own**: `let now = ui.now(); ui.request(now)`, as a
  borrow through `DerefMut` is not two-phase. `fmt!` binds its arguments first, so it is exempt.
  Refused: each method again on `Ui`, forwarding.
- **One response, `Response<E, R>`**, whose event type says which rows it has: `on_change` on a button
  does not compile. What the widget's body returned is its `inner`, and each row keeps it, so a
  container takes rows as a button does; a body that may not run gives an `Option`, and a closed
  menu's response is idle. Refused: egui's
  [`InnerResponse`](https://docs.rs/egui/latest/egui/struct.InnerResponse.html) around the two,
  which puts a `.response` ahead of every row of a container; an `Option` around the response of what
  is closed, whose rows then need a branch. A level such as whether a label is being edited is a read by id, as
  `Menu::is_open` and `Scroll::offset` are. Refused: a struct for each widget, each with its own
  fields for the same edges.
- **An event over a value says so by a trait**, `ValueEvent`, and one whose edit can end with
  nothing changed by `EndEvent`. So `on_change`, `on_commit` and `on_end` are written once, read
  alike on every widget, and take the event of an app's own widget too. Refused: an `impl` block of
  rows beside each event; one general row, which makes each use of a text field a `match`; an
  `Edit<String>` from a text field, which copies the text at every key.
- **What types do not hold is short.** A wrong `skip_record` panics. Two widgets with one id are
  told apart, logged and outlined, and panic only where the second resolved its id before the first
  recorded. An action whose target is gone is `update`'s to drop. A `Cell` in the app still changes
  under `&self`, which only its author can refuse.
- **What a command makes for a widget that is not there lasts one record.** Its state row goes after
  the next record, unless that record shows the widget or lends the row, so nothing waits to act on
  a widget of a later page. Refused: no row for an absent id, as an app may open a part in the same
  `update` that brings its page.
- **A `Leaf` refuses children**, with a panic in every build, as an HTML [void
  element](https://developer.mozilla.org/en-US/docs/Glossary/Void_element) "cannot have any child
  nodes". Refused: putting them nowhere, by which a child vanishes with nothing said; a scope type
  for a leaf's body, which copies every drawing call of `Recorder` onto a second type.
- **A page with an enum of its own records under a map**, `ui.map(Action::Page, |ui| …)`, so its rows
  name no app. As iced's
  [`Element::map`](https://docs.rs/iced_core/0.14.0/iced_core/struct.Element.html), but over the handle
  a body records through and not a value it returns, as The Composable Architecture scopes its
  [`Store`](https://github.com/pointfreeco/swift-composable-architecture/blob/main/Sources/ComposableArchitecture/Store.swift).
  Elm's [docs](https://github.com/elm/html/blob/master/src/Html.elm) say to pass things in as arguments
  first; here that is a closure at each row, which names the app again. Refused: a `map` on `Commands`
  too, for the few calls a page's `update` wraps by hand.
- **On its way out an action's type is checked as it runs**, into each map and into the app's list: a
  `Ui` of every action holds the same, so that `map` can lend it as another. The signature of `map`
  keeps the types together for an app. Refused: a `Ui<'_, A>` that borrows its recorder, with a typed
  store for each map. The compiler then checks all of it, and every helper of every app writes the
  lifetime.

## Rows and edges

- **A row is a widget's id, an edge and a closure**, made by the record and kept until the next, as
  the tree is, over paint-only frames too. An edge meets the rows of the frame on screen, as GPUI
  calls the listeners of its `rendered_frame`
  ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). So an action means what
  the person saw, and `update` checks that its target still exists.
- **The closure hangs on the response, not on the builder.** The response has the id, so every
  widget takes one, a custom one too. Refused: a setter on each builder, a type parameter or a box
  on each widget.
- **A row has its widget sense what it waits for**, and so do a tooltip and a menu's trigger, as
  Flutter's [`GestureDetector`](https://api.flutter.dev/flutter/widgets/GestureDetector-class.html)
  "attempts to recognize gestures that correspond to its non-null callbacks". The asks join the nodes
  once the record is done, so a row counts from ahead of its widget too. `sense` stays for a widget
  that keeps the pointer from what lies beneath, reads its input by a handler or its hover off the
  response, and for the part of the wheel an `on_scroll` takes. A
  viewport's row adds no wheel to what the viewport takes, else the row would keep it from the
  scroll around. Refused: a sense stated beside each
  row, without which the row is silent; a panic where the two disagree, by which each condition on a
  sense needs its twin on the row. Cost: a lookup a pointer row in each record, and `Sense::NONE`
  turns no row off. A row on the focus does not make its widget focusable: that puts a stop in the
  Tab order, which its author decides.
- **A closure, not a value.** It runs only when hit, so an action may own a `String` and a frame
  builds none. iced has both, `on_press` and `on_press_with`, the second for a message slow to make
  ([`button.rs`](https://github.com/iced-rs/iced/blob/master/widget/src/button.rs)). It is
  `'static`: it takes ids, never a borrow of the app. Refused: a row that takes the action itself
  beside one that takes a closure, two forms of each row, and an action that has to be `Clone`.
- **Closures of one type share one `Vec`**, found by `TypeId` as `TypeSlots` finds a widget's
  state, so a warm frame allocates nothing and no `unsafe` is needed. Refused: a `Box` a row, three
  times as slow to make.
- **An event route names the type of its events**, beside the widget that makes them, as GPUI keeps a
  `TypeId` with each listener ([`app.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/app.rs)): one
  widget may make several, and a taker of another type does not run. Refused: the widget alone, so
  that each taker tries a downcast and drops a wrong type in silence.
- **A key row keeps the place it was recorded at**, its `KeyReader`, as a press is granted by plane
  and scope. Refused: the id of the focused widget alone, which lets a chord through a modal.
- **A text row hands its closure a `String`**, so a case of the action's enum is the closure:
  `.on_change(ui, Edit::Name)`, as iced's
  [`on_input`](https://docs.rs/iced/latest/iced/widget/text_input/struct.TextInput.html#method.on_input).
  Refused: a `&str`, which each app copies itself. Cost: a copy an edit, for a closure that only
  reads.
- **What comes to a row or a handler is one enum, `Came`**, as iced hands a widget one
  [`Event`](https://docs.rs/crate/iced_core/0.14.0/source/src/event.rs), and only an event a widget
  made has its type erased, an `ErasedEvent`, as an app picks it. A read of the wrong kind panics, in
  the one method of `Came` for each kind. Refused: a click and a key erased too, a cast where
  palantir knows the type; an enum of all events, which an app's own widget cannot join.
- **A row's closure goes in one that reads what came**, written in the method that makes the row.
  Refused: the app's closure beside a plain `fn` that reads for it, one for each store. A store is
  found by the closure's type, and `.on_change(ui, Some).on_commit(ui, Some)` gives two rows of one,
  so the second would read as the first.
- **A route is what it waits for, where it was recorded, and one `Taker`**, and the dispatcher has
  one way to give. The pairs that can meet are one table in `Route::new`, debug-asserted as the
  record makes the route. Refused: an enum of takers for each kind of edge, which has the compiler
  hold the table, for four enums and a loop of the dispatcher for each.
- **What a handler waits for is an enum of its own, `On`**, each case one a widget of an app's can
  use. Refused: one enum with what a route waits for, which shows an app the cases that panic in its
  hands.
- **A case for a field that holds an edit waits for an app that needs it.** Core goes by the focus
  and the topmost overlay to find the field whose edit a command ends, and only an app's own field
  under two overlays that both block is missed.
- **A handler is made on the whole's `Response`**, so the compiler holds it to the events of the
  whole; a widget known by its id alone gets one through `response_for(id).making()`. Refused: a
  call of the recorder that takes the id, where a wrong event type loses the event with no word.
- **A handler has two shapes, over input and over an event.** Refused: one, generic over what it
  takes, which needs a trait with a lifetime of its own to name `WidgetInput<'_>`.
- **The rows of an edge run ahead of the widget's handler**, though the handler is recorded first: a
  click is the app's before the widget's answer to it.
- **The events of a run leave their store while they are handed on**, and go back empty for the next
  run to fill, so a whole takes a kind of event it also makes, one in another at any depth. Refused:
  an event passed on by its place in the store, whose next run clears it: a widget in one of its own
  kind would panic or read another event.
- **No code is kept but what the next edges need, and all of it is.** Refused: a record for each
  edge with nothing drawn, as Unity's IMGUI
  ([`OnGUI`](https://docs.unity3d.com/ScriptReference/MonoBehaviour.OnGUI.html)), with which an edge
  meets the app of now and not the one on the screen, and a click after a scroll in one frame may
  find its row gone; a widget as an object with an `on_event` method, as Masonry and GTK, a trait
  and a box for each.
- **A change of a widget's state by command is a `Box<dyn FnOnce>`**, one for each `Menu::open` or
  `Scroll::scroll_to` and none for a frame, as Masonry's
  [`mutate_later`](https://docs.rs/crate/masonry_core/latest/source/src/core/contexts.rs). Refused:
  an enum of the changes, which names every widget in `ui`; a store for each closure type, more
  machinery for a rare call.
- **A row's closure has a name for its shape**, `impl ToAction<Click, A>`: a trait over the `Fn` it
  stands for, with one blanket impl, as stable Rust has no alias for a bound
  ([RFC 1733](https://rust-lang.github.io/rfcs/1733-trait-alias.html)). Refused: a name for a
  short closure of one place, or for a body, `FnOnce(&mut U) -> R`, which reads as itself.
- **Each row takes a closure of one argument**, `|()|` where its edge says no more than that it
  came, as a key's release or a close request. Refused: `||` for those, a second shape of row.
- **A closure gives the action itself.** Refused: one that gives an `Into` of it, from which the
  compiler cannot infer a closure's type at every call.
- **A closure always gives an action.** One that means nothing here is an action `update` drops.
  Refused: a closure that gives an `Option<A>`, as each row would spell `Some`.
- **Several rows for one id and edge all run, in record order**, as listeners do on the web. A
  disabled widget's rows do not.
- **Input that decides is an action; input that only draws is a read of the record.** A click, a
  drag's step, a chord, a changed value reach `update` alone. Hovered, held, focused, the pointer's
  place, the modifiers are read in the record, for a look, as CSS's `:hover` and the `Status` iced
  hands a style.
- **An action carries the input around it**: the modifiers, the pointer's place, the drop target. So
  `Window` has no `pointer_pos`, `modifiers` or `is_key_held`: `update` would read them as the frame
  ends, not as the click came. A hover or a focus that matters to the app is `on_hover` and
  `on_focus`, a key held `on_key` and `on_key_release`.
- **Where things are stays a read of `Window`**: a rect, a scroll's offset, the window's geometry. A
  rubber band or a wire that snaps needs the rects of widgets no event names, as a DOM handler
  measures a node. Refused: a rect by a command and an action, as iced's operations, a round for
  each number.
- **A record reads no edge and binds no `&mut` value.** Refused: `if button.clicked()` and
  `Checkbox::new(&mut bool)` beside the rows, two ways for each widget and a second record of each
  frame with an edge; a derive that writes the cases, whose attributes are more to learn than the
  enum is to write. Cost: a form of 40 fields needs 40 cases, or one with a field id.
- **The edges are kept in the order the queue admits them.** `Save` then a click on `Delete` in one
  frame reach `update` so, and a queue that flushes hides none. Moves and scrolls stay one sum a
  frame, at the place of the last. The list is bounded by the queue's `MAX_HELD`.
- **palantir's own looks still read a press edge**, as a ripple starts at its point (`PressEdge`).
  It stays crate-private.
- **A drag steps when what lies under it changes**, with the pointer still: the layout moved the
  drop target, or a modifier went down or up. As a browser sends the boundary events of a pointer
  over a changed page
  ([Chromium](https://chromium.googlesource.com/chromium/src/+/c0b6b772d6cb21316b846edabfc77127678a00d2)).
  Refused: the app reading the drop target as it records, which writes in the record.
- **Rows and level reads are the wake list.** An event that meets no row and moves nothing the
  record read starts no frame. The input asks the rows (`Listens`), so it keeps no list of its own.
  A row a press matches counts wherever the press is granted, which the dispatch decides, and an
  open overlay's own handler for each key granted to it. Refused: a policy that wakes on every
  event; `on_keys` with a mask of what wakes it, as it takes every press.
- **What a widget had begun ends at the rows it had**: a drag, the focus and the hover of a widget
  the record left out, as this record has no row for them. Its actions come in the next frame.
- **Input that comes before a window's first frame waits for it**, but where the pointer is and the
  modifiers held, which no frame has to have shown. `update` runs with an empty list, then the
  warmup's record and the frame's. So setup has one place, and no early event meets the warmup's
  discarded rows. Refused: `update` twice in a cold frame.

## The frame

- **`update` runs in each frame that may record, with an empty list too**, so what a worker or the
  host handed over is taken there, and in the frame a window records to follow another.
- **A close request with a row asks the app; one without closes the window.** Where the app answers
  with no `close_window`, the window comes to the front. As iced's `exit_on_close_request(false)`
  with `close_requests`. A Quit in a menu gives the same action, and `close_window` closes with no
  question.
- **A Quit closes each window by command, the one with unsaved work by its question.** Cost: a
  window asked from another no longer comes to the front.
- **A screenshot is a command with a closure**, whose image comes back as an action, as iced's
  `window::screenshot`. Each ask is an image of its own, also of a region asked twice.
- **`commands.skip_record()` skips the record**, if every round asked so and nothing else is due. An
  app that never calls it is always right. A harness records anyway and panics where the cascade's
  key or the damage differs, so a wrong skip fails a test. Refused: a value `update` returns, which
  each app writes for a gain few need; the app asking for each record, as GPUI's `notify`, where a
  forgotten call is a stale window. Cost: a click seldom skips, as the release changes the button's
  look.

# Preferences

How a person's and a system's reductions reach a frame.

- **Reduced motion, transparency and power are preferences of a window's settings**, each the
  system's answer unless the app picks one, as the color scheme is; all of them, the frame rate
  among them, are one `UiPreferences`, said whole. Reduced motion snaps transitions and
  stops decorative motion, an animation its author marks essential running on; reduced
  transparency draws each material's box as a plain box of its fallback, with no capture, blur or
  effect, as WinUI's acrylic turns into its fallback color
  ([acrylic](https://learn.microsoft.com/windows/apps/design/style/acrylic)).
  Refused: switches in the `Theme`, a person's choice in a theme file that a transition blends.
- **Reduced power follows the OS power-saver mode**, a mode the person sets, so the system
  decides it. Facts and sources: "Power saving" in
  `docs/research/2026-10-31-system-preferences.md`. Refused: "on battery" alone, which overrides
  a person who chose no saver mode; a palantir battery threshold, a rule the person never set.
- **Reduced power turns transparency off, reduces the frame rate and snaps transitions**, a pick
  by hand winning; paint loops run on at the reduced rate, as a loop shows what the content is.
  Refused: reduced motion under power, which stops a loop a person needs.
- **A reduced frame rate is at most 30 Hz of the panel's nominal rate, on whole refresh
  periods**, input frames included, so each frame lands on a vsync, as WebKit in Low Power Mode
  ([WebKit bug 215745](https://bugs.webkit.org/show_bug.cgi?id=215745)); every host holds every
  cause of a frame to it. Refused: decorative motion alone, which saves nothing on an input frame.
- **The frame rate is a preference of its own, which follows reduced power by default**, so an
  app whose motion must stay smooth picks full and keeps the rest of reduced power, as a native
  app picks its rate (`CADisplayLink.preferredFrameRateRange`, `Surface.setFrameRate`). Refused: a
  cap the app cannot lift, as a browser imposes; full power as the only way to lift it.

# The parts of a window

What a window is made of, and which part answers for what.

- **`ui`'s submodules import only those to their left** (`internals::module_order` holds them):

  ```text
  {edit_end, frame_cause, loop_policy, overlay_close, overlay_stack, record_pass,
   resolved_preferences, ui_preferences}
    → {end_event, frame_asks, frame_report, host_facts, resources, window_settings}
    → {window, assets} → {commands, value_event} → routing
    → {recorder, recorder_parts, added_shape, layer_scope, layout_reads, rows, handling, Ui,
       frame, app, shown_frame, inspected_widget, frame_stats_readout}
  ```

  What records is the one group whose files name each other: a recorder, its handles and its `Ui`
  are one concept.
- **`routing` knows the window and no record, no app and no frame.** It holds all from an edge to
  an action: the routes, the handlers, the rows and the `Dispatcher`. The app's half, its `update`
  and what that asks for, is `UpdateRounds`, which is lent the dispatcher. Refused: one of the two
  inside the other, with which each call of the frame to the inner one needs a method that only
  hands on.
- **What a record asks is a value it leaves behind** (`FrameAsks`), read once as the frame closes. A
  warmup's is dropped, so it takes nobody else's ask with it. Refused: a reset before each pass,
  which holds for one order of calls.
- **What a record routed is one value, handed over whole** (`Routes`, the closures of its rows with
  it). The recorder and the dispatcher each hold one, and a record ends with a swap, so the recorder
  then has what the screen showed before, which is read once more for what the record ended. As GPUI
  keeps a `rendered_frame` and a `next_frame`
  ([window.rs](https://docs.rs/gpui/0.2.1/src/gpui/window.rs.html)). Refused: the closures apart from
  the routes, two halves that each clear and swap has to keep together.
- **What a press goes by travels with it** (`PressRules`), as `Input` would keep a copy that falls
  behind the settings and the host's facts.

# Frames

Why a frame runs, and what may read one.

- **The schedule holds why a frame runs, the host when.** `FrameSchedule` keeps each reason through
  every frame a hidden or held window skips, and one frame takes them all. Refused: a cause on
  `FrameSpec`, which dies with a skipped frame.
- **The host states its own reasons, the schedule weighs them.** An event that is one window's own
  asks for a record, a change every window sees asks each to follow, and a frame leads the others
  unless a follow is its one cause. Refused: letting any frame that recorded lead, with which two
  spinner windows wake each other for ever; a moved baseline as a cause, with which windows that
  share one settings write would each lead the others.
- **An image update reaches every window at once**: a frame that rewrites or frees an image leads,
  even one that only follows. An app whose two windows each update an image in every record keeps
  both running; with one window it still goes idle. Refused: another window at its next frame, which
  leaves an idle one on the old picture.
- **A stale read of the last layout asks for a relayout, in one place** (`Recorder::tracked`): what
  a widget reads of the window is a named fn of its props, run again on the layout the pass made,
  and another answer records the frame again. An app's widget has the same. Flutter lays a viewport
  out again where `applyContentDimensions` returns false
  ([docs](https://api.flutter.dev/flutter/widgets/ScrollPosition/applyContentDimensions.html)).
  - An app that places a popup at a rect names the widget the rect came from (`Popup::beside`), and
    one that draws to a place it keeps tracks whether that place holds.
  - Refused: a method for each kind of read, which an app's widget cannot add to; clamping in the
    cascade, which leaves the state, the bars and the hit test on another offset; resolving an
    anchor in layout, as a trigger's screen rect holds the scroll and zoom the cascade works out
    after it; every read of `Response::layout_rect` tracked, with which a hit test records twice for
    nothing.
  - Cost: such a widget's first frame, and each frame of a drag that moves what it reads, records
    twice.
- **A read gives what the record draws from, not all it stands on.** A text field reads the view its
  text pans in, or only the width it wrapped the text in, so a resize of a single line, or of a
  multi-line field's height, records once. Where the text stands is the layout's. Refused: the
  text's offset kept by the field, a second answer to what the layout places, stale once the field
  takes another size.
- **The input method's caret is asked for in its widget's space, and the frame's own layout places
  it** (`Recorder::request_ime_area`), as Flutter gives the engine the caret beside the field's transform
  after layout
  ([`editable_text.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/editable_text.dart)).
  Refused: a surface rect from the widget, which stands where the layout before put it; a relayout
  where the widget moved, which records each frame of a scroll twice.
- **The input method serves the widget the keys go to, and no other**: an ask names the part the
  caret moves with, and the widget it is of is the focused one. Refused: the asker's word for it,
  with which each field has to check that it holds the keys before it asks.
- **A hover the layout moved takes the next frame, at most 8 in a row.** Flutter hit-tests every
  mouse again after a frame, as "all objects have potentially moved"
  ([`updateAllDevices`](https://api.flutter.dev/flutter/rendering/MouseTracker/updateAllDevices.html)).
  Refused: no bound, with which a widget that hides while hovered asks for ever; a second pass,
  inside which it would swing. Past 8, as a relayout carried so, it is a loop, which goes to the
  host's `LoopPolicy`.
- **An ask carries its cause** (`FrameCause`), the app's own with the line that made it, as egui's
  `RepaintCause` keeps
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)); a follow
  takes the cause of the frame it follows. A run of carried asks counts only the frames nothing
  drives, so a wake, a resize or a scroll starts the count again. Refused: a count of frames alone,
  which takes a long scroll under a still pointer for a loop.
- **A frame owes the next one where the focus it leaves is not the one its last pass read**, whoever
  moved it. Refused: comparing the focus around the settle alone, which misses an `autofocus`
  recorded after a widget that read it and counts one the settle takes back, for ever.
- **A debug mark goes with its flag, by one whole repaint.** The window knows what outline or dim
  its kept pixels carry, and discards its baseline once the flag is off. Refused: the marks in the
  damage baseline, which repaints whole when a flag turns on too, and so hides the partial frame
  the flag is there to show.
- **The record asks for the frames after it, `update` cannot**: a repaint asked says that what shows
  now moves with time, so what no longer records asks no more. As GPUI's
  [`request_animation_frame`](https://docs.rs/gpui/latest/gpui/struct.Window.html). Refused: a command
  of `update`, which would have to know what each window shows to stop a hidden spinner's frames;
  iced's [`window::frames`](https://docs.rs/iced/latest/iced/window/fn.frames.html), a subscription
  whose each frame is a message, an action with nothing to do for a view that only reads the clock.
- **Another pass is asked by what was read, never outright** (`Recorder::tracked`), by an app or by
  a widget of palantir's, so it comes only where the value moved. What only a recorded body tells,
  as a radio group's options, is a read of the widget's own state. Refused: a public
  `request_relayout`, as egui's `request_discard`, which asks whether or not anything moved; a call
  for a place drawn to, which asks outright for one not known.
- **A frame that runs the app drops the delayed repaints asked before it**; the app asks again in
  each record that still needs one, so a poll that asks in every record is one wake. egui resets
  its delay to `Duration::MAX` as a pass begins and keeps the least ask of the pass
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)). Refused:
  one-shot wakes with an ask of an absolute time in each app, which leaves the trap in the obvious
  call; replacing only an ask of the same delay, as two toasts of one second would lose the first.
- **An animation repaints its shape where the sampled value changed**, not at each of its steps, so a
  flat part of a curve costs no paint. An effect's time counts as a value.
- **A value in motion has the type of the value**, so a difference of two `Corners` is a `Corners`
  with negative radii, which only the animation sees. A wrong picture that comes of it reopens this.
  Refused: a motion type beside each value, as SwiftUI's
  [`animatableData`](https://developer.apple.com/documentation/swiftui/animatable), which every
  animated type and the derive would pay for, with no bug found that it mends.
- **What wakes a window is two times, not a queue**: the soonest ask of the last record, as the
  record it starts asks again, and the next step of what animates. Refused: a sorted list with
  merging and a cap, whose later entries nothing would read. Cost: two asks less than a refresh
  apart in one record may take two frames in place of one.
