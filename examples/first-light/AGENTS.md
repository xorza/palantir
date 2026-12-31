# First Light

A sample app: a night at a telescope, and the picture that comes of it. `cargo shot-app SCRIPT` takes
its pictures. `docs/review-first-light.md` holds what it is still to become.

## What it is

- **An app and no gallery.** It shows what palantir's parts make together; `palantir-showcase` shows
  each part alone. So nothing in it explains palantir: no page header, no source path, no search of
  APIs. Flutter calls its Gallery
  [deprecated](https://raw.githubusercontent.com/flutter/gallery/main/README.md) and sends people to
  Wonderous first, "[a fully functional app](https://flutter.dev/blog/wonderous-explore-the-world-with-flutter)".
  Refused: a gallery with sample apps in it, which this crate was, and which held most features
  twice.
- **It reaches palantir's public API alone**, so all it does another app can do.
- **It opens in the stock theme and accent**, what an app gets without a setting, and follows the
  system in motion, transparency and power.
- **A bar with tabs, and no rail**: a rail of pages is what a gallery looks like. Settings stands
  apart from the tabs, as it is no step of the work.
- **The look holds as it is picked; the mount's settings wait for Save.** A person has to see a theme
  to pick it, and a telescope should not turn while a number is typed.

## The code

- **`FirstLight` alone knows every part.** It hands a view what the view shows, never itself, so a
  view can change inside with no edit in another.
- **An action is a case of an enum**: `Action` holds one for each part of the app, and a part with
  more than one has an enum of its own, beside the state it changes, as
  [Elm](https://guide.elm-lang.org/architecture/) types its messages. A test can read what a widget
  gave. Refused: a boxed closure over the app's state, which no log, test or `match` can read.
- **The clock runs by the time passed, whatever view shows.** Only the view that shows the night asks
  for its frames.
- **Settings holds still at rest**, so nothing on it moves unasked: the allocator's gates of a still
  frame run over it.
- **Every view is played by tests** in `palantir-showcase`: palantir's oracles over random sessions,
  and the allocator's budget of zero a frame.
