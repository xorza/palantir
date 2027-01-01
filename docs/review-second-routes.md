# One route to each answer

`worn` set a widget's style beside `style(s)` and skipped its check. A search for more like it
across the crates and the examples found no second way around a check. It found two questions core
answers in two ways that disagree, and a set of crate-private methods that only repeat another
spelling.

## What is wrong

**A handler and a record disagree on a widget disabled while it is held.** `Input::response` fills
in the presses of a disabled widget and leaves each reader to clear them, by
`Response::settle_disabled`. `Recorder::response_for` and `Recorder::response_here` do, and
`Window::response_for` does not:

```rust
// a button held, then disabled
h.shown().response_for(id).left   // None
h.window().response_for(id).left  // Held
```

`Response::disabled` says that `true` empties the presses, so the second is wrong, and it is the one
each widget's handler gets. The broken invariant is that a `Response` leaves `Input` half made.

**"Is it this widget, or in it" has two answers for a widget no frame has shown yet.**
`Cascade::is_within` calls itself self-inclusive, but looks both ids up first, so for such a widget
it says no even of the widget itself. Four places add `id == ancestor ||` by hand
(`Input::focus_is_in`, `WindowParts::is_in`, `Focus::holds_keys`, `Pointer::is_over`), and the
public `Window::is_focus_within` does not. So in the record that focuses a new widget,
`Response::focused` is true and `is_focus_within` of the same id is false.

**Some crate-private methods only respell another one.** Each makes a reader check whether the two
differ. They are listed under *The removals*.

## Target

### `Response` leaves `Input` whole

```rust
// input/mod.rs
/// What says that a widget is disabled.
#[derive(Clone, Copy, Debug)]
pub(crate) enum DisabledBy {
    /// The arranged frame.
    Arranged,
    /// The record under way, whatever the arranged frame says.
    Record(bool),
}

impl Input {
    /// `id`'s response. A disabled widget shows no press, also of one it held as it was disabled.
    pub(crate) fn response(&self, id: WidgetId, resolved_at: usize, by: DisabledBy) -> Response;
}
```

```
Window::response_for      → Input::response(.., Arranged)
Recorder::response_for    → Input::response(.., Record(true) in a disabled scope, else Arranged)
Recorder::response_here   → Input::response(.., Record(own || inherited.disabled))
```

`Input::response` settles `disabled` first and reads the buttons and the press edge only where it is
false. So `Response::settle_disabled` and `clear_interaction` go, and no reader can forget them.
`ShownFrame::response_for` goes too: a `ShownFrame` derefs to its `Window`, whose answer is now the
same, so `frame.response_for(id)` stays as it is written. Where the pointer is stays filled in, as a
tooltip on a disabled widget needs it.

### A widget is always within itself

```rust
// cascade/mod.rs
/// Whether `descendant` is `ancestor` or sits in its subtree. A widget is within itself also where
/// the latest run holds none by its id; else both must be in it.
pub(crate) fn is_within(&self, descendant: WidgetId, ancestor: WidgetId) -> bool {
    descendant == ancestor || /* the subtree test, as today */
}
```

`Input::focus_is_in` goes for `Input::is_focus_within`, and `WindowParts::is_in` for
`Cascade::is_within`. `Focus::holds_keys` and `Pointer::is_over` drop their `==`. The comparison
comes before the two hash lookups, so a widget asked about itself costs less than today.

`Window::is_focus_lent` follows the same rule, by which a new widget that holds the focus lends it
to none. An overlay that closes gives the focus back only to a holder that can take it, so
`Focus::returns_into` asks that too: else a widget that is gone is said to get it back. And only a
focus that sits in an overlay is lent: today one in the main window is, for a widget in a popup.

### The removals

None skips a check or does work of its own, so behavior stays.

