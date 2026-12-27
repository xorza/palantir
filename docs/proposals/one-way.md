# One way to do each thing

An audit of 2026-12-27 for a result the public API gives by more than one route, and for public
types that cost more to understand than the lines they save. A shorthand stays only where call sites
get much shorter. Counts are call sites in the two showcases and examples / in Darkroom's crates.
Line counts are estimates; nothing here is built or measured yet.

Each batch leaves the gate green and stands alone. An item is deleted as it lands, and a decision
that lasts moves to the `AGENTS.md` of what it governs. Batch 1, the insides, is done.

## 2. Public: a setter that spells another

- [ ] **`Configurator` out.** Each of the 45 `Configure` setters is written twice, consuming and
  borrowing. `configure()` returns `&mut Widget`, and the setter is written once. A widget's author
  changes one return type (3 in the showcases), an app nothing. About −350. Cost: a caller with
  `&mut Widget` can swap the whole widget, which `Configurator` hid.
- [ ] **`hidden`, `collapsed`, `clip_rect`, `clip_rounded` out** for `visibility(..)` and
  `clip(ClipMode::..)`. The first two are 0/0, the last two 21/3, beside `clip(..)` 2/2. Overturns
  the `visibility` / `hidden` example under Names in `AGENTS.md`.
- [ ] **Text setters of `TextEdit` and `EditableLabel` out**, eight each, 0/1 in all: one
  `text_style(TextStyleOverrides)`. `Text` keeps its own.
- [ ] **`.chrome()` of the five floats and `Modal::scrim` out**, 0/0: `.style(..)` holds both.
- [ ] **`Scroll`**: `overlay_bars`, `hidden_bars` out for `bar_mode(..)`, `zoomable` for
  `zoom_config(..)`.
- [ ] **`on_operation` out, and `on_event` hands its event by value**: `.on_event(ui,
  Action::Dock)`, where all 5 callers now unpack a reference. `on_close` stays, as its name says
  what happened.
- [ ] **`Grid<Rows, Cols>` to `Grid<'a>`** over two slices: `.rows(&[Track::HUG, Track::FILL])`.
- [ ] **`Popup::anchor` with `anchor_widget`** to one setter of the widget and its side; no caller
  sets one alone.
- [ ] **`ComboBox::labeled` and `TabbedView::labeled` renamed `new`**, the form without a label fn
  out (`ComboBox` 5/0 beside 10/3).
- [ ] **`WindowConfig::with_desktop_pos` and `with_maximized` out** for `with_geometry`, which
  Darkroom rebuilds by hand from the two.
- [ ] **`on_secondary_click` renamed `on_right_click`**, as the button, `Response::right` and the
  harness say it.
- [ ] **`Harness::scroll_pixels` and `scroll_notches`** to `scroll(at, WheelDelta)`, as `PlayStep`.

## 3. Public: values and types

- [ ] **`Chrome`: seven `From` impls and `with_paint` out** for `new` and `rounded`. No setter takes
  an `impl Into<Chrome>`.
- [ ] **The four-tuple of `Spacing` and `Corners` out.** `.margin((0.0, x, 0.0, 0.0))` hides which
  edge it sets, in left-top-right-bottom order where CSS starts at the top. `Spacing` gets
  `with_top` and its three twins, `Spacing::ZERO.with_top(x)`, as most callers set one edge.
- [ ] **`Gradient::radial(ramp)` and `conic(ramp)` centered**, `centered_*` out; another placement
  is `Gradient::new(geometry, ramp)`.
- [ ] **`RgbaF32::srgba` out** for `BLACK.with_alpha(0.28)` and `srgb(..).with_alpha(..)`.
- [ ] **`From<SrgbaU8>` out** of `RgbaF32`, `Brush`, `Paint` and `Chrome` for `from_srgba8`.
- [ ] **`PaintAnimation`'s fields private**, with `PaintChannels`, `PaintRange`, `PaintSteps` and
  `PaintTiming`, 0/0; its setters say the same.
