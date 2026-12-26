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
- **A headless host takes `Reductions` whole**, in the form `Ui::system_reductions` reads, as
  Flutter's test dispatcher takes one
  [`FakeAccessibilityFeatures`](https://api.flutter.dev/flutter/flutter_test/FakeAccessibilityFeatures-class.html).
  Refused: a `bool` setter for each, which keeps what is set and what is read in two forms
  ([C-CUSTOM-TYPE](https://rust-lang.github.io/api-guidelines/type-safety.html)). Cost: a caller
  that moves one states the others.
- **A harness read mirrors a `Ui` read under its name**, as test sugar: `Harness::rect` and
  `Harness::layout_rect` read a `Response`'s `rect` and `layout_rect`. Refused: a name of the
  harness's own for a read the `Ui` already names, which a reader maps back.
- **A test asks a close as the desktop does**, `Harness::request_close`, and the app answers it
  through `Ui::keep_open`, so what an app does with unsaved work has a test. Refused: a close that
  skips the app, which no desktop makes.
- **A system's request to quit is a close request to each window, and its answer is whether a window
  stays**: the quit Apple event on macOS, suspended until the answer, `WM_QUERYENDSESSION` on Windows,
  the Inhibit portal's query on Linux. As Qt asks inside the message and refuses where the app cancels
  ([`qwindowscontext.cpp`](https://github.com/qt/qtbase/blob/dev/src/plugins/platforms/windows/qwindowscontext.cpp))
  and GTK follows the portal
  ([`gtkapplication-dbus.c`](https://github.com/GNOME/gtk/blob/main/gtk/gtkapplication-dbus.c)).
  Refused: an event of its own for the end of a session, which each app would have to answer as it
  answers a close; a reason for holding it, as palantir writes no text a person reads. Cost: a window
  with nothing to keep closes though another app may yet stop the logout.
- **An app closes its own window by asking it**, `Ui::request_close`, wherever the window may hold
  unsaved work: it closes as its title bar's button has it close, so the app may keep it open, and a
  Quit chord asks each window. egui has the pair as `Close` and `CancelClose`
  ([`ViewportCommand`](https://docs.rs/egui/latest/egui/viewport/enum.ViewportCommand.html)).
  Refused: a `request_quit`, which serves no "Close window" command; nothing, with which each app
  merges the two routes by hand and one that forgets loses work.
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
- **A step acts as a person does**: a locator hits what the input reaches, at the point its offset
  names and for a scroll or a pinch too, and a step settles, spaces presses, refuses to pass with no
  sign and returns an error an agent reads. Playwright acts only where the target is "the hit target
  of the pointer event at the action point"
  ([actionability](https://playwright.dev/docs/actionability#receives-events)). Refused: the limits
  as lines of the docs, with which a test passes on input that never arrived. It changes the
  modifiers only when it names some, so a key a person holds stays held.
- **A call keeps every window command its frames filed**, until the next call that runs one, as a
  click or a play runs a frame for each edge and a close filed in an early one would be lost.
  Refused: the last frame's alone, which reads as an app that never closed.
- **A settle waits for what the window owes now, within a bound**, as Flutter's `pumpAndSettle`.
  Refused: waiting out timers, or a busy app with no limit. A caller that must look up meanwhile
  names its own limit, `settle_within`, as `pumpAndSettle` takes a `timeout`. Refused: a callback
  that says to give up, which each host's loop would have to poll.
- **No MCP server in palantir**: an async runtime and a fast-moving dependency, or a protocol to
  keep by hand. A second app with a server would argue for a `palantir-mcp` crate.
- **The visual suite stays on `OffscreenHost` with a theme of its own**, as it tests presentation
  paths and no recipe or palette may move a golden.
- **A font or an effect loaded inside a frame asks its window for the next one, from the host that ran
  it**: `HeadlessWindow` asks its one window, and the windowed host has each follow. Refused: the ask
  in `Ui::load_font` and `Ui::load_effect`, with which on the windowed host the next frame leads and
  wakes every other window twice.
- **A frame that presents nothing is followed a refresh later**, as only a present waits for the
  vsync: an animation whose value reaches no pixel, or an image that streams behind a still
  placeholder, runs at the display's rate and not as fast as a core can (`AcquireOutcome::Skipped`).
  Input still starts a frame at once, and a window without vsync is not held. Refused: a present of
  the unchanged frame to wait on, which wakes the GPU and the compositor for nothing; a hold of every
  frame, which delays input. Cost: on Windows, while a title bar is held still, such an animation
  stops until the next event, as a timer does there (`WinitRuntime::wake_due`).
- **What the winit loop does next is one value**, `LoopNext`, and its `apply` alone ends the loop, as
  winit's Windows loop waits by the control flow once more before it reads the exit: seen, an idle app
  that called `exit()` under `Wait` had not returned 17 s later. A failure and a quit before the first
  window are one phase of the host, `Ended`. Refused: `Poll` set beside each `exit()`, which the next
  `about_to_wait` overwrites.
- **A window's place has one owner and one unit a system**, the unit the desktop places windows in:
  points on macOS, whose monitors of any scale share one space of them, and pixels elsewhere.
  `SystemFacts` alone reads it, and a window that fills its screen states the rect it returns to, as
  Qt's [`saveGeometry`](https://doc.qt.io/qt-6/qwidget.html#saveGeometry) keeps it. Refused: winit's
  physical px everywhere, which on macOS scales the window and each monitor by its own factor, so
  two places do not compare.