| Removed | Callers use |
|---|---|
| `drop_evicted`, `turns_rasters`, `flush`, `purge`, `render_batch` of `TextBackend` and of `IconBackend` | the same of their `pass`, open to the crate (`turns` for `turns_rasters`, `pass.atlas` for `drop_evicted`) |
| `Input::asks_frame()`, `Cascade::hit_rows()` | the public field it returns |
| `Input::silenced` | `self.scopes.silences`, as `is_granted` does |
| `Input::set_focus_within` | `enter_focus(.., FocusCause::Program)` |
| `Sense::pinches` | `contains(Sense::PINCH)`, as its neighbors test a scroll |
| `ThemeSet::push_copy` | `push(slot.copied())`, beside `push(slot.clone())` |
| `TextStore::recorded_str` | `interned().resolve(text.span)` |
| `valid::chrome` | `valid::style(&chrome)`, as `Chrome` is a `ThemeSlots` |
| `PlaneCtx::{brush_source, gradient_row}` | `self.gradients`, as the rest of the file does |
| `blur_layout::level_extent`, `BlurPlan::level_size` | one `blur_plan::level_extent(surface, level)`, exported through `parts` |
| `parts::extent` | nothing: no crate reads it |
| `Harness::settled` (internals) | `h.session(&mut app).settle().unwrap()` |
| `Harness::pointer_left` (internals) | `h.on_input(InputEvent::PointerLeft)`, as other tests write |

Where a type has a `new` and a `Default` that agree, one stays. `RenderBuffer`, `Frontend` and the
showcase's `ParkedIcons` derive `Default` and lose `new`, as each field starts at its own default.
`MapState` and `GenerationalSlab` keep `new`, and `ExpiryWindow` keeps `NEW`, which a `const` reads;
their `Default` goes.

## Decisions

- **What disables a widget is an argument, and a disabled widget's presses are never read.**
  Refused: one more `settle_disabled` call, in `Window::response_for`, which mends this reader and
  leaves the next to forget it; the clearing kept inside `Input::response`, which fills in what it
  then empties.
- **`ShownFrame` has no `response_for` of its own.** It is a second spelling of `Window`'s, which
  `AGENTS.md`, *Public API*, lets go. Refused: a forward to it, as the two drifted apart once.
- **A widget is within itself, shown or not**, in the public `Window::is_within` and
  `is_focus_within` too. DOM's [`contains`](https://dom.spec.whatwg.org/#dom-node-contains) covers
  the node itself and asks for no place in the document. Whether the last frame held a widget is
  `layout_rect`'s to answer, `None` where it did not. Refused: the focus check alone, which leaves
  the comparison written by hand at each caller; the lag as documented, by which `focused` and
  `is_focus_within` disagree for a frame.
- **The raster backends show their `pass`.** `TextBackend`'s is open already, and the ten forwards
  hide nothing of it. What each backend does itself (`prepare_batch`, `end_frame`) stays on it.
- **The widgets keep their own asserting number checks.** `AGENTS.md`, *Public API*, holds core's
  crate-private, as a caller wants to test a value, not to panic on it. Nothing found speaks
  against that, and a test holds the two sets of messages equal.
- **These look like second routes and stay.** `TextEdit::overrides` hands over in one call what
  `EditableLabel` has checked. `StoreRule::step` is the one way to set a step. `Placement::with_*`
  are the chaining setters a value type has. A setter repeated on each widget is decided in the
  widgets' `AGENTS.md`.

## Plan

Each batch leaves the gate green.

1. **The two disagreements.** `DisabledBy` and the three readers, with the comments on `EntryRow`
   and `HitRow` that name `settle_disabled`; `ShownFrame::response_for` goes, from `ui/AGENTS.md`
   and, by `cargo surface`, from `API_SURFACE.md` too; `is_within` and its four sites, with the docs
   of `Window::{is_within, is_focus_within}`, which say what the last frame held.
   `Window::is_focus_lent` and `Focus::returns_into` follow. Tests, each failing today: a button
   held and then disabled has no press in `Window::response_for`, its `disabled` true and its
   `pointer_over` kept, in place of `a_disabled_response_drops_the_interaction_half`, whose method
   goes; in the record that focuses a new widget, it is within itself and not within its parent; a
   disabled or gone holder gets no focus back, and a widget in a popup lends none to the main
   window. Deletes the entry in `docs/ISSUES.md`.
2. **The removals**, with no change in behavior and no new test. The doc of
   `WgpuBackend::atlas_list`, which speaks of texels where it returns the page list, is mended with
   them.

When both have landed, this file is deleted.