- [ ] **Types out**: `ThemeSlot` (a trait no code is generic over: `plan` becomes a method of each
  theme), `CheckState` (it is `Selection`), `ComboBoxList` (its fns move to `ComboBox`),
  `FontSource` (it is `Cow<'static, [u8]>`).
- [ ] **`Animatable` without `Lerp`**, which no motion calls, and the struct-level `settle_eps`,
  which only a test uses.
- [ ] **Conversions out**: `From<Sizing> for SizeSpec`, `From<(HAlign, VAlign)> for Align`,
  `From<Material> for MaterialPaint` with a bare `Material` as a paint, `From<Chrome> for
  WidgetLook`, `From<QuadraticBezier> for CubicBezier`.
- [ ] **Constructors out**: `Track::new`, `TranslateScale::from_translation` and `from_scale`,
  `Panel::wrap_stack`, `Separator::along`, `HarnessDepth::gpu_float`, `Locator::id`.
- [ ] **Crate-private**: `with_state_or_insert_with`, `peek_pointer_pos` and `peek_modifiers` (0/0,
  and a wrong one paints stale), `Configure::add_sense` and `adopt_placement`, `Popup::layer`,
  `Response::button`, `is_drop_within`, `Harness::frame_value`, `step` and `advance_frames`. `fmt`
  of `Recorder` is hidden from the docs, for the `fmt!` macro.

## 4. Call sites alone

- [ ] **The short form where a setter takes it**: `.size((240.0, Sizing::HUG))` for
  `Sizing::fixed(240.0)`, `Chrome::rounded(c, 8.0)` for `Corners::all(8.0)`, `.padding((8.0, 0.0))`
  for `Spacing::xy(..)`. The docs teach it, and about 260 sites write the long one. No lint can hold
  it.

## Kept

- **`hexa` beside `hex`**: `0xRRGGBBAA` is a form colors are written in, and a fraction would not
  give its byte.
- **`Chrome::rounded`, `with_border`, `with_fill`, `FILL_W`, `grid_cell((r, c))`, `settle`,
  `on_shortcut`, `Shortcut::ctrl`, `WinitHostBuilder::title`, `Harness::new`, `fmt!`**: each is used
  widely and saves a nested call.
- **`with_singleton`**: an id fn a caller must write is longer than the call.
- **`OffscreenHost` beside `Harness`**: one draws into a caller's texture, the other is a test's.
- **`Configure`, `Behavior`, `App`, `Locate`, `DockTabs`, `GpuPaint`**: an app implements them.
- **`PaintSink`, `PaintPayload`, `ClosedShape`, `Mapping`, `TypedStore`**: each has many users, or
  holds a measured cost.
- **The derives and `flag_set!`**: by hand, `Lerp` is 37 impls where a forgotten field is silent.
- **`shared_key!`**: two tables of 26 keys that drift apart are a silent shortcut bug.

## Open

- **Facts of a headless host in the builder and by a setter** (system scale, refresh rate, scheme,
  reductions). Setters must stay, as tests change them mid-run. Out of the builder: one route, and
  about 12 callers lose their one-line build. Pick: leave them, as the builder is how each other
  fact is said.
- **`Menu::at` beside `Menu::for_id` with `open_at`**. `at` alone is why `Menu` has a type
  parameter. Darkroom's canvas menus use it and hold the open state themselves. Pick: try the move
  in Darkroom first.
- **`Theme::dress_floats` beside `Metrics::float_material`**. The first panics where the second
  leaves a float opaque. Pick: out, unless a theme made without a palette is to have a material.
- **`IconTable::baked`**. No generator or caller stands in the tree. Pick: out, unless one lives
  elsewhere.
- **`Libm`** (a trait of 25 methods, half unused). Darkroom's `common::Libm` is its twin, so both or
  neither. Pick: neither for now.
