# The stock widgets' theme

What a theme is, and how a window shows one, is core's: `crates/palantir-core/src/theme/AGENTS.md`.

- **The stock widgets have one part, `WidgetsTheme`, not one each.** A widget pays one lookup, and
  a slot left out of the recipe does not compile.
- **A widget's look lies in the widget's folder**, as `button/button_theme.rs`, as iced keeps a
  button's style [beside the
  button](https://raw.githubusercontent.com/iced-rs/iced/master/widget/src/button.rs): the two
  change together, and an app's own widget is laid out the same way. A look several widgets wear
  goes to the one it is named for. Refused: `theme.rs` in each folder, two dozen files of one name;
  a folder of all the looks, which a new widget edits.
- **A theme file is a layer under the widgets, wherever it lies**: it imports other theme files and
  no widget. `WidgetsTheme` is made of them and each widget reads it, so a theme file that knew its
  widget would tie all the widgets in a circle.
- **A recipe stands on core's public API alone**, as the widgets do, so an app's own part is made as
  well as the stock one: `widget::file` checks a file's numbers and `FloatMaterial::try_dress`
  frosts a surface.
- **The stock themes frost their floats**: one `Material` under each float's fill, held in the
  float's slot beside its panel (`material`, the modal's `panel_material` and `scrim_material`),
  which the float draws as a shape under the panel. Refused: opaque defaults, which make an app
  build its themes again to frost them; a token per look, three spellings of a choice one material
  holds; a material on a look, which every themed widget would carry for the floats alone.
- **A color chip wears a button's slot**, the color its fill, under the frame's border.
- **Every text a stock recipe paints holds 4.5:1 in each live state**, on the ground it shows over;
  a test walks the slots of `Theme`, so a new one fails to compile until its ground is stated. So a
  picked menu row wears the row's own ink and its tick marks it, and a fill under text is the
  strongest wash of the accent that keeps the text there, on every ground it lies on. Refused: a
  test over a hand-written list of pairs, which three recipes under the floor escaped; a fixed alpha
  for a wash, which took a dark drag value's figures to 2.28:1.
