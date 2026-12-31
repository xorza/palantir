# Review: the public API (2026-12-31)

Scope: palantir's exported surface, and its use in Darkroom and in the examples. Site counts include
tests unless they say otherwise.

# Proposal

The API is mostly even: one builder shape, one setter style, ids and rows that work alike. The
friction sits in six places.

1. A size is always a pair, so setting one axis means spelling the other.
2. A container's response comes wrapped, in three ways.
3. A row does not say what its widget must sense, and a mismatch is silent.
4. Two constructors miss their required input.
5. A fixed id is a function, as its hash runs only at run time.
6. A few names break the naming rules, or name one idea twice.

Nothing goes for lack of a caller. What goes is a second spelling, or a type that another one covers.

## Root causes

### 1. A size is a pair

Most layout calls set one axis. The API takes both, so the caller supplies a neutral value for the
other, and there is a different neutral value for each setter.

```rust
// before                                    // after
.size((240.0, Sizing::HUG))                  .width(240.0)
.size(SizeSpec::FILL_W)                      .width(Sizing::FILL)
.min_size((120.0, 0.0))                      .min_width(120.0)
.max_size((860.0, f32::INFINITY))            .max_width(860.0)
```

- 37 of 71 `min_size` calls pass a `0.0`, and 33 of 84 `max_size` calls pass an `INFINITY`.
- `Sizing::FILL` and `SizeSpec::FILL` are two names for one thing. A reader has to know that
  `FILL_W` also means "hug the height".
- Setting one axis overwrites the widget's default on the other. `Slider` has a height of its own,
  and a caller who wants a width has to restate it.

A node holds each axis on its own, and a widget's default fills only an axis the caller left alone.
`size` stays for both axes at once. `SizeSpec`'s constants go, so `Sizing` is the one vocabulary:
`.size(Sizing::FILL)` works today.

