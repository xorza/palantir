# What the widgets take from core past its public API (2026-12-29)

Counted at `8caf5fac2`, ahead of the move of the widgets to core's public API, which the top
`AGENTS.md` decides under **Crates**.

**How.** In a copy of the tree each `#[doc(hidden)]` item of `palantir-core` also got
`#[deprecated]`, and `cargo check -p palantir-widgets --lib` listed each use with its place. It
counts shipped code alone, no tests. It misses what `parts` exports with no mark of its own, some 20
names more (`KeyMatch`, `PanBand`, `ScrollAxes`, the checkers of `domain`), so the figures are a
floor.

## 174 hidden items, 618 uses

| Group | Items | What it is |
| --- | --- | --- |
| scroll | 44 | the scroll node, its bars' definition and arithmetic, what a record reads of the layout |
| overlays and focus | 34 | an overlay's opening and landing, the focus a key moves, relayout, cascade reads |
| plain helpers | 24 | `Axis::main`, `Chrome::validate`, `Key::same_key`, `Size::deflated_by` |
| a node taken apart | 22 | `Node` and each of its 17 fields, `NodeMode`, `Widget::node`, `Widget::ident` |
| text | 13 | a text position with its side, hits and carets of it, the keys a field holds |
| theme and paint helpers that core ships for the widgets alone | 10 | `CheckboxTheme::check_polyline`, `ExpanderTheme::arrow_angle` |
| parts of a widget | 12 | `Recorder::handle`, `On`, `handle_events`, `pass_events`, `Response::making` |
| GPU view | 8 | `RecordedView`, `ViewContent`, `Recorder::gpu_view` |
| state rows and resources | 5 | `Recorder::set_state`, `remove_state`, `Window::resources` |
| layout mode of a radio group | 3 | `LayoutMode` and two of its cases |

- **Every one of the 32 widgets uses at least one.** 12 use one or two, a checker or a theme helper:
  block, button, checkbox, color field, color strip, grid, panel, progress bar, separator, spinner,
  switch, text.
- **Three hold most of it**: the scroll 64 items, the text field 37, the drag value 33.
- **17 of the 30 handlers that take a widget's input answer for another widget**, whose part it is,
  in 10 widgets: tabs, popup, scroll, splitter, color picker, text field, radio group, combo box,
  menu bar, dock.

## Where each hidden item goes

`+` is a new public item, `=` one that is public already.

| Hidden today | Fate |
| --- | --- |
| `hold_scroll`, `hold_anchor`, `hold_widget`, `hold_fit`, `hold_view`, `request_relayout`, `ScrollHold`, `RowFit`, `PannedContent` | + `Recorder::tracked` over a fn of the widget |
| `Window::is_disabled`, `Window::input`, `WidgetInput::ends` | + `Window::response_for`; the place of the pointer by `pointer_local` |
| `Window::cascade`, `Input::arranged` | = `is_within`, `layout_rect`; + `is_shown` |
| `focus_is_told`, `focus_returns_into` | + `Window::is_focus_lent`; the dock compares the group it last recorded |
| `pass_stamp` | = `record_frame_idx`, with a scroll noted once by its id |
| `scroll_content`, `content_floor`, `arranged_scale`, `probe_text` | + as they are |
| `Recorder::handle`, `handle_events`, `pass_events`, `Response::making`, `parts::On` | + the same on `Response` |
| `Recorder::click_on` | = a handler of the shortcut, + `UiCommands::click` |
| `response_here` | = `Widget::leaf().id(id).disabled(disabled).response(ui)` |
| `focus_by_key`, `acted_by_key` | = `UiCommands::focus`, which knows it runs for a key |
| `change_state_in` | = `change_state`, and the bar's next record does the rest |
| `close_overlay` | = `Menu::close` |
| `type_into`, `end_edit`, `set_focus`, `set_focus_within` | + as they are |
| `holds_keys`, `request_ime_area_in` | = `ime_preedit` and `request_ime_area`, which ask it themselves |
| `set_state`, `remove_state`, `set_singleton` | = `with_state`, `with_singleton` |
| `recording_inherited`, `has_auto_id` | + `is_shown`; = `default_id` |
| `Node`, its 17 fields, `NodeMode`, `LayoutMode`, `Widget::node`, `ident`, `set_scroll_axes` | + `split_frame`, `split_body`, `configured_as` |
| `add_sense` | = `authored().sense()` and `sense` |
| `fit_scroll_content` | core does it as the node opens |
| `record_box`, `MaterialBox` | + `record_material` |
| `take_presses` | a swatch of two nodes |
| `Widget::scroll`, `ScrollAxes` | + `scroll`, `scroll_layers` |
| `scrollbars`, `scrollbar_def`, `ScrollbarsDef`, `BarGeometry`, `ScrollBounds`, `PanBand` | + `placed`, `place_by`, `Place`, `PlacedChildren`; the arithmetic in the scroll |
| `Barrier::SENSE`, `overlays`, `Anchor::is_point`, `held_at` | `OverlayScope::claim` does it |
| `OverlayScope::is_opening`, `is_cancelled` | + as they are |
| `MenuLanding::land`, `enter_by_arrow` | the widgets crate, with the type |
| `TextPos`, `TextAffinity`, `TextProbe::caret`, `hit`, `is_rtl`, `row_range`, `is_hard_break` | + as they are |
| `KeyPress::types_text`, `Key::same_key` | = `KeyPress::class`, `==` |
| `Window::resources`, `ImageHandle::update` | + `TexelSurface` |
| `ColorModel::slice`, `HUE_BLOCK` | + `ColorModel::fill_plane`; = `ColorCoords::to_color` for a strip |
| `gpu_view`, `RecordedView`, `ViewContent`, `GpuPaintRef` | + `Recorder::gpu_view`, `ViewContent` |
| `validate` of a chrome, a color, a stroke, a font, `metrics_valid` | + `Chrome::is_valid`, `domain::is_font_length`; = `domain::is_color` |
| `tile_size`, `over`, `content_inset`, `intern_fmt`, `TextInput::is_empty` | + as they are |
| `Axis::main` and 5 more, the theme helpers, `CursorIcon::resize_along`, `Size::deflated_by`, `libm_powi`, `is_approx_zero`, `flag_set`, checkers of `domain` | private fns of the widgets |
| `ContentHash::of`, `ButtonTheme::look`, `PointerButton::ALL`, `Response::button`, `MAIN_IS_NO_OVERLAY`, `page_step` | = `WidgetId::from_hash`, `StatefulLook::pick`, the fields of `Response`, `ScrollDelta::pan` |

