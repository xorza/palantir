# The showcase

A page for each thing palantir does, live, over the code that draws it. `cargo shot SCRIPT` takes its
pictures.

## What it is

- **It opens on a picture.** Home is a cube to turn, with the app's name on glass over it and four
  pages worth starting with below. The cube holds still until it is touched, so an idle window draws
  nothing. Refused: to open on a page of widgets, which reads as a settings form.
- **A page is a title, a sentence and its demos.** A demo is a stage, its controls beside it, and its
  code below with a Copy button, as WinUI's gallery builds [a
  sample](https://github.com/microsoft/WinUI-Gallery/blob/main/WinUIGallery/Controls/ControlExample.xaml.cs).
  Words that explain palantir's insides belong in its docs.
- **A live demo replaces its still copies.** A second demo stands only where it shows something that
  the controls of the first can't reach.
- **What a person sets for the whole app is in one sheet**, Look: the scheme, the accent, the text
  size, what they ask of the system, and what is drawn over the window. Refused: rows of switches in
  the rail, which were louder than the page on every page.
- **What only a person can check is in `docs/hand-checks.md`**, not on a page.

## How it looks

- **Glass goes on what floats, never on a demo.** Apple asks for it on controls and navigation and says
  to [keep it out of the content](https://developer.apple.com/design/human-interface-guidelines/materials).
  The bar floats and each page scrolls under it, so every page shows the effect at work. The rail is no
  glass, as it parts the window and nothing passes under it; Microsoft [advises the
  same](https://learn.microsoft.com/en-us/windows/apps/design/style/acrylic).
- **The ground is lit, and what lies on it has depth.** Three soft lights in the cube's colors fall on
  it, a card is a clear pane over them, a field is sunk into its card and a button stands on it. So the
  bar's glass has color to blur even at rest. The lights are still gradients: a frame in which nothing
  changes paints none of them again. Refused: a flat dark ground, on which nothing stood out; one that
  moves, which keeps an idle window drawing.
- **A drawing stands on a neutral stage**, so the light of the ground never colors what a page is there
  to show.
- **One set of demo colors serves both schemes**, at a lightness with 3:1 against either stage and 4.5:1
  under dark ink. Refused: colors solved for each scheme, which put a solver before each demo a reader
  opens.
- **The accents are a table**, a dark and a light color for each. Refused: any color a person picks,
  which needs that solver.
- **The contrast of the demo colors, the accents and the dim text is a test**, the text where a light is
  at its brightest.
- **The app wears a theme of its own**, from one `Palette` and one `Metrics`, to show how far those two
  go. `examples/counter` shows palantir's stock look.
- **Text grows as far as the window has room**, for the reasons in `examples/first-light/AGENTS.md`.

## The code

- **A demo's code is the page's own file.** `include_str!` holds the text, and a demo names the function
  to print, found while the app compiles: a name that is not in the file is an error of the build. What
  a person reads is what draws the stage, so it can't go stale. So each demo is one short function that
  reads alone, by plain calls of palantir. Refused: names of the API printed by a macro, or a path to
  the file, which sent the reader away to look.
- **An edit is a case of the page's own enum**, beside the state it changes, for the reason in
  `examples/first-light/AGENTS.md`. The cost is a short case for each control.
- **The app writes no macro and no trait, and implements `App` alone.** The custom widget page is the
  exception, as palantir's own traits are its subject.
- **A page draws from its own state and its rows give its own `Edit`.** `PAGES` names the app's case for
  each once, by `Ui::map`, and `Showcase` alone holds the state of all, so a page is added by its file,
  a row and a case. The exceptions read the app and map a part of themselves: home, which opens pages,
  and focus and materials, where a control sets what is the whole app's.
- **A demo sees to its Copy and Show all itself**, by a handler of each button, and whether its code
  shows whole is the button's own state, which goes with the page. So a demo gives no action and knows
  no app. Cost: several on a page may show whole at once, and the rail's name of the page that shows
  folds none of them, as it leaves an expander or a scroll where it was. Refused: an action of the app
  for each, which no page with an action of its own could give.
- **The frame benches and the integration tests run over these pages**, and no page holds code for them
  but the ids they point at.
