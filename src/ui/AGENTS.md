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
- **What names no `A` is a type of its own below, `Recorder`**, which `&mut Ui<A>` coerces to. So a
  widget without a body compiles once, in palantir; only what runs a caller's body names `A`, each
  generic over the body already. GPUI's `Context<'a, T>` derefs to its `App` so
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

- **`WindowFrames` is a root over parts that own their state**, `Engines`, `FrameSchedule` and
  `Presenter`, and phases meet only there. As Flutter keeps its `BuildOwner` apart from the
  `PipelineOwner` that runs layout and paint
  ([docs](https://api.flutter.dev/flutter/rendering/PipelineOwner-class.html)). Refused: `impl`
  blocks with view structs over one wide struct, which Matsakis calls "a general, but extreme
  solution" beside a type factored out
  ([After NLL](https://smallcultfollowing.com/babysteps/blog/2018/11/01/after-nll-interprocedural-conflicts/));
  the layout's `Arranged` moved out of `Input`, which threads it through most of its methods.
- **What a record asks is a value it leaves behind** (`FrameAsks`), read once as the frame closes. A
  warmup's is dropped, so it takes nobody else's ask with it. Refused: a reset before each pass,
  which holds for one order of calls.
- **Painting runs one way: host → frames → presenter → backend.** The host owns the backend, lends
  it for a frame and calls no window from it, as iced hands its renderer into `UserInterface::draw`
  ([docs](https://docs.rs/iced_runtime/latest/iced_runtime/user_interface/struct.UserInterface.html)).
  The presenter reads a recorded frame through `FinishedFrame` alone, which names each read.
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
  both running; with one window it still goes idle. Refused: another window at its next frame,
  which leaves an idle one on the old picture; the images' epoch in `LoadEpochs`, with which an
  update in every record keeps even a single window running, as a font loaded each frame does.
- **A stale read of the last layout asks for a relayout, in one place** (`LayoutReads`): a scroll's
  clamp, an overlay's anchor, whether a tab strip's chips fit, and the size a text field wraps for, a
  color texture is built at and a dock hands a tab's body are checked against the layout the pass
  made. Flutter does the same for a scroll, whose viewport is laid out again where
  `applyContentDimensions` returns false
  ([docs](https://api.flutter.dev/flutter/widgets/ScrollPosition/applyContentDimensions.html)).
  Refused: clamping in the cascade, which leaves the state, the bars and the hit test on another
  offset; resolving an anchor in layout, as a trigger's screen rect holds the scroll and zoom the
  cascade works out after it; a guess of the widget an app's own rect came from, which an app that
  places a popup at one names (`Popup::anchor_widget`) and one that draws from a size asks for
  (`Ui::tracked_size`); every read of `Response::layout_rect` tracked, with which a hit test or a
  drag that reads one records twice for nothing; the frame after for it, which nothing asks for once
  the resize ends. Cost: such a widget's first frame, and each frame of a drag that resizes one,
  records twice.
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
