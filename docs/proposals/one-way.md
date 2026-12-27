# One way to do each thing

An audit of 2026-12-27 for a result the public API gives by more than one route, and for public
types that cost more to understand than the lines they save. A shorthand stays only where call sites
get much shorter. Counts are call sites in the two showcases and examples / in Darkroom's crates.
Line counts are estimates; nothing here is built or measured yet.

Each batch leaves the gate green and stands alone. An item is deleted as it lands, and a decision
that lasts moves to the `AGENTS.md` of what it governs. Batches 1, the insides, 2, the setters,
and 3, the values and types, are done.

## 4. Call sites alone

- [ ] **The short form where a setter takes it**: `.size((240.0, Sizing::HUG))` for
  `Sizing::fixed(240.0)`, `Chrome::rounded(c, 8.0)` for `Corners::all(8.0)`, `.padding((8.0, 0.0))`
  for `Spacing::xy(..)`. The docs teach it, and about 260 sites write the long one. No lint can hold
  it.

## Kept

- **The text setters of `TextEdit` and `EditableLabel`, `chrome` of the floats, `Modal::scrim`,
  `WindowConfig::with_desktop_pos` and `with_maximized`**: one call for a one-off, where the other
  route builds a struct.
- **`Gradient::radial`, `conic` and their `centered_*`, a bare `Material` as a paint, the
  conversions of `SrgbaU8` and into `Chrome`, a `(HAlign, VAlign)` as an `Align`,
  a `Sizing` as a `SizeSpec`, `TranslateScale::from_translation` and `from_scale`, `RgbaF32::srgba`,
  the four-tuple of `Spacing` and `Corners`, `HarnessDepth::gpu_float`**: each spares its call
  site a nested value.
- **`Track::new`, `Panel::wrap_stack`, `Separator::along`, `From<QuadraticBezier> for
  CubicBezier`**: each is the one route for a sizing or an axis picked at
  run time, or for the curve.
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
