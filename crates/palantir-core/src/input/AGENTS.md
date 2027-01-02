# Input

How keys, chords and wheels mean the same on every OS. The top `AGENTS.md`'s "One behavior on
every platform" is the direction; for chords it is a rule: a chord means the same everywhere, the
command key its only substitution.

- **One chord table**, Cmd standing in for Ctrl on macOS. Refused: a second chord for one action,
  as Ctrl+Y beside Ctrl+Shift+Z; each platform's own table, as
  [Flutter](https://codebrowser.dev/flutter/flutter/packages/flutter/lib/src/widgets/default_text_editing_shortcuts.dart.html)
  binds, which a person who moves between machines learns twice.
- **A shortcut label follows its platform's convention**, the one thing about a chord that does:
  symbols on macOS, as [Qt's `NativeText`](https://doc.qt.io/qt-6.5/qkeysequence.html) shows them,
  in [Apple's order](https://daringfireball.net/2026/03/modifier_key_order_for_keyboard_shortcuts),
  names elsewhere.
- **A person's scroll setting moves a scroll, not a zoom**: a wheel event carries its notches apart
  from the lines they scroll, and a zoom reads the notches. A host reads the system's setting where
  the system has one ([Microsoft's
  sample](https://devblogs.microsoft.com/oldnewthing/20030807-00/?p=42963)), and else a notch is 3
  lines, Windows' stock setting and Qt's default
  ([`qplatformtheme.cpp`](https://github.com/qt/qtbase/blob/dev/src/gui/kernel/qplatformtheme.cpp)),
  so one wheel scrolls alike on every system; macOS scales the turn itself. Refused: one line a
  notch where no setting is stated; GTK's step from the page's size; one lane, multiplied, which
  makes a wheel zoom jump ([GTK #1408](https://gitlab.gnome.org/GNOME/gtk/issues/1408)).
- **Shift turns every scroll sideways**, a wheel's and a touchpad's, on every system, as Firefox
  ([`all.js`](https://github.com/mozilla-firefox/firefox/blob/main/modules/libpref/init/all.js)),
  GTK
  ([`gtkscrolledwindow.c`](https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gtk/gtkscrolledwindow.c))
  and egui do. The two axes add up, so a swipe that is not quite straight does not jump between
  them, and a touchpad's scroll keeps the Shift it began under. With the command key held nothing
  turns, as that zooms. Refused: a wheel alone, as AppKit and Flutter do, as Windows and X11 hand a
  touchpad's scroll over as a wheel's. Cost: it overrides what a Mac does with a touchpad, and there
  Cmd+Shift with a wheel does not zoom.
- **A widget names the chords it takes, and takes no others**, so an app's Ctrl+Shift+A reaches it
  past a focused field. A field lists its own in its `KeyScope`, as Flutter's
  [`Shortcuts`](https://api.flutter.dev/flutter/widgets/Shortcuts-class.html) "owns the map of
  shortcuts", so an app's editor binds Ctrl+D the same way. Refused: every chord on an edit letter,
  which the field swallows and does nothing with; a class of edit chords in core, which is one
  widget's key map.
- **Home and End move an arrow group's focus to its first and last stop**, as the APG's listbox
  does: "Moves visual focus to the first option"
  ([select-only combobox](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-select-only/)).
  Refused: the keys in lists and menus alone, a setting on the group and two behaviors; the scroll
  around the group, which leaves the focus on a row out of sight.
- **A press focuses what it hit or a focusable ancestor of it**, never what lies under a cover.
- **An event waits while one of its frame reads the state it changes.** A move waits for a press or
  release, a drag's end for the travel it came with, an arrow, Home or End for typed keys, a
  composition for a Tab, a key for a click, as the app may move the focus by it. Cost: one frame,
  once a gesture. Refused: holding the pointer's leaving alone, with which a press reads the place a
  later move took it to.
- **A click by command waits for a held button**, as one by key does: the press clicks as it lifts.
  Refused: a click at once, which gives two for one press.
- **Held moves merge, but for the one that made a press a drag**, so a drag out and back inside one
  frame is no click. The queue follows each press from its arrival. Refused: the origins of the
  presses in flight, which miss a press that is itself held.
- **A press says whether a mouse or a finger made it, and a finger has its own limits**, 18 px to a
  drag and 100 px between two taps, Flutter's
  [`kTouchSlop`](https://api.flutter.dev/flutter/gestures/kTouchSlop-constant.html) and
  [`kDoubleTapSlop`](https://api.flutter.dev/flutter/gestures/kDoubleTapSlop-constant.html): the
  mouse's 5 px loses 12 of 20 double taps (`docs/research/2026-12-23-touch-slop.md`). Price: two
  quick taps up to 100 px apart on one widget are a double click. Refused: wider limits for both,
  which make a mouse's drag start late; the kind on every pointer event, which only a press reads.
- **Only a widget that senses `DRAG` latches a drag.** A press on any other that slips is a click if
  it is released on the widget, as Qt's button clicks wherever inside it the release lands
  ([`qabstractbutton.cpp`](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qabstractbutton.cpp)).
  Refused: a check in each click-only widget that reads a drag, which leaves the lost clicks; a
  click bounded by distance, as egui's `max_click_dist`.
- **A `Response` leaves `Input` whole.** Its reader says what disables the widget (`DisabledBy`),
  and the presses of a disabled one are not read. Refused: each reader clearing them, as the one a
  handler calls did not.
- **A widget is within itself, shown or not**, in `Window::is_within` and `is_focus_within`. DOM's
  [`contains`](https://dom.spec.whatwg.org/#dom-node-contains) covers the node itself and asks for
  no place in the document. Whether the last frame held a widget is `layout_rect`'s to answer.
  Refused: the last frame's answer for the widget itself, by which one just focused is not where the
  focus is.
- **A row is told by what it last heard, a look by what its record read.** The input keeps both, as a
  frame's second pass reads a layout that no row heard of yet. Flutter compares with what it last told
  after each frame too
  ([`updateAllDevices`](https://api.flutter.dev/flutter/rendering/MouseTracker/updateAllDevices.html)).
  A hover the record's own layout moved is told as the record ends, and its frame counts toward a
  hover loop, as does one where the hovered widget left. Refused: one memory for both, which loses
  the hover of a relayout, of a cold first frame and of a widget enabled under the pointer.
- **A drag cut off is not a release.** The surface losing focus, the widget leaving the tree, a lost
  release and a touch the system takes back (`InputEvent::PointerCanceled`) end a drag as
  `DragPhase::Cut`. A widget whose value moved with the drag commits where it got to; a gesture that
  acts on the release alone, as a carried tab, drops, as a web page drops one at
  [`pointercancel`](https://www.w3.org/TR/pointerevents3/#the-pointercancel-event). Refused: one end
  for both, with which a switch to another application in mid-stroke makes the edit; a cancel read
  from a release with no position, which a mouse let go outside the window also is.
- **Activation**: Space and Enter fold into one left click, a toggle takes Space alone, as
  WAI-ARIA leaves Enter to the form; a focused widget takes those keys and no letter, as a Qt or
  GTK button accepts only the keys it acts on. A held key activates once, its repeats taken and
  heard by none, and no key clicks a widget a button is held on, whose press keeps its gesture.
- **A key goes to the focus that stood as it came**, so the key that clicks a button does not type
  into the field the click focuses: the queue ends a frame at a key that may move the focus, and an
  edge is handed out by what the edges ahead of it left. Refused: the focus as the frame ends.
- **Keys behind a typing key that acts wait a frame**, as behind any command: a Space where the
  scope that takes it takes no text, and a letter that a row names with no field focused, as Shift+A
  that opens a palette whose field the next letters go to. Refused: a wait behind every Space, which
  costs a typist a frame a word; one behind each letter a reader of every key takes, as that one types.
- **Tab goes on from where the focus stands**, a Tab stop or not, as from HTML's [sequential focus
  navigation starting
  point](https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation-starting-point).
- **A key under Option is the layout's own**, and its text what Option composed, so `alt+z` fires on
  the key that types z (`docs/research/2026-12-28-keys-and-compositions.md`). Refused: the composed
  character, which no chord names.
- **A key that acts on a control shows its focus ring**, also where a click gave it the focus, so
  what the key opens takes the focus as after a Tab. Selectors 4 shows focus once a person uses the
  keyboard, though focus itself did not move
  ([`:focus-visible`](https://drafts.csswg.org/selectors-4/#the-focus-visible-pseudo)). Refused: a
  second flag for "opened by key", a fact to keep in step that hides from a person which control the
  key acted on.
- **A focus a handler moves as it takes a key shows the ring**, by the one `UiCommands::focus`, so a
  widget of an app's cannot forget it. Refused: a call of its own for a key, beside the one for the
  rest, which each widget has to pick.
- **Tab enters the overlay that takes the keys**, from what lies under it or from no focus, and
  Escape gives the focus back. Refused: Tab walking on under it, out of sight; Tab as the one way
  in, which leaves a popup a key opened with no focus.
- **What an overlay claims decides the focus, not its layer.** One that takes the keys holds Tab, and
  one whose own root is the barrier takes the focus too, as it becomes the topmost: two dialogs
  opened in one frame need that, as the lower one gets the focus once the upper closes. From a popup
  that claims nothing Tab goes to what is behind it, as a popover is
  ["always non-modal"](https://developer.mozilla.org/en-US/docs/Web/API/Popover_API). The APG lets a
  non-modal dialog hold its Tab sequence
  ([pattern](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)), but then a key must lead out,
  and Escape is not such an overlay's: a focus that keys cannot move breaks
  [WCAG 2.1.2](https://www.w3.org/WAI/WCAG22/Understanding/no-keyboard-trap.html). Refused: the name
  of the layer, which is an overlay's place in the paint order.
