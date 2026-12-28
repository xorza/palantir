# The showcase

A Home, four sample apps, a page for each feature, and Checks for what a person has to look at. It
reaches palantir's public API alone. `cargo shot2 SCRIPT` takes its pictures.

## What it shows

- **Whole apps beside single features.** Settings, Develop, Telemetry and Patchbay each join many
  features to one end, and *Show parts* leads from a part to its page. Flutter calls its Gallery
  [deprecated](https://raw.githubusercontent.com/flutter/gallery/main/README.md) and sends people to
  Wonderous first, "[a fully functional app](https://flutter.dev/blog/wonderous-explore-the-world-with-flutter)".
  Refused: features alone, which show no widgets at work together; samples alone, which hide what
  each part can do.
- **A feature page is one stage with presets**, not a wall of tiles. Bret Victor asks for
  "[direct, interactive control of each parameter](https://worrydream.com/LadderOfAbstraction/)" from
  one concrete example, and warns of widgets that
  "[dump the user in a sandbox](https://worrydream.com/ExplorableExplanations/)": a preset is the way
  in, a knob the way on. Cost: two variants do not sit side by side; where the comparison is the
  point, as image filtering, the stage shows both.
- **The code under a stage is its own source, the knobs' values in it**, cut from the file at
  compile time. Refused: snippets by hand, as
  [WinUI Gallery](https://raw.githubusercontent.com/microsoft/WinUI-Gallery/main/WinUIGallery/Controls/ControlExample.xaml.cs)
  writes them, which drift; `stringify!`, which loses the layout; a crate for highlighting, for two
  roles of color.
- **A page does not scroll.** The stage takes the height the presets and the code leave; the
  inspector and the code scroll in their own boxes. Home alone scrolls, in a window too narrow for its
  example.
- **What only a person can judge is a check**, on Checks, and no part of the tour.

## The shell

- **Two levels and no third**, as designs beyond two disclosure levels
  "[typically have low usability](https://www.nngroup.com/articles/progressive-disclosure/)": a group
  opens in the rail, a page has no tabs of its own.
- **A group opens and closes in place**, as WinUI's
  [NavigationView](https://learn.microsoft.com/en-us/windows/apps/design/controls/navigationview)
  does. Refused: only the open page's group open, where a look into another leaves the page; every
  page listed, which scrolls most of them out of sight.
- **Groups are named for what a person does**, as Diátaxis asks of a guide:
  "[from the perspective of the user, not of the machinery](https://diataxis.fr/how-to-guides/)".
  Refused: Widgets, Input, Layout, Paint, the framework's own parts.
- **Preferences sit in one popover**, as what stays on screen
  "[tells users that it's important](https://www.nngroup.com/articles/progressive-disclosure/)".
- **The tour opens in the stock theme and accent**, what an app gets without a setting. The page's own
  controls are neutral, so the accent marks the value changed last, its place in the code, and Home's
  one main action. Refused: a look of the tour's own, which no app made from its code would have.

## The code

- **A page is an enum, `Page`**, so a link between a sample and a feature that breaks does not
  compile. What only one kind of page has sits in its variant of `PageKind`.
- **An action is a case of an enum**: `Action` holds one for each part of the tour, and a part with
  more than one has an enum of its own, beside the state it changes, as
  [Elm](https://guide.elm-lang.org/architecture/) types its messages. So a sample reads as an app
  should be written, and a test can read what a widget gave. Refused: a boxed closure over the
  app's state for all of them, which no log, test or `match` can read.
- **A feature's page changes by a closure, `StageAction`**: a knob sets a field of whichever demo it
  is drawn for, so a case for each would only say the field again. The stage names a function that
  makes its action, so the code shown under it holds no closure over the tour's state. Refused: an enum
  for each demo, a case for each knob of every one.
- **A page's state is a field of the app's**, except a feature's, which `DemoStates` keeps by its
  type, as every demo has the same shape and none is read outside its page.
- **A page's state outlives the frame, not its clock.** A thing that moves by the time passed counts
  from the frame that set it moving, so a rest is no jump.
- **A widget that reads the pointer without sensing it reads `Ui::pointer_pos`**, which asks for a
  frame on each move; `Response::pointer_local` alone asks for none.
- **Settings holds still at rest**: palantir's frame benches run over it. So nothing on it moves
  unasked, its two hover targets open nothing, and its field starts empty.
- **Every page is played by tests**: palantir's oracles over random sessions, the allocator's budget
  of zero a frame, and each demo's knobs at random. A page that cannot keep a rule states its own
  budget there.
