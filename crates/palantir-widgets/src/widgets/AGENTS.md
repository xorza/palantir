# Widgets

How a widget is built and behaves. The naming and argument rules of the top `AGENTS.md`, "Public
API", hold here too.

## Shape of a widget

- **Lifecycle**: constructor, setters, `show(self, ui)` or `show(self, ui, body)`; a widget that
  also shows alone takes its body through `show_with`. `Configure` carries every node setting, and
  a widget does not repeat one.
- **Theme**: `style(s)` takes the slot, a second slot `<slot>_style`; an override of one axis is a
  named setter. A `Text`'s slot is a whole `TextStyle`, and an app holds its tiers as values of it.
  Refused: a `style` of partial overrides on `Text` alone.
- **A style is checked whole where it is given**, so a bad value panics at the app's own line, in the
  frame that gives it and not in the one that first hovers. `show` is too late: a widget records in
  closures, through which no `#[track_caller]` passes. The check runs in each frame, over all eight
  looks of a button. Refused: the line in the log beside the panic, as Flutter names
  [the relevant widget](https://docs.flutter.dev/testing/common-errors), two places to read; a
  check of a widget's own, a second list of its fields.
- **One part of a slot has a setter where a one-off is common**: `chrome` on a float, `scrim` on a
  modal, the text axes on `TextEdit` and `EditableLabel` as on `Text`. A chrome set so wears no
  material. Refused: `style(s)` alone, for which one color takes a clone of the theme's slot; one
  `text_style(TextStyleOverrides)`, a type to name for a `.bold()`.
- **A mode that changes what a widget takes is in its type**: `Scroll` of one axis is a `Stack` with
  a gap, of both `Layers` that may zoom, as `Panel<L>`, and `decimals` is a `Fractional` number's. A
  look picked at run time is an enum whose variant holds what it alone takes, as `RadioLook::Pip`
  its `PipLook`. Refused: a setter that does nothing, or panics, in the wrong mode; the radio look
  as a type parameter, which an app could not pick at run time.
- **One `icon` stands before a label, in a square of the label's line**, `Glyph`: a registry icon or
  a drawn one, as an app may draw each of its icons with shapes, and Compose's
  [`leadingIcon`](https://developer.android.com/reference/kotlin/androidx/compose/material3/TextField.composable)
  takes any content. A drawn one is borrowed: the cost is one dynamic call an icon. Refused: a
  second setter for it, which an app can set beside the first; a type parameter, which would show in
  the type of every button and field; an icon placed by a padding and a rectangle that must agree.
- **A node setting is written once**, on `Configure`, by value, and `&mut Widget` is a `Configure`
  too, for a part set in place. Refused: a borrowing view with each setter again, which hid the
  `Widget` a widget's author owns anyway.
- **A setter each widget repeats is written out on each**, one name, argument and doc for one
  axis. Refused: a macro, which hides the API from a reader of the source; a mixin trait of
  default methods, which takes `const` off each setter and adds a trait each caller imports.
- **Node values a widget supplies** go through `default_*` in `show`, so a caller's setter wins.
- **A widget of two nodes splits its own**, by `Widget::split_frame` or `split_body`, named by what
  comes off: core gives each setting to one half in one place, so a fill, a material, a scroll's
  bars and an app's own widget keep their caller's place, size and input alike. Refused: each widget
  parting its settings by hand, which had three answers for one `transform`; one split with an enum
  for the half that keeps the id.
- **State between frames** lives in the state map under the widget's id, driven from outside by
  associated functions that take the id: a read the `Window` (`Menu::is_open`), a write the commands
  (`Menu::open`).
- **Responses**: `show` returns `Response<E, R>`, whose `E` is what the widget makes, `Edit<T>` for a
  value, `TextEvent` for a text, and whose `R` is what its body returned. A discrete pick commits at once.
- **A reveal aligns the nearest edge**, as CSSOM's `scrollIntoView` does at `nearest`
  ([CSSOM View](https://drafts.csswg.org/cssom-view/#element-scrolling-members)): a span in view
  or covering it moves nothing, else the edge it crosses aligns, or its other edge when it is
  longer than the view. One `reveal_pan` serves a scroll's `reveal`, its focus reveal, a text
  edit's caret and a tab strip's selected chip. Refused: always the start, which jumps a long
  span away from where the view was.
- **A reveal pans each scroll from the innermost out**, through every one between the scroll that
  asks and the widget, as CSSOM View
  [scrolls a target into view](https://drafts.csswg.org/cssom-view/#scroll-a-target-into-view).
  Refused: view rects kept in the cascade, which a refresh leaves stale; each scroll's geometry kept
  from last frame, which was measured from the layout before it. Cost: it pans stock scrolls alone,
  as it moves their state; an app's own scroller between two of them stays.
- **A tab strip pans to its selected chip once, whoever selected it**, so a wheel away from it
  stays. Refused: a reveal tied to the strip's own keys and menu, which leaves a tab the app opened
  out of sight.
- **The body of a tab is identified by its dock and its tab, never by its pane**, so its state is
  its own and follows it between panes, as egui_dock builds the body's id from the same two
  ([`leaf.rs`](https://github.com/Adanos020/egui_dock/blob/main/src/widgets/dock_area/show/leaf.rs)).
  A tab switched away from starts afresh, as state that no record shows is swept. Refused: a salt
  asked of the app, which leaves the state behind when a tab moves.
- **A scroll that zooms comes back only where no part of its content shows**, into the zoom's rubber
  band: a zoom about the pointer leaves small content anywhere in the view, and a view that shows
  some of it does not jump. Refused: a clamp at every change, as Flutter's
  [`InteractiveViewer`](https://api.flutter.dev/flutter/widgets/InteractiveViewer/boundaryMargin.html)
  has; the app's own `set_offset`, which each app must think of.
- **A scroll key goes to the innermost scroll around focus that can move along its axis**, the one
  the wheel would reach, as a browser chains both. Each scroller asks core whose the key is
  (`Window::scroll_key_target`), an app's own too. Its target holds for the frame, as the wheel's
  does, so of two Page Downs in one frame the second moves no outer scroll. Refused: the innermost
  alone, whose keys die where its content fits or lies across them; core handing the key over, which
  brings each axis's key table into core for one kind of widget.
- **A value commits a change**, as HTML's `change` event fires: a release commits when it leaves
  the value apart from where its press found it, a key when it moved the value, so a click on the
  spot the value holds and a key at a bound commit nothing, nor does a text left as it was.
  Refused: a commit on every release, an undo step that changes nothing.
- **A gesture shows the value it reached until it ends**, the app's from there, so a slider's knob
  stays under the pointer in an app that takes the commits alone, as a browser moves the thumb of a
  slider whose page hears
  [`change`](https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement/change_event). Refused:
  the app's value throughout, which stands still under such a drag, or has each such app keep a
  draft. Cost: a value the app corrects as it moves reads corrected only at the end, so a grid is
  the widget's `step`.
- **A `Response` is owned**: `show` probes the widget's state once, with no borrow of the `Ui`, so
  one type serves a read, an overlay's anchor and a composite's gathering. Refused: a lazy
  `Response` over `&Ui`, which needs an owned twin of each response and a lifetime on each;
  `Response::tooltip`, which needs `&mut Ui` and names a widget above `widget_core`.
- **One `Response`, its reads inherent**: the id and the frame's state in one plain struct, built
  idle through `Response::idle(id)`, with no `Default`, as a response names its widget. Refused:
  an id beside a state the response derefs to, `Deref` being for smart pointers alone
  ([C-DEREF](https://rust-lang.github.io/api-guidelines/predictability.html#only-smart-pointers-implement-deref-c-deref)).
- **A wrapper finishes the widget it wraps through its public setters**. Widgets of the crate that
  cooperate, as a drag value and the text field in it, do so through `pub(crate)` fns documented on
  the widget that offers them. Each is built on core's public API, so an app writes its own.
  Refused: those fns public too, a second API as large as core's for widgets.

## Input and values

- **A widget handles its input ahead of the record**, before its rows, by a fn it hands
  `Widget::respond`. One mechanism serves a value, a widget's own state and an activation key, as
  iced's `Widget::update` and Masonry's `on_pointer_event`, which keeps the widget's part and the
  app's apart as well
  ([`button.rs`](https://github.com/linebender/xilem/blob/main/masonry/src/widgets/button.rs)).
  Refused: a rule for values beside it, two mechanisms for one moment; a trait with a state and an
  event type, a struct and an implementation for each click a widget reports.
- **A handler is a named fn over data**, `respond(ui, slider, Slider::update)`: what the widget was
  shown with, by value, beside a plain `fn` pointer, `Handler<P, S, E>`. So the record says which fn
  runs, a search finds it, and it reads from the top as any method. A short one that captures
  nothing is written in place, as such a closure is a `fn` too. Refused: a closure that captures,
  whose logic sits nested in the layout code and has a type of its own for each body around it.
- **A handler has its widget's state as a parameter**, so it is handed its own and no other.
  Another widget's is `change_state`, which needs that state's type, private to its widget: `Menu`
  opens a menu by `Menu::open`. While it is lent, a read of the same state by id panics. Refused: a
  context with `with_state`, through which a handler reaches any widget.
- **What a handler works with beside its state and input is one `HandlerCtx`**: the window, the
  commands, its events. Most read one or two of the three, and a helper under a handler passes the
  one on. The fields are public, so a handler borrows them apart. As Masonry's `EventCtx`
  ([`widget.rs`](https://github.com/linebender/xilem/blob/main/masonry_core/src/core/widget.rs)).
  Refused: an argument for each, as the seven of iced's `Widget::update`
  ([`widget.rs`](https://github.com/iced-rs/iced/blob/master/core/src/widget.rs)).
- **A handler runs once for each edge that reaches it**, in the order of the edges: `WidgetInput`
  is an enum, in the types the rows hand over, as iced and Masonry hand a widget one event. Moves
  and scrolls are one sum already. Refused: one run a frame with all its input, a struct whose
  fields mostly hold nothing and say no order.
- **Each press ends in one input**: a `Click`, a drag's last step, or a `Release`, for a press let
  go off the widget. So a slider commits exactly once however its press ends.
- **A press of a key carries the pointer's place**, `KeyPress::pointer_pos`, as X11's
  [`XKeyEvent`](https://www.x.org/releases/current/doc/libX11/libX11/libX11.html) does, for a chord
  that acts there, a paste or a palette. Refused: `Window::pointer_pos`, which reads as the frame
  ends.
- **A key typed on a number opens its editor ahead of the record**, so the second key of a frame is
  typed in it: the field stands by under the chip's id and shows from the next record on. What
  follows Enter or F2, which open a label, waits a frame in the queue.
- **Presses that type one grapheme cluster are one text**, as an emoji a system types as several
  presses: the field gets it whole, so no caret stands inside it and `max_chars` drops it whole.
- **What a cancel puts back is an edit too**: Escape gives `Changed` with the value the edit began
  from, so an app that follows each change ends where it was. A gesture that goes from a scrub into
  the editor commits once, as one edit.
- **An arrow in a radio group focuses and clicks its target**, by command, so the pick runs the
  option's own rows, as a browser fires `click` on a radio an arrow picks
  ([APG](https://www.w3.org/WAI/ARIA/apg/patterns/radio/)).
- **A part of a widget has a handler of its own, with the whole's state and events**, as a bar's
  title or an overlay's barrier: `whole.handle(ui, On::Input(part), ..)`, on the whole's
  `Response`, whose type holds the handler to the whole's events. Refused: one handler that asks
  each time which part was hit; a call of the recorder that names the whole by its id, with which
  nothing ties the events a handler makes to the rows the whole takes.
- **A whole handles its parts' events** by the same kind of fn over an event in place of the input,
  `whole.handle_events(ui, &part, ..)`, which takes the type of the event from the part's
  `Response`. Refused: the whole reading its parts as it records, a frame late.
- **Parts that change one state meet in one `update`**, over an enum with a case for what each
  gives: `PickerInput` of the color picker, `BarPart` of the menu bar. The part names its case as it
  is recorded, and one `match` says all that happens to the state. The dock's parts each keep a
  state of their own, so each has its fn.
- **A whole that gives its part's event as its own passes it on by a route**,
  `Response::pass_events`, as a tabbed view does its strip's. Refused: a handler that pushes what it
  is handed.
- **A composite of an app's own is made as the stock ones are**: its `show` gives a `Response` of
  its own events, and its handlers take the input and the events of its parts, by `Response::handle`
  and `Response::handle_events`, so it hangs on an app's rows as any widget does. Refused: one `map`
  to the app's action through `show(ui, map)`, by which a composite is generic over each app and
  gives no event that a composite around it could take.
- **A number widget is generic over its value**, `Slider<T>` over a sealed trait for `f32`, `f64`,
  `i32` and `i64`, as egui's `Numeric`, converted at the edge so one body compiles; an `f32` is
  snapped in `f64`, then rounded once. Refused: one float type, which leaves each caller of an
  integer to round.
- **A list's label is a function beside its options**, `ComboBox::new(&cur, options, |id| ..)`,
  which may borrow from the app; so an option is an id or a value, never a borrow. Refused: a second
  constructor for options that are text, which saves a `|text| *text`.
- **An expander gives `Edit<bool>`**, the event of a toggle, and holds whether it is open.
- **A widget that opens with the focus says so**: `Configure::autofocus(true)`, for the frame it
  first shows, as HTML's `autofocus`
  ([spec](https://html.spec.whatwg.org/multipage/interaction.html#the-autofocus-attribute)).
  Refused: `opened` on a `Response`, a read that writes the focus in the record.
- **A widget is disabled as this record says**, by its own flag and by what is around it, so one
  enabled again looks so in its frame (`Recorder::response_here`). Refused: the last cascade's word
  beside it, which keeps a panel dim until something else brings a frame.

## Panes and overlays

- **A splitter's size comes in the frame of its drag**, held to the floors the panes' content had in
  the last layout, as GTK holds a paned's position between the
  [`min-position`](https://docs.gtk.org/gtk4/property.Paned.min-position.html) and `max-position` of
  its last allocation. Refused: the size after the layout, which knows the floors of this frame and
  shows the drag one late.
- **Tabs give `TabOperation`: activate, close, move**, and `TabOperation::apply` carries one out on
  a `Vec` and an index, so an app writes no reindexing. A strip of fixed tabs takes `on_change`
  alone, whose value is the slot it shows. The queue ends a frame at a click, so no operation names a
  slot another has moved. Refused: a row for each, three closures of which an app forgets one.
- **`DockView::new(&state)` applies nothing**: it gives a `DockOperation`, which the app applies or
  puts through its undo.
- **A drop lands where the last frame showed it**, at the caret or the wash the person let go over.
- **The focus and the dock's focused group go together.** The focus that comes into a pane gives
  `FocusGroup`, by the route of the web's
  [`focusin`](https://w3c.github.io/uievents/#event-type-focusin), as WPF's
  `IsKeyboardFocusWithinChanged`; an operation that focuses another group takes the focus along, and
  an app that drops a `FocusGroup` gets it back. Refused: a read of the focus as the dock records, a
  frame late.
- **A scroll moves ahead of the record**, in the box and the range of the last layout: the wheel, a
  pinch, its keys, its bars. An app moves it by command and id: `set_offset`, `set_zoom`, `pan_by`,
  `zoom_by`, `reveal`. A reveal of a row that comes with the ask waits a pass for its rect. Refused:
  the builders `pan_by`, `zoom_by` and `reveal`, which made a record hold what had been asked and
  forget it.
- **`Scroll::held_at(offset, zoom)` is the one builder that places a view**, for one that follows
  something, as a picture fitted to its pane. As egui's
  [`ScrollArea::scroll_offset`](https://docs.rs/egui/latest/egui/containers/scroll_area/struct.ScrollArea.html#method.scroll_offset).
- **A scroll's keys are those no scope around the focus claims**, by a route of its own. Refused: a
  scope of the scroll, which takes a class of keys whole and with it an app's Alt+arrow.
- **`Response::closes_overlay(ui)` makes a click close the overlay recording now**. The overlay's
  own `on_close` tells the app. As egui's `Ui::close` closes the innermost closable container
  ([docs](https://docs.rs/egui/latest/egui/struct.Ui.html#method.close)). Refused: a handle passed
  into each body, a second route to the same close.
- **An overlay a modal cancels is gone in the modal's frame**, and its `on_close` runs as that frame
  ends, for the next `update`: only the record says that a modal opened.
- **What each overlay does is its scope's** (`OverlayScope::claim`): a root that is the barrier
  senses as one and closes the menus open before it, and a body asked for at a point stays where it
  landed. So an app's overlay behaves as `Modal` and `Popup` do. Refused: a call for each, which an
  overlay of an app's has to know of.

## Behavior

- **A button takes its label in `new`**, as a menu item and a text do, and one that paints its own
  face is `Button::unlabeled()`. Refused: an empty label for it, which reads as a mistake.
- **A button holds shapes and shows a selected state**, as `aria-pressed`. Refused: a container
  button; a button that keeps its own state
  ([WAI-ARIA button](https://www.w3.org/WAI/ARIA/apg/patterns/button/)).
- **A text field edits a draft of its own** and follows its value while nothing is typed. Refused: a
  `&mut String` of the app's, which the field writes in the record; a read-only field, which reaches
  typing, the edit menu, undo and the input method for one caller ([Qt
  `editingFinished`](https://doc.qt.io/qt-6/qlineedit.html#editingFinished), [GTK4
  `EditableLabel`](https://docs.gtk.org/gtk4/class.EditableLabel.html)).
- **A draft handed over on Enter stands until the value moves**, and follows it from there, so a
  refused edit stays on screen until then, a blur or Escape. Refused: following at the commit, as a
  controlled input does, which shows the old value to an app that applies a commit later, as one that
  asks a server; the draft held until the blur, whose next edit writes over a value changed from
  elsewhere.
- **A value the app puts in place of the draft ends the undo history at once**, and the old text
  shown again later does not bring it back. Refused: a second copy of the text, compared at each
  edit.
- **Left and Right go by the direction of the line**, as cosmic-text's own editor does
  (`Motion::Left` in its
  [`buffer.rs`](https://github.com/pop-os/cosmic-text/blob/main/src/buffer.rs)) and Qt's default
  logical style, which has a visual one beside it
  ([`cursorMoveStyle`](https://doc.qt.io/qt-6/qlineedit.html#cursorMoveStyle-prop)). Price: inside a
  line of both directions the caret may step against the arrow. Refused: the glyphs as drawn, for
  which the caret keeps a side at each change of direction and a selection can jump.
- **A field's edit menu is part of its session**: the session lasts while the field holds the focus
  or its own menu is open, so a pick by mouse and a press outside the menu neither commit nor close
  an editor. As Qt's `QLineEdit` sends no `editingFinished` when the focus goes to its own popup
  ([source](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qlineedit.cpp)). Refused: a
  menu that takes no focus, which no key could walk.
- **A shortcut and a close request have the open edit hand over what is typed first**, so a save
  has the text with nothing to remember, and the edit goes on. As AppKit's `commitEditing`, which a
  document sends the editors registered with it
  ([`NSEditorRegistration`](https://developer.apple.com/documentation/appkit/nseditorregistration)).
  One that reads no value says `OpenEdit::Keep`: a zoom must not apply half a number. Refused: taking
  the focus away and giving it back, which closes a number's or a label's editor.
- **The value a field gives over is the text as it ends, and a text event holds none**: a key in a
  long text would copy it. Its row is lent the draft.
- **An editable label takes the focus back after Enter and Escape**, as GTK ends an edit with
  `gtk_widget_grab_focus` for both
  ([source](https://github.com/GNOME/gtk/blob/main/gtk/gtkeditablelabel.c)). An edit that a click
  elsewhere ends leaves the focus where the click put it. Refused: no focus anywhere, where Tab
  starts over and no key reopens the name.
- **A number field whose text is no number holds the value its edit began with**, as Godot's
  `SpinBox` writes nothing where the text does not parse
  ([`spin_box.cpp`](https://github.com/godotengine/godot/blob/master/scene/gui/spin_box.cpp)).
  Refused: the last number that parsed, which egui's `DragValue` keeps: a half-typed number becomes
  the answer, and an emptied field commits a digit.
- **A toast lets presses through**, so `Popup::click_outside` takes an `Option`, which a modal has no
  use for.
- **A menu is built on a popup, never the reverse**: the popup takes a panel and defaults, and the
  menu brings its theme. Refused: menu constructors on the popup, as egui's
  [`Popup`](https://docs.rs/egui/latest/egui/containers/struct.Popup.html) has, since `Menu` is a
  widget of its own.
- **An overlay hides with the widget it was raised from**, and shows again with it: hidden, it
  paints nothing, blocks nothing and takes no key. As CSS takes an element that is no longer
  rendered out of the [top layer](https://drafts.csswg.org/css-position-4/#top-layer). Refused:
  closing it, which loses a dialog's state when its owner hides for a moment; leaving it on screen,
  blocking a window with no owner in sight.
- **A disabled overlay still takes the keys and still dismisses**, by Escape and by a press outside,
  so no key reaches the layer under it and a person can leave it. As an HTML popover's
  [close watcher](https://html.spec.whatwg.org/multipage/popover.html) is enabled whatever its
  element's state. Refused: an overlay only the app can close, whose own buttons are dead.
- **A press outside that slips still dismisses**, where it lifts outside too. HTML's
  [light dismiss](https://html.spec.whatwg.org/multipage/popover.html) compares what was under the
  press and under the release and sets no distance. Refused: the drag threshold as a limit; a drag
  that stopped over the barrier read as a second kind of click.
- **The first arrow enters a menu the pointer opened**, at the first row, the last, or a combo's
  pick, as Qt's [`QMenu`](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qmenu.cpp) does
  with no current action. Refused: focus on every open, as the
  [menu pattern](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/) of the W3C has it, which moves
  focus on a click; a rule in the shared traversal, which would know menus.
- **A combo scrolls its list, a menu's body is the app's.** The combo owns its rows, as egui's
  [`ComboBox`](https://github.com/emilk/egui/blob/main/crates/egui/src/containers/combo_box.rs)
  and Fluent's `Listbox` do. Refused: a scroll around every menu, which nests in one the app wrote
  and carries a search field above it away.
- **A popup that is not recorded is closed**, and each one on a trigger is open or closed by its own
  id. A call names the trigger alone, and the next record takes it or it is gone. So no popup opens
  by itself as a page comes back. Refused: one open state for the trigger, by which one click opens
  a second popup's and closes it again.
- **One right click raises one menu**: of those on a widget the one recorded last, so an app's menu
  on a text field replaces the field's own, and is no part of the field's session. As HTML's
  [`contextmenu`](https://developer.mozilla.org/en-US/docs/Web/API/Element/contextmenu_event) event
  lets a page put its menu in place of the browser's. Refused: both at one point.
- **A field's own menu leaves a call to an app's menu on the field**, and opens a frame later where
  there is none, as no record knows what comes after it. Refused: the field's own menu ahead of the
  app's, which no call would reach.
- **A popup raised at a point stays where it landed** until it stops fitting; one beside a rect
  is placed each frame
  ([`TrackPopupMenu`](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-trackpopupmenu)).
- **A pick over a list takes the value it shows beside options of its type**, and hands over the
  option itself (`T: Clone + 'static`). A value no option equals shows as itself and is never
  written back. Refused: an index, which the app looks up in a list that may have changed since
  (egui's `show_index`). A pick over a list the widget itself shortens or reorders gives the index,
  as a value there names no row the widget keeps.
- **One pick from a few is a `RadioGroup`**, whatever it looks like, as SwiftUI's `pickerStyle`
  restyles one `Picker`: one Tab stop, an arrow moving focus and the pick together
  ([APG radio group](https://www.w3.org/WAI/ARIA/apg/patterns/radio/)). Refused: a free-standing
  radio button, which answers no arrow; a segmented control of its own.
- **One key map per role**: a slider takes the APG slider's keys
  ([APG slider](https://www.w3.org/WAI/ARIA/apg/patterns/slider/)), a drag value the spin
  button's, leaving Left and Right to the text
  ([APG spin button](https://www.w3.org/WAI/ARIA/apg/patterns/spinbutton/)), a splitter the
  window splitter's
  ([APG window splitter](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/)).
- **How a key moves a value is public** (`AxisKeys`), as two widgets that answer one key differently
  read as a bug. A set is key pairs, and the keys it claims come of them, so a widget can have a set
  of its own, as the color field and the scroll do; a pair of characters is read as typed, so the
  Shift that types a `+` is no larger step. Refused: an enum of the roles, which leaves each other
  set to write the matching again.
- **A press asks for steps, pages or an end, one of them** (`Travel`). Refused: a struct of the
  three, which can hold a mix or nothing.
- **A step is a snap and the arrow unit**, from `min` or from zero, as HTML's step base
  ([HTML `step`](https://html.spec.whatwg.org/multipage/input.html#the-step-attribute)), applied
  where every write passes.
- **A disabled color surface lies under a veil** of the panel's color, as its data colors no look
  can dim, as libadwaita dims with `filter: opacity`
  ([libadwaita !307](https://gitlab.gnome.org/GNOME/libadwaita/-/merge_requests/307)). Refused: a
  subtree opacity in the renderer for one widget family. Cost: exact only over the panel's color.
