# Themes

- **A theme file names only fields palantir knows**: every type a file reaches derives
  `#[serde(deny_unknown_fields)]`, so a misspelt or renamed field fails the load naming itself and
  its place, as serde documents for a format whose fields are fixed
  ([container attributes](https://serde.rs/container-attrs.html#deny_unknown_fields)), and
  Darkroom's palette does. A theme bundle is a named field, never `#[serde(flatten)]`, which serde
  documents does not work with it ([flatten](https://serde.rs/attr-flatten.html)); a test sweeps an
  unknown field through every struct of the stock theme. Refused: a catch-all flattened map
  checked after the load, a second route beside the attribute; warnings through `serde_ignored`,
  a dependency for a typo that still loads as a default.

- **`Metrics` carries the type ramp**, Fluent 2 by default. Refused: a size a recipe sets by hand,
  which an app's ramp cannot reach
  ([Fluent 2 typography](https://fluent2.microsoft.design/typography)).
- **The stock themes frost their floats**: one `Material` under each float's fill, held in the
  float's slot beside its panel (`material`, the modal's `panel_material` and `scrim_material`),
  which the float draws as a shape under the panel. Refused: opaque defaults, which make an app
  build its themes again to frost them; a token per look, three spellings of a choice one material
  holds; a material on a look, which every themed widget would carry for the floats alone.
- **Frosted glass holds its ink at WCAG 4.5:1**, and palantir owns the math, as it depends on its
  dither ([WCAG 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum)). Refused: a
  `Chrome` setter per stock material.
- **A color chip wears a button's slot**, the color its fill, under the frame's border.
- **Every text a stock recipe paints holds 4.5:1 in each live state**, on the ground it shows over;
  a test walks the slots of `Theme`, so a new one fails to compile until its ground is stated. So a
  picked menu row wears the row's own ink and its tick marks it, and a fill under text is the
  strongest wash of the accent that keeps the text there, on every ground it lies on. Refused: a
  test over a hand-written list of pairs, which three recipes under the floor escaped; a fixed alpha
  for a wash, which took a dark drag value's figures to 2.28:1.
- **The focus ring is two bands, over the content of its node**, so one shows on any stock ground,
  the accent included, after WCAG technique
  [C40](https://www.w3.org/WAI/WCAG22/Techniques/css/C40), and a child that fills the node hides
  neither, as CSS paints an outline above the content
  ([CSS 2.1, Appendix E](https://www.w3.org/TR/CSS21/zindex.html)). The inner band is 1 px, as
  WinUI's
  [secondary border](https://learn.microsoft.com/uwp/api/windows.ui.xaml.frameworkelement.focusvisualsecondarythickness),
  so it does not claim C40's guarantee for any background. Refused: two bands of 2 px, which run
  into a segment's label and miss C40's 9:1 between them in light anyway; one band in another color,
  which some ground hides; a ring color per slot.
