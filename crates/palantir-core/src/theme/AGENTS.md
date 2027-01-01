# Themes

- **A theme is a base and parts.** The base holds what a window shows whichever widgets are in it; a
  part, one crate's or app's look, is found by its type. So core names no widget's look, and an
  app's own blends, scales its text and is checked at the load as the stock one, as Flutter's
  [`ThemeExtension`](https://api.flutter.dev/flutter/material/ThemeExtension-class.html) blends with
  its `ThemeData`. Refused: a field a widget in core's theme, an edit there for each new one.
- **A window learns a part with the theme that holds it, or as a widget first reads it**, and then
  every theme it holds has that part, its stock look where the app gave none; so a blend walks two
  lists in step. Refused: parts registered before the first frame, a call an app forgets.
- **A part is an `Rc`, copied as it is written where another holds it**: the app, the window and a
  widget's body hold one for lifetimes of their own, and a copy for each widget would be a large
  one. By hand, as dyn-clone's
  [`rc_make_mut`](https://docs.rs/crate/dyn-clone/latest/source/src/lib.rs): std's `Rc::make_mut`
  takes a `dyn` only through the unstable
  [`CloneToUninit`](https://doc.rust-lang.org/std/clone/trait.CloneToUninit.html).
- **`ThemeSlots` hands its slots to a visitor, `&mut dyn FnMut`.** Refused: a list of them, which
  borrows the theme, so its buffer could not be kept and each theme change would allocate.
- **A field that holds no slot may say so, `#[slots(skip)]`.** The derive asks each field's type what
  it holds, so a new type is never left out by oversight; but an app cannot answer for a type of
  another crate, so it marks the field, as with Bevy's
  [`#[reflect(ignore)]`](https://docs.rs/bevy_reflect/latest/bevy_reflect/derive.Reflect.html).
  Refused: an impl in core for each type an app may hold, a list with no end; one for every
  `Option<T>`, as a blend walks two values side by side and `None` would have fewer text slots.
- **A field names its kind once, by its file reader**, and the derive reads it from there
  (`#[serde(deserialize_with = "palantir::widget::file::length")]`) to check a theme built in code
  (`ThemeSlots::check_values`). A test holds each number of the stock theme to naming one. Refused:
  an attribute of the derive's own, which drifts from the reader's; a compile error for a number
  that names none, as an app's part need not be read from a file.
- **A blend belongs to the set, not to a part**: a part's overrides blend from the ambient text,
  which the base holds.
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
- **Frosted glass holds its ink at WCAG 4.5:1**, and palantir owns the math, as it depends on its
  dither ([WCAG 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum)). Refused: a
  `Chrome` setter per stock material.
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
