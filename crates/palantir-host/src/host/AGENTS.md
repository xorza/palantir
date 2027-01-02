# Hosts and the harness

`Harness` runs one window with no desktop for unit tests, UI tests and agents; `Remote` plays the
same steps on a live window. The rules of a frame are in `host/harness/mod.rs`'s module doc.

- **The harness is a host**, on the frames the desktop runs, public with no feature. Refused: a
  frame path of its own, which drifts; a separate crate, which cannot reach the core
  ([egui_kittest](https://docs.rs/egui_kittest/latest/egui_kittest/struct.Harness.html),
  [masonry](https://docs.rs/masonry/latest/src/masonry/testing/harness.rs.html),
  [Flutter](https://api.flutter.dev/flutter/flutter_test/WidgetTester-class.html)).
- **Three depths, record by default, on a stepped clock**, so a run repeats and a test pays only
  for what it reads. Refused: a GPU for every test; a CPU rasterizer, a second renderer to keep
  equal to the GPU one.
- **One set of agent verbs on both hosts**, `AgentWindow`, so a driver writes a step once.
- **A headless host takes `Reductions` whole**, in the form `Window::system_reductions` reads, as
  Flutter's test dispatcher takes one
  [`FakeAccessibilityFeatures`](https://api.flutter.dev/flutter/flutter_test/FakeAccessibilityFeatures-class.html).
  Refused: a `bool` setter for each, which keeps what is set and what is read in two forms
  ([C-CUSTOM-TYPE](https://rust-lang.github.io/api-guidelines/type-safety.html)). Cost: a caller
  that moves one states the others.
- **A closure is not an app.** It has no `update`, so no row in it could do anything. A harness
  takes one and keeps its actions (`Recorded`), as egui_kittest's
  [`Harness::new_ui_state`](https://docs.rs/egui_kittest/latest/egui_kittest/struct.Harness.html)
  does. Refused: a closure that holds the state, as eframe's
  [`run_ui_native`](https://docs.rs/eframe/latest/eframe/fn.run_ui_native.html) takes, a second way to
  write an app, whose record changes it. Cost: a session or a capture runs an `App`, so a test that
  drives a lone widget by them writes a small one.
- **An agent's `query` runs as an update does**: `&mut` the app, the window to read, commands to ask
  with. Refused: the window's `Recorder`, whose record is over.
- **A harness is `Harness<A>`** and `Harness::take_actions()` hands the list over, as a test's
  closure has no `update`. Its constructors give `Harness<Infallible>`, as `HashMap::new` settles
  the hasher, and `HarnessBuilder::actions::<A>()` sets another.
- **`Harness<A = Infallible>` and `OffscreenHost<A = Infallible>` have the default `Ui` lacks**, as
  a test names them alone, and their constructors settle it.
- **A harness has settings to edit** (`edit_settings`), as a closure has no state to say them from.
  An app says its own over them (`Frame::begin`), so an `OffscreenHost` has none to edit but in
  tests.
- **Vsync is said by the record alone.** Refused: a setter on the host's builder, a second route,
  for one swapchain rebuild ahead of the first frame.
- **A host tells each window its facts as they move**, by value, in the call that asks for the frame
  (`HostFacts`, `WindowFrames::note_facts`), so neither is missed and none of the windows leads the
  others. Refused: the facts on each `FrameSpec`, as egui's `RawInput` carries `system_theme`
  ([docs](https://docs.rs/egui/latest/egui/struct.RawInput.html)), with which a press between a
  report and its frame counts by the old double-click time; cells the windows share, a second route
  with a signal back.
- **A new window's title bar takes the scheme of a window already open**, until its first record
  says its own.
- **An app takes a waker from its host's handle** (`HostHandle::waker`), as it builds before any
  window records.
- **A harness read mirrors a `Ui` read under its name**, as test sugar: `Harness::rect` and
  `Harness::layout_rect` read a `Response`'s `rect` and `layout_rect`. Refused: a name of the
  harness's own for a read the `Ui` already names, which a reader maps back.
- **A test asks what a widget painted, never how the engine keeps it** (`Harness::drawn`), so an app
  tests the look of its widget as we test ours. As Flutter moved the paint checker of its own tests
  into the public `flutter_test` ([#101035](https://github.com/flutter/flutter/pull/101035)), which
  authors had [asked for](https://github.com/flutter/flutter/issues/59413). Refused: a public
  `Tree`, `NodeId` and shape records, with which each change to how a frame is stored breaks an
  app's tests.
- **`drawn` runs the encoder's own walk, from the asked widget**, so a test reads what is painted,
  and each draw names the widget that made it. Refused: the output of a whole frame, whose draws
  name no widget; a second walk in core, a second home for the rules of placing, fading and
  skipping. Cost: a gradient is told only as one, as the frame keeps its ramp baked.
- **Text a test can measure by hand is a shaper**, `TextShaper::mono()`, which every host's builder
  takes as any other. It paints no text, as its boxes are not the glyphs' own; `drawn` lists it.
  Refused: a setter on the harness's builder, a second spelling.
- **A test sets a theme and compares a color by the calls an app has**, `assets().load_theme`,
  `edit_settings` and `to_srgba8`. Refused: a call that skips a theme's fade, which no app shows; a
  color conversion for tests, which would tell how the frame stores one.
- **A test asks a close as the desktop does**, `Harness::request_close`, and the app answers it
  through its `on_close_request` row, so what an app does with unsaved work has a test. Refused: a
  close that skips the app, which no desktop makes.
- **A system's request to quit is a close request to each window, and its answer is whether a window
  stays**, on every OS. As Qt asks inside the message and refuses where the app cancels
  ([`qwindowscontext.cpp`](https://github.com/qt/qtbase/blob/dev/src/plugins/platforms/windows/qwindowscontext.cpp))
  and GTK follows the portal
  ([`gtkapplication-dbus.c`](https://github.com/GNOME/gtk/blob/main/gtk/gtkapplication-dbus.c)).
  Refused: an event of its own for the end of a session, which each app would have to answer as it
  answers a close. Cost: a window with nothing to keep closes though another app may yet stop the
  logout.
- **An app closes its own window with `close_window`**, and takes a close it is asked for as an
  action (`on_close_request`), so a Quit chord and the title bar's button bring the same one. egui
  has the pair as `Close` and `CancelClose`
  ([`ViewportCommand`](https://docs.rs/egui/latest/egui/viewport/enum.ViewportCommand.html)).
  Refused: a command that asks the app to close, an action it could give itself.
- **The end of a session waits for the app's drop**, so an export the app's `Drop` waits for lands:
  Windows' `WM_ENDSESSION` is held (`OnQuery::wait_out`), and the portal's answer goes out as the
  watch drops, each within the time the system gives. So the watch is the runtime's last field.
- **A request to quit is answered once, and one dropped unanswered agrees** (`QuitReply`), so a host
  that ends leaves no system waiting. Refused: the wait's timeout for it, which holds a watch's own
  shutdown for as long.
- **A window kept open against a close comes before the person**, out of a minimize, a hidden app or
  from behind others, as the app's prompt shows in it; under Wayland, where no window may raise
  itself, one without the focus asks for attention. Refused: a call the app makes, which each app
  would forget until a person saw nothing.
- **A step acts as a person does**: a locator hits what the input reaches, and a step settles,
  spaces presses, refuses to pass with no sign and returns an error an agent reads. Playwright acts
  only where the target is "the hit target of the pointer event at the action point"
  ([actionability](https://playwright.dev/docs/actionability#receives-events)). A step changes the
  modifiers only when it names some, so a key a person holds stays held.
- **A call keeps every window command its frames filed**, until the next call that runs one, as a
  click or a play runs a frame for each edge and a close filed in an early one would be lost.
  Refused: the last frame's alone, which reads as an app that never closed.
- **The closure that makes the app may fail with any error** (`WinitHostBuilder::build`), which ends
  `run`, so `?` works in it, as in eframe's
  [`AppCreator`](https://docs.rs/eframe/latest/src/eframe/epi.rs.html). Refused: a type parameter
  for the error, which a closure that cannot fail would have to name.
- **A settle waits for what the window owes now, within a bound**, as Flutter's `pumpAndSettle`.
  Refused: waiting out timers. A caller that must look up meanwhile names its own limit,
  `settle_within`, as `pumpAndSettle` takes a `timeout`. Refused: a callback that says to give up,
  which each host's loop would have to poll.
- **A window knows of no work off the frame until it wakes it** (`Waker`); whether a result is still
  to come is the question of the test or the driver that wants it, which reads the app, waits for
  the wake and settles again. Refused: `App::is_busy`, a list each app kept in step by hand, where
  one left out ended a settle early and one left in hung it; a token the work holds, as Espresso's
  [`CountingIdlingResource`](https://developer.android.com/reference/androidx/test/espresso/idling/CountingIdlingResource),
  by which every app carries what its tests alone ask. Cost: each driver writes its own wait.
- **No MCP server in palantir**: an async runtime and a fast-moving dependency, or a protocol to
  keep by hand. A second app with a server would argue for a `palantir-mcp` crate.
- **A headless host has at most three frames in flight** (`WgpuBackend::make_room`), the limit a
  window has of its swapchain, as each frame holds its staging until the GPU is done with it. The
  frame past it waits for the oldest. Refused: a limit inside the upload staging, which would block
  a window's event loop; a wait for every frame, which leaves the GPU idle while the next one
  records; a loop that polls for the oldest, whose empty submits queue on the GPU it waits for
  (`docs/research/2026-12-24-upload-staging.md`).
- **The visual suite stays on `OffscreenHost` with a theme of its own**, as it tests presentation
  paths and no recipe or palette may move a golden.
- **One clock starts the frames an app drives** (`FrameClock`): its asks, delayed repaints, wakes,
  settings, asked closes and the frames that follow another window's, each of which could lead the
  next without end. A frame that presented nothing is followed a refresh later, as only a present
  waits for the display; presents under vsync pace themselves unless a driver ignores it. Input and
  the platform start a frame at once. GTK holds the next frame of its one clock "to avoid busy
  looping" where no vblank does
  ([`gdkframeclockidle.c`](https://github.com/GNOME/gtk/blob/main/gdk/gdkframeclockidle.c)).
  - Refused: the present alone as the clock, with which a frame that paints nothing runs as fast as
    a core can; a wait on the window's own asks alone, past which two windows that follow each other
    ran on; a present of the unchanged frame to wait on, which wakes the GPU and the compositor for
    nothing; a hold of every frame, which delays input.
  - Cost: an app without vsync cannot time its record on a still picture; on Windows, while a title
    bar is held still, an animation that paints nothing stops until the next event
    (`WinitRuntime::wake_due`).
- **The input method moves with the focus, before the system hands out the next key**: a click, a
  tap or a key that may move the focus runs its frame as it arrives (`WinitRuntime::settle_focus`),
  not at the redraw, as Win32's
  [`SetFocus`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setfocus)
  sends the field its `WM_SETFOCUS`. Refused: the input method moved at the press by a mark on each
  widget that takes text, as Qt's `WA_InputMethodEnabled`, which misses Tab and a focus the app
  moves; keys held back until the redraw, as the input method has read them by then
  (`docs/research/2026-12-28-keys-and-compositions.md`). Cost: a few frames more for each press.
- **An app that keeps a window running for nothing panics**, in every build, and the message names
  the line that asked (`LoopPolicy`, `IdleRun`); so do a relayout and a hover loop. An app that must
  not end so picks `LoopPolicy::Log` at launch, as Bevy panics on an error by default and lets the
  app replace the handler
  ([`error/handler.rs`](https://github.com/bevyengine/bevy/blob/main/crates/bevy_ecs/src/error/handler.rs)).
  An idle frame records what the last one did and paints nothing, while no other window changes.
  Refused: a frame that paints nothing as the sign, which an animation scrolled out of view gives
  without end; a caret's blink as a change, with which a focused field hides the loop; a log alone,
  which nobody reads while the battery drains. Cost: an app that polls in every frame ends.
- **A failed acquire retries at once only where a rebuild may mend it**, the first outdated
  swapchain of a size; any other failure backs off, from 16 ms to 500, as each retry records a whole
  frame. A window the acquire finds hidden runs none until it is shown.
- **A window due is asked one redraw until it comes** (`WindowSet::wake_unasked`), as winit joins
  two asks only until it hands them out. Each turn of the loop asks again. Refused: one ask alone,
  with which a redraw the platform dropped stops the window for good.
- **What the winit loop does next is one value**, `LoopNext`, and its `apply` alone ends the loop,
  as winit's Windows loop waits by the control flow once more before it reads the exit, so an idle
  app that calls `exit()` under `Wait` does not return. Refused: `Poll` set beside each `exit()`,
  which the next `about_to_wait` overwrites.
- **A window's place has one owner and one unit a system**, the unit the desktop places windows in:
  points on macOS, whose monitors of any scale share one space of them, and pixels elsewhere.
  `SystemFacts` alone reads it, and a window that fills its screen states the rect it returns to, as
  Qt's [`saveGeometry`](https://doc.qt.io/qt-6/qwidget.html#saveGeometry) keeps it. Refused: winit's
  physical px everywhere, which on macOS scales the window and each monitor by its own factor, so
  two places do not compare.

# A window's frames

`window_frames` runs what `ui` records: it is lent the app, and hands a finished frame to the GPU.

- **Its submodules import only those to their left**, and none imports a host
  (`internals::module_order` holds both):

  ```text
  {frame_spec, schedule, screenshot_lane} → {engines, presenter, update_rounds} → window_spec
    → window_frames' root
  ```

- **`WindowFrames` is a root over five parts that own their state**, `Dispatcher`, `UpdateRounds`,
  `Engines`, `FrameSchedule` and `Presenter`, and phases meet only there. As Flutter keeps its
  `BuildOwner` apart from its
  [`PipelineOwner`](https://api.flutter.dev/flutter/rendering/PipelineOwner-class.html). Refused:
  `impl` blocks with view structs over one wide struct, which Matsakis calls "a general, but extreme
  solution" ([After
  NLL](https://smallcultfollowing.com/babysteps/blog/2018/11/01/after-nll-interprocedural-conflicts/)).
- **Painting runs one way: host → frames → presenter → backend.** The host owns the backend, lends
  it for a frame and calls no window from it, as iced hands its renderer into `UserInterface::draw`
  ([docs](https://docs.rs/iced_runtime/latest/iced_runtime/user_interface/struct.UserInterface.html)).
  The presenter reads a recorded frame through `FinishedFrame` alone, which names each read.
- **A refused screenshot lands as its error, in its turn**, as one whose region the window shrank
  past does. A host that paints nothing answers none.
