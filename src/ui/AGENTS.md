# Actions

How what a person does reaches the app: as a list of its own enum, ahead of the record.

A frame hands each edge, in order, to the edge's rows, then to its widget's behavior and the rows of
each event that makes; then `App::update` takes the list and its commands run; then the record,
layout and cascade.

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
- **What a command brings back is an action, in the same frame**: the commit of a field a `focus`
  leaves, a pasted text, a `send`. `commit_edit` then `send(Land)` is for what comes from outside, a
  document the desktop hands over. At most 8 rounds a frame, then the rest takes the next one, and a
  run of such frames is a loop for `LoopPolicy`. Masonry runs its passes again the same way, to a
  static limit ([pass
  system](https://github.com/linebender/xilem/blob/main/masonry_core/src/doc/pass_system.md)).

## Rows and edges

- **A row is a widget's id, an edge and a closure**, made by the record and kept until the next, as
  the tree is, over paint-only frames too. An edge meets the rows of the frame on screen, as GPUI
  calls the listeners of its `rendered_frame`
  ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). So an action means what
  the person saw, and `update` checks that its target still exists.
- **The closure hangs on the response, not on the builder.** The response has the id, so every
  widget takes one, a custom one too. Refused: a setter on each builder, a type parameter or a box
  on each widget.
- **A closure, not a value.** It runs only when hit, so an action may own a `String` and a frame
  builds none. iced has both, `on_press` and `on_press_with`, the second for a message slow to make
  ([`button.rs`](https://github.com/iced-rs/iced/blob/master/widget/src/button.rs)). It is
  `'static`: it takes ids, never a borrow of the app.
- **Closures of one type share one `Vec`**, found by `TypeId` as `TypedStores` finds a widget's
  state, so a warm frame allocates nothing and no `unsafe` is needed. Refused: a `Box` a row, 8.6 ns
  against 2.9 to make one (1000 rows of 40 types, on a laptop, 2026-12-24).
- **A key row keeps the place it was recorded at**, its `KeyReader`, as a press is granted by plane
  and scope. Refused: the id of the focused widget alone, which lets a chord through a modal.
- **A closure always gives an action.** One that means nothing here is an action `update` drops.
  Refused: a closure that gives an `Option<A>`, as each row would spell `Some`.
- **Several rows for one id and edge all run, in record order**, as listeners do on the web. A
  disabled widget's rows do not.
- **An action carries the input around it**: the modifiers, the pointer's place, the drop target. So
  `Window` has no `pointer_pos`, `modifiers` or `key_held`: `update` would read them as the frame
  ends, not as the click came. A hover or a focus that matters to the app is `on_hover` and
  `on_focus`, a key held `on_key` and `on_key_release`.
- **Where things are stays a read of `Window`**: a rect, a scroll's offset, the window's geometry. A
  rubber band or a wire that snaps needs the rects of widgets no event names, as a DOM handler
  measures a node. Refused: a rect by a command and an action, as iced's operations, a round for
  each number.
- **The edges are kept in the order the queue admits them.** `Save` then a click on `Delete` in one
  frame reach `update` so, and a queue that flushes hides none. Moves and scrolls stay one sum a
  frame, at the place of the last. The list is bounded by the queue's `MAX_HELD`.
- **A drag steps when what lies under it changes**, with the pointer still: the layout moved the
  drop target, or a modifier went down or up. So a wire is on its port in the frame the port moves.
  As a browser sends the boundary events of a pointer over a changed page, the target worked out
  again ahead of the next frame
  ([Chromium](https://chromium.googlesource.com/chromium/src/+/c0b6b772d6cb21316b846edabfc77127678a00d2),
  [Mozilla](https://groups.google.com/a/mozilla.org/g/dev-platform/c/lg9nYOHlnTw)). Refused: the app
  reading the drop target as it records, which writes in the record.
- **What a widget had begun ends at the rows it had**: a drag, the focus and the hover of a widget
  the record left out, as this record has no row for them. Its actions come in the next frame.
- **Input that comes before a window's first frame waits for it**, but where the pointer is and the
  modifiers held, which no frame has to have shown. `update` runs with an empty list, then the
  warmup's record and the frame's. So setup has one place, and no early event meets the warmup's
  discarded rows. Refused: `update` twice in a cold frame.
- **One response, `Response<E>`**, whose event type says which rows it has: `on_event` on a button
  does not compile. A level is a read by id, as `Menu::is_open` and `Scroll::offset` are. Refused: a struct for each widget, each with its own
  fields for the same edges.
- **An app with an enum for each pane wraps it in the closure**, `move |_| Action::Pane(pane,
  PaneAction::Fit)`. Refused: a `map` over a subtree, as iced's `Element::map`, which needs the
  subtree as a value.

## The frame

- **`update` runs in each frame that may record, with an empty list too**, so what a worker or the
  host handed over is taken there, and in the frame a window records to follow another.
- **A close request with a row asks the app; one without closes the window.** Where the app answers
  with no `close_window`, the window comes to the front. As iced's `exit_on_close_request(false)`
  with `close_requests`. A Quit in a menu gives the same action, and `close_window` closes with no
  question.
- **A screenshot is a command with a closure**, whose image comes back as an action, as iced's
  `window::screenshot`. Each ask is an image of its own, also of a region asked twice.
- **`commands.skip_record()` skips the record**, if every round asked so, no behavior and no other
  command ran, no hover, press, focus or watched level moved, and no repaint, animation or change of
  scheme is due. The other windows then do not follow either. An app that never calls it is always
  right. A harness records anyway and panics where the cascade's key or the damage differs, so a
  wrong skip fails a test. Refused: a value `update` returns, which each app writes for a gain few
  need; the app asking for each record, as GPUI's `notify`, where a forgotten call is a stale
  window. Cost: a click seldom skips, as the release changes the button's look; a refused chord
  does.

# Types

What lasts between frames, and what records one.

- **The lasting half is named `Window`**, as GPUI's, which "holds the state for a specific window"
  ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). It carries its token, so
  the hooks need none beside it. The winit host's own window is `NativeWindow`. Refused: `Context`,
  which names no owner and is `std::task`'s too; `WindowCtx`, a context of what is the window
  itself.
- **`Ui` derefs to its `Window` for reading alone**, with no `DerefMut`: a write is a method of the
  recorder. Makepad's `Cx2d` derefs to its `Cx` so, though mutably
  ([`cx_2d.rs`](https://github.com/makepad/makepad/blob/main/draw/src/cx_2d.rs)).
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
- **`Ui` has no default for `A`**, so a helper that forgets it says so at its own line. Refused:
  `Ui<A = Infallible>`, where `&mut Ui` in a helper means a type no app has.
- **What hands a record on to a body is a sealed trait's, `Recording`**, for `Recorder` and `Ui<A>`:
  `with_state`, `with_singleton`, `layer`. The body gets back the type it was called on and may go
  on recording. A container's `show` is generic over it, not over `A`, as palantir's own widgets put
  a `Popup` or a `Scroll` in a bare `Recorder`. Every other method is inherent, on one type. Cost:
  an import. Refused: one on each type, two homes for one method.
- **A read inside a write takes a line of its own**: `let now = ui.now(); ui.request(now)`, as a
  borrow through `DerefMut` is not two-phase. `fmt!` binds its arguments first, so it is exempt.
  Refused: each method again on `Ui`, forwarding.

# Settings

How an app sets a window's look.

- **A window's settings are the one way to its `Ui`**: theme, scale, preferences, vsync, handed to
  `Frame::begin`, which takes the frame. So a widget ahead of the settings, or settings said twice,
  does not compile. Each record states them anew, so they are a function of the app's state, as the
  theme at the root of a Flutter tree
  ([`MaterialApp`](https://api.flutter.dev/flutter/material/MaterialApp/theme.html)). Layout and
  cascade read the scale after the record, so the frame that changes a setting shows it. All of it
  is per window. Refused: a hook of its own, as iced's `theme` and `scale_factor`, a second function
  of the same state; `ui.settings(..)`, whose order only a panic holds; a command, a second copy of
  what the app holds.
- **A setting holds for the window whose record says it**, preferences and scale too, so nothing is
  written app-wide in the middle of a frame; an app says the same in each window.
- **A theme is loaded, as an image is**: `Assets::load_theme(theme) -> Result<LoadedTheme,
  ThemeEffectError>`, so no record can state one that names an effect nobody loaded.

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

- **`WindowFrames` is a root over four parts that own their state**, `Dispatcher`, `Engines`,
  `FrameSchedule` and `Presenter`, and phases meet only there. As Flutter keeps its `BuildOwner`
  apart from the `PipelineOwner` that runs layout and paint
  ([docs](https://api.flutter.dev/flutter/rendering/PipelineOwner-class.html)). Refused: `impl`
  blocks with view structs over one wide struct, which Matsakis calls "a general, but extreme
  solution" beside a type factored out
  ([After NLL](https://smallcultfollowing.com/babysteps/blog/2018/11/01/after-nll-interprocedural-conflicts/));
  the layout's `Arranged` moved out of `Input`, which threads it through most of its methods.
- **What a record asks is a value it leaves behind** (`FrameAsks`), read once as the frame closes. A
  warmup's is dropped, so it takes nobody else's ask with it. Refused: a reset before each pass,
  which holds for one order of calls.
- **A record's rows are one value, handed over whole** (`RowMaps`), as GPUI's `next_frame` holds its
  listeners and is swapped in ([window.rs](https://docs.rs/gpui/0.2.1/src/gpui/window.rs.html)).
  Ours are lent buffers, as the rows before are read once more as the record ends.
- **Painting runs one way: host → frames → presenter → backend.** The host owns the backend, lends
  it for a frame and calls no window from it, as iced hands its renderer into `UserInterface::draw`
  ([docs](https://docs.rs/iced_runtime/latest/iced_runtime/user_interface/struct.UserInterface.html)).
  The presenter reads a recorded frame through `FinishedFrame` alone, which names each read.
- **What a press goes by travels with it** (`PressRules`), as `Input` would keep a copy that falls
  behind the settings and the host's facts.
- **A refused screenshot lands as its error, in its turn**, as one whose region the window shrank
  past does. A host that paints nothing answers none.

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
  both running; with one window it still goes idle. Refused: another window at its next frame,
  which leaves an idle one on the old picture; the images' epoch in `LoadEpochs`, with which an
  update in every record keeps even a single window running, as a font loaded each frame does.
- **A stale read of the last layout asks for a relayout, in one place** (`LayoutReads`): a scroll's
  clamp, an overlay's anchor, whether a tab strip's chips fit, the size a text field wraps for, a
  color texture is built at and a dock hands a tab's body, and the center of a widget something is
  drawn to are checked against the layout the pass made. Flutter does the same for a scroll, whose
  viewport is laid out again where `applyContentDimensions` returns false
  ([docs](https://api.flutter.dev/flutter/widgets/ScrollPosition/applyContentDimensions.html)).
  Refused: clamping in the cascade, which leaves the state, the bars and the hit test on another
  offset; resolving an anchor in layout, as a trigger's screen rect holds the scroll and zoom the
  cascade works out after it; a guess of the widget an app's own rect came from, which an app that
  places a popup at one names (`Popup::anchor_widget`) and one that draws from a size asks for
  (`Ui::tracked_size`), or draws to one's center says where it took it to be
  (`Recorder::expect_center`); every read of `Response::layout_rect` tracked, with which a hit test
  or a drag that reads one records twice for nothing; the frame after for it, which nothing asks for
  once the resize ends. Cost: such a widget's first frame, and each frame of a drag that resizes
  one, records twice.
- **The input method's caret is asked for in its widget's space, and the frame's own layout places
  it** (`Ui::request_ime_area`), as Flutter gives the engine the caret beside the field's transform
  after layout
  ([`editable_text.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/editable_text.dart)).
  Refused: a surface rect from the widget, which stands where the layout before put it; a relayout
  where the widget moved, which records each frame of a scroll twice.
- **A hover the layout moved takes the next frame, at most 8 in a row.** Flutter hit-tests every
  mouse again after a frame, as "all objects have potentially moved"
  ([`updateAllDevices`](https://api.flutter.dev/flutter/rendering/MouseTracker/updateAllDevices.html)).
  Refused: no bound, with which a widget that hides while hovered asks for ever; a second pass,
  inside which it would swing. Past 8, as a relayout carried so, it is a loop, which goes to the
  host's `LoopPolicy`.
- **An ask carries its cause** (`FrameCause`): a relayout or a hover carried from the frame before,
  the app's own ask with the line that made it, as egui's `RepaintCause` keeps
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)), or anything
  else; a follow takes the cause of the frame it follows, less the line. A run of carried asks
  counts only the frames nothing drives, so a wake, a resize or a scroll starts the count again, and
  two windows in one loop stop each other. Refused: a count of frames alone, which takes a long
  scroll under a still pointer for a loop, and leaves its last frame stale; a `None` variant, with
  which a window could be told to follow nothing; a carried frame that leads no window, as its record
  reads the new hover, which another window may show.
- **A frame owes the next one where the focus it leaves is not the one its last pass read**, whoever
  moved it. Refused: comparing the focus around the settle alone, which misses a `set_focus` after
  its widget recorded and counts one the settle takes back, for ever.
- **`Ui::inspect` inside a record panics**, as the pass has cleared the widgets it reads. Refused:
  an empty list, which reads as "no widgets"; a copy of the last frame's tree, memory and a copy a
  frame for a call nobody makes.
- **A debug mark goes with its flag, by one whole repaint.** The window knows what outline or dim
  its kept pixels carry, and discards its baseline once the flag is off. Refused: the marks in the
  damage baseline, which repaints whole when a flag turns on too, and so hides the partial frame
  the flag is there to show.
- **A frame that runs the app drops the delayed repaints asked before it**; the app asks again in
  each record that still needs one, so a poll that asks in every record is one wake. egui resets
  its delay to `Duration::MAX` as a pass begins and keeps the least ask of the pass
  ([`context.rs`](https://github.com/emilk/egui/blob/main/crates/egui/src/context.rs)). Refused:
  one-shot wakes with an ask of an absolute time in each app, which leaves the trap in the obvious
  call; replacing only an ask of the same delay, as two toasts of one second would lose the first.
- **An animation repaints its shape where the sampled value changed**, not at each of its steps, so a
  flat part of a curve costs no paint. An effect's time counts as a value.
- **What wakes a window is two times, not a queue**: the soonest ask of the last record, as the
  record it starts asks again, and the next step of what animates. Refused: a sorted list with
  merging and a cap, whose later entries nothing would read. Cost: two asks less than a refresh
  apart in one record may take two frames in place of one.