## The prototype

In a copy of the tree, at the same commit, with the unit tests of core, the widgets and
`palantir-tests`.

- **`tracked` in place of all five `hold_*` and all five `request_relayout`**: the 735 widget tests
  pass. One number in a test moved, for the better: a strip that grows from 4 tabs to 6 with the
  second one selected records once, not twice, as that chip stays where it was. The strip no longer
  compares its keys and its chevron with the last frame's.
- **A reveal needs one thing kept**: where it took the chip to be, until a layout leaves it there.
- **A focus moved by a handler of a key shows its ring**, with `focus_by_key` and `acted_by_key`
  unused: every test passes.
- **The dock on `is_focus_lent` alone**: every test passes, once a group moved under an overlay
  waits until the focus comes back.
- **`request_ime_area` that asks who holds the keys**: `request_ime_is_a_per_pass_level` asks for a
  widget with no focus, and has to give it one.
- `ui::Ui` grew by 56 bytes, to 3360, for the store of tracked reads. The store has to sit past
  `window` in the module order.
- **Not prototyped**: `placed`, the splits, `TexelSurface`, `handle` on `Response`.

## A node taken apart in four places

Which side of the split gets what the caller set. The size and its bounds, margin, alignment,
position, grid cell and visibility go to the outer node in the first three.

| Where | `transform` | input flags, tab index |
| --- | --- | --- |
| `Node::split_frame`, for a box over a material | inner | inner |
| `RangeWrappers::split`, drag value | outer | inner |
| `ScrollWrappers::split`, scroll | refused | outer |
| `Node::adopt_placement`, the editor in a chip's place | left out | adopted |

Under a `transform` of 10 px to the right, a drag value's box stays at x = 0 without a range fill
and moves to x = 10 with one. `Configure::transform` says that a widget's chrome stays.

## Outside

- **Who has a widget of its own today**: the showcase, `Stepper` and a dial. Darkroom composes stock
  ones.
- **iced**, at `1778a67`: no `doc(hidden)` in `iced_core`, `iced_runtime` or `iced_widget`, so its
  widgets use what any crate can. An app gets that level under a feature, `advanced`
  ([`advanced.rs`](https://github.com/iced-rs/iced/blob/master/src/advanced.rs)).
- **Masonry**, at `ca9a62e`: 6 in `masonry_core`, none of them a widget's hook, and `masonry`
  re-exports its modules whole
  ([`lib.rs`](https://github.com/linebender/xilem/blob/main/masonry/src/lib.rs)).
- **Why theirs is small**: a widget there is an object that gets its events, tests which part was
  hit and draws itself, as Masonry's splitter does with its bar
  ([`split.rs`](https://github.com/linebender/xilem/blob/main/masonry/src/widgets/split.rs)). A part
  is no node, so nothing has to join it to its whole. In palantir a part is a node with an id, and a
  route joins the two.
- **egui**, at `74e4dac`: the widgets are in the crate itself, beside 236 uses of `pub(crate)`.