iced has [`width` and `height`](https://github.com/iced-rs/iced/blob/0.14.0/widget/src/column.rs) as
separate setters and no pair.

### 2. A container's response comes wrapped

| Shape | Who returns it |
| --- | --- |
| `Response<E>` | widgets with no body |
| `InnerResponse<R, E>` | containers, `Popup`, `Modal`, `Button::show_with` |
| `InnerResponse<Option<R>, E>` | `Expander`, `TabbedView` |
| `Option<InnerResponse<R, E>>` | `Menu`, `PopupTrigger`: the same "the body may not run", the other way around |
| `TooltipResponse` | `Tooltip`, one `bool` that only tests read |

Rows are on `Response` alone. So each container that is clicked, dragged or given a tooltip pays with
`.response`, while Darkroom reads a body's value in five places and the examples in none.

```rust
// before                                    // after
Panel::hstack()                              Panel::hstack()
    .show(ui, |ui| …)                            .show(ui, |ui| …)
    .response                                    .on_click(ui, Action::Open);
    .on_click(ui, Action::Open);

let cell = panel.show(ui, |ui| glyph(ui));   let cell = panel.show(ui, |ui| glyph(ui));
cell.inner; cell.response.id                 cell.inner; cell.id
```

The body's value becomes a field of the one `Response`. A widget with no body has `inner: ()`. Where
the body may not run, `inner` is an `Option`, on overlays as on `Expander`. A row on a closed overlay
waits for what never comes.

A tooltip's one fact, whether it shows, becomes a read by id, as `Menu::is_open` is.

### 3. A row does not say what its widget must sense

`Response::on_drag` works on a widget that senses `Sense::DRAG`. On any other it compiles, records,
and never runs. A run confirms it: a drag row on a block that senses `CLICK` or nothing gets no action
and no message. Overlays share it: over a widget that senses nothing, a `Tooltip`, a context `Menu`
and a `PopupTrigger` never open, and over one that senses `HOVER` alone only the tooltip does.

```rust
// before: two calls that must agree         // after: the row is the request
Block::new()                                 Block::new()
    .sense(Sense::DRAG)                          .show(ui)
    .show(ui)                                    .on_drag(ui, PointerButton::Left, Action::Pan);
    .on_drag(ui, PointerButton::Left, Action::Pan);
```

A pointer row adds the sense it needs to the node it was recorded on, and so does an overlay to its
trigger: `HOVER` for a tooltip, `CLICK` for a menu or a popup. `sense` stays for what no row says: a
widget that absorbs the pointer, or one whose input a handler reads.

Flutter's `GestureDetector` does this: it "attempts to recognize gestures that correspond to its
non-null callbacks"
([source](https://github.com/flutter/flutter/blob/master/packages/flutter/lib/src/widgets/gesture_detector.dart)).
So does GPUI, whose
[`on_click`](https://docs.rs/gpui/latest/gpui/trait.StatefulInteractiveElement.html) has no setting
beside it.

### 4. Constructors that miss their input

"Required input goes in the constructor" is the rule, and two constructors break it.

- **`Button::new()` takes no label**, where `MenuItem`, `Expander` and `Text` take theirs. In
  Darkroom and the examples 84 buttons set a label and 3 do not. The three draw their own content.
- **`Panel` takes no layout of an app's own.** The constructor that does, `Panel::by`, is private.
  An app with its own `WidgetLayout` drops to a bare `Widget`, the type for a widget's author, and
  loses the theme's chrome and clip.

```rust
// before                                    // after
Button::new().label("Save")                  Button::new("Save")
Button::new().show_with(ui, |ui, text| …)    Button::unlabeled().show_with(ui, |ui, text| …)
Widget::new().show(ui, None, layout, …)      Panel::new(layout).show(ui, …)
```

`Button::show_with` also promises too much. Its body gets the app's `Ui`, yet panics if it records a
widget. It takes the bound of `RadioOption::show_with`, a `GlyphPaint` over a `Recorder`, and returns
a plain `Response`.

[iced](https://docs.rs/iced/latest/iced/widget/button/struct.Button.html) and
[egui](https://docs.rs/egui/latest/egui/widgets/struct.Button.html) both take a button's content in
`new`.

### 5. A fixed id is a function

`WidgetId::from_hash` is not `const`, so each fixed id is a function that hashes on each call.
Darkroom and the examples have about fifty with no argument.

```rust
// before                                    // after
fn search_wid() -> WidgetId {                const SEARCH: WidgetId =
    WidgetId::from_hash("palette.search")        WidgetId::named("palette.search");
}
```

`named` follows `FontFamily::named` and `EffectName::named`. It gives the id that `from_hash` gives
for the same text, so the two never disagree. The price is a `const` copy of the string hash of
`rustc-hash`, about 40 lines, which a test holds equal to the crate's.

### 6. One idea, several names

| Now | After | Why |
| --- | --- | --- |
| `UiCommands::focus`, `Recorder::set_focus`, and both `*_within` | `focus`, `focus_within` on both | a command is a verb |
| `Recorder::request_cursor`, `cursor()` | `set_cursor`, `cursor()` | a setting is `x` and `set_x` |
| `Spacing::left(self)` reads, `Corners::left(r)` constructs | `with_left(v)` and the rest on both | one word, two meanings |
| `Panel::stack(axis)`, `wrap_stack(axis)` | `Panel::along(axis)`, `wrap_along(axis)` | `along` is the word on `Stack`, `Separator` and `Splitter` |
| `TabGroupId::pane_id(self, dock)`, `DockPath::splitter_id(self, dock)` | `DockView::pane_id(dock, group)` and so on | a derived id is an associated function, its root first |
| `DockTabs::tab_menu(ui, DockTabMenu)` | `tab_menu(ui, tab, group)` | a struct for two arguments, where `body` takes them bare |
| `ScrollInput { delta: ScrollDelta { wheel, zoom } }` | `ScrollInput { wheel, zoom }` | a layer no caller wants |
| `add_shape` returns `Option<AddedShape>` | `AddedShape`, inert where nothing painted | `.animate(…)` needs no `if let` |

Single names that break a rule, with no change in shape:

- **A value's chaining setter is `with_*`**: `KeyScope::chords`, `Locator::nth`, `Locator::offset`.
- **A boolean takes a `bool`**: `HarnessBuilder::cold()`.
- **One word for one thing**: `UiPreferences::scheme` → `color_scheme`; `KeyPress::pointer` →
  `pointer_pos`; `ModalTheme::panel_material` → `material`; `AgentWindow::shot` → `screenshot`;
  `ZoomFactor::combine` → `compose`, as `TranslateScale`.
- **`from_*` converts**: `AnimationKey::of`, `TabKey::of` → `from_hash`, as `WidgetId`.
- **An error is named as its siblings**: `SvgParseError` → `ParseSvgError`, beside `ParseColorError`
  and `ParseShortcutError`.

## Target

Only what crosses between parts. The inside of a part is designed when its batch starts.

```rust
// palantir-core/src/widget_core/configure.rs
pub trait Configure: Sized {
    fn size(self, s: impl Into<SizeSpec>) -> Self;       // both axes
    fn width(self, w: impl Into<Sizing>) -> Self;
    fn height(self, h: impl Into<Sizing>) -> Self;
    fn min_size(self, s: impl Into<Size>) -> Self;       // both axes
    fn min_width(self, w: f32) -> Self;
    fn min_height(self, h: f32) -> Self;
    fn max_size(self, s: impl Into<Size>) -> Self;       // both axes
    fn max_width(self, w: f32) -> Self;
    fn max_height(self, h: f32) -> Self;
}

// palantir-core/src/widget_core/widget/mod.rs: what a widget's author reads back, per axis,
// in place of `size`, `min_size` and `max_size`
impl Authored<'_> {
    pub fn width(self) -> Option<Sizing>;       // and `height`
    pub fn min_width(self) -> Option<f32>;      // and `min_height`, `max_width`, `max_height`
}

// palantir-core/src/primitives/input/interaction/response.rs
/// `E` is the event the widget makes, `R` what its body returned.
pub struct Response<E = Infallible, R = ()> {
    pub inner: R,
    // every field of today's `Response`, unchanged
}
impl<E, R: Clone> Clone for Response<E, R> {}
impl<E, R: Copy> Copy for Response<E, R> {}
// Every row is in an `impl<E, R>` and returns `Self`, so `inner` survives a chain. A pointer row
// adds its sense to the node of `self.id`, where this record has opened one.

// palantir-core/src/primitives/identity/widget_id/mod.rs
impl WidgetId { pub const fn named(name: &str) -> Self; }  // equals `from_hash(name)`

// palantir-widgets
impl Button<'a> { pub fn new(label: impl Into<TextInput<'a>>) -> Self;    // `label` goes
                  pub fn unlabeled() -> Self;
                  pub fn show_with(self, ui: &mut Recorder, paint: impl GlyphPaint) -> Response; }
impl<L: WidgetLayout> Panel<L> { pub fn new(layout: L) -> Self; }
impl Tooltip<'_> { pub fn show(self, ui: &mut Recorder);
                   pub fn is_open(window: &Window, trigger: WidgetId) -> bool; }
impl DockView<'static, ()> { pub fn pane_id(dock: WidgetId, group: TabGroupId) -> WidgetId;
                             // and `content_id`, `strip_id`
                             pub fn splitter_id(dock: WidgetId, path: DockPath) -> WidgetId; }
```

What leaves the surface: `InnerResponse`, `TooltipResponse`, `ScrollDelta`, `DockTabMenu`, the four
`SizeSpec` constants and `Button::label`.

Ownership changes in one place: a container's response owns what its body returned. The call graph
gains one edge.

```
Response::on_drag(self, ui, button, map)          calls, as each pointer row, `Tooltip::on(..).show`,
├─ Recorder: add the sense to the node `self.id`  `Menu` and `PopupTrigger` do
│  └─ SeenIds::endpoint(id) -> Option<Endpoint>   none where this record opened no such node
└─ Ui::row(edge, map)                             as today
```

## Decisions

**`InnerResponse` merges into `Response`; bodies keep their value.** The simpler choice is a body
that returns `()`. It loses the five reads in Darkroom, which would each pass a `&mut` out of the
closure. The price of the merge is a second type parameter on the most-read type, defaulted, and a
response that is `Copy` only when `inner` is. Refused: rows on `InnerResponse` that forward, a second
route.

**`hstack` and `vstack` keep their names.** `row` and `col` are as common, and `Stack::row` exists
beside them. But the rename touches about 830 sites and makes no call clearer. Only the constructors
that take an axis change.

**`size`, `min_size` and `max_size` stay beside the per-axis setters.** They are sugar that calls
both, and a square or a full-bleed pane is one word with them.

**The rows' shape stays**: `on_*` takes a map, never an `Option` or a unit closure, as recorded.

**`Window::response_for` stays exported, and its document changes.** `src/ui/AGENTS.md` refuses it on
`Window`, as `update` would read a level the edge has left. Widget handlers get a `Window` and need
it. The entry should say so, and that `update` reads the action instead.

**`Text::style` stays a whole `TextStyle`.** Darkroom's nine text helpers rebuild a style from
`ui.theme().text` in each record. First Light holds its tiers as `const TextStyle`s and passes
`&SMALL`. Darkroom builds palantir's theme itself, so its theme can hold tiers too, and `style` keeps
one shape on every widget. Refused: a `style` of partial overrides on `Text` alone.

**The headless facts stay as they are**, an entry each in the builder and on the host. Refused: one
`SystemFacts` struct. Nearly every call sets one fact, so each would grow to a struct with a `..` tail,
and a setter that takes all four resets the three a test did not name. Refused too: an `Option` in the
builder to match the setter.

**`Expander` takes no `gap`.** It is a widget over an app's own children, which by `AGENTS.md` has one,
so the rule names the exception.

**A row on the focus does not make its widget focusable.** A sense only lets the pointer in, while
`focusable` puts a stop in the window's Tab order, which its author decides.

**`with_*` sets one edge or side, on `Spacing` and `Corners` alike**, and the bare names only read, as
each value's chaining setter is `with_*`. Refused: `Spacing::left(8.0)` as a constructor, as iced's
[`padding::left`](https://github.com/iced-rs/iced/blob/0.14.0/core/src/padding.rs), which needs new
names for the readers and sets no second edge.

**These pairs only look alike, and stay.** `Popup::click_outside` takes an `Option`, as `None` is a
toast that lets presses through, which a `Modal` never does. `MenuSeparator` stays, as a `Separator`
that knows the menu's theme slot singles out one user. `RadioGroup::look` picks a kind of drawing,
where `style` overrides a theme slot. `stop_editing` stays beside `start_editing` and `is_editing`,
GTK4's three names, and `UiCommands::end_edit` is what a widget's author calls.

# Plan

Each batch leaves the gate green, with `docs/API_SURFACE.md` regenerated in it. A batch that changes
an exported item changes Darkroom in the same round.

## 1. One axis at a time

`scene/node/`, `widget_core/configure.rs`, `primitives/layout/sizing.rs`, all callers.

- [ ] Design the inside: how `Node` holds each axis, and `Node::split`, which sizes the body by both.
- [ ] `Node::{size, min_size, max_size}` become per-axis. A minimum above its maximum still raises it,
      on that axis alone; a default still yields to the bound the caller set. The tests of both move.
- [ ] `ConfigureDefaults::default_size` and its siblings fill per axis. Test: `Slider` with only a
      width keeps its themed height.
- [ ] `Authored` reads per axis; `Separator`, `DragValue` and `EditableLabel` follow.
- [ ] Add the six setters; drop `SizeSpec::{FILL, HUG, FILL_W, FILL_H}`; rewrite the callers.
- [ ] Each constructor's doc states its default size. Darkroom has 32 `.size(SizeSpec::HUG)`; remove
      those that restate one.

## 2. One response

`response.rs`, `inner_response.rs`, `ui/rows.rs`, `ui/handling.rs`, every `show`, all callers.

- [ ] Design the inside: the bounds of `pass_events` and of the constructors that take a `&Response`
      (`on`, `below`, `context`, `beside`). `making` drops `inner`, as it changes the type anyway;
      Darkroom's port row uses it to treat a cell and the glyph in it alike.
- [ ] `Response<E, R>`; `InnerResponse` goes, its test helper moves to `Response`.
- [ ] `Menu::show` and `PopupTrigger::show` return `Response<OverlayClose, Option<R>>`. A closed one is
      idle and still costs one lookup.
- [ ] `TooltipResponse` goes for `Tooltip::is_open`.

## 3. Rows that ask for their sense

`ui/rows.rs`, `ui/recorder.rs`, `scene/`, `tooltip/`, `popup/`, `menu/`, all callers.

- [ ] Design the inside: a node that is recorded takes one more sense, found by `SeenIds::endpoint`,
      ahead of whatever hashes or caches the node.
- [ ] Each pointer row, `Tooltip`, `Menu` and `PopupTrigger` adds its sense. Tests: each alone on a
      bare `Block` runs or opens, and a block with none still lets the pointer through.
- [ ] Remove the `sense` calls that a row now covers. Darkroom's preview picture attaches its click row
      only where there is an image, in place of a sense that turns it off.

## 4. Constructors and ids

`button/`, `panel/`, `widget_id/`, `common/hash/`, all callers.

- [ ] `Button::new(label)`, `Button::unlabeled`, and `show_with` over a `GlyphPaint`, whose doc says
      that a button's paints in the button's own space.
- [ ] `Panel::new(layout)` in place of the private `by`.
- [ ] `WidgetId::named`, with a test that it equals `from_hash` for every length from 0 to 200 bytes
      and for text that is not ASCII; fixed-id functions become constants.
- [ ] The doc of `id_salt` says when a salt is needed. It says that colliding siblings are flagged,
      which is true of salts alone: ids from one call site are told apart quietly. Remove the salts
      that are not needed.
- [ ] Darkroom's theme holds its text tiers as `TextStyle`s; its nine helpers go.

## 5. Shapes of the small types

Section 6's table, the rows that change a signature.

- [ ] `ScrollInput { wheel, zoom }`. `pan` and `wheel_zoom` move to `WheelDelta`, and both call the
      length of a line `line_height`, checked alike.
- [ ] `add_shape` returns an inert `AddedShape`; its entry in `src/shape/AGENTS.md` follows.
- [ ] `with_left` and the rest on `Spacing` and `Corners`; `Corners::{top, bottom, left, right}` go.
- [ ] The dock's ids and `tab_menu`.
- [ ] `AGENTS.md`'s rule on `gap` names `Expander` as its exception.

## 6. Renames alone

No change in behavior.

- [ ] The rest of section 6: `focus`, `set_cursor`, `along`, and the list of single names.

## 7. Faults

- [ ] A `ColorButton` and a `PopupTrigger` on one trigger give both panels the id
      `PopupTrigger::popup_id(trigger)`, though each keeps an open state of its own. Shown together,
      the second gets another id and `popup_id` names the picker. `ColorButton` gives its panel an id
      of its own.
- [ ] `separator_theme.rs` names a `thickness` override that does not exist; `text_edit/mod.rs` names
      `ui.theme().text_edit`; `color_picker_theme.rs` and `tooltip_theme.rs` have links with the wrong
      label; the crate doc says that `record` takes a `Ui`, and its list of `chrome()` widgets lacks
      `Canvas`.
- [ ] `src/ui/AGENTS.md` says that `Window::response_for` serves handlers, in place of refusing it.
- [ ] The docs of `on_pointer` and `PointerWake` do not say that `Left` arrives for every wake.
