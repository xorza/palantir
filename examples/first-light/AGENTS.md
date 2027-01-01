# First Light

A sample app: a night at a telescope, and the picture that comes of it. `cargo shot-app SCRIPT` takes
its pictures.

## What it is

- **An app and no gallery.** It shows what palantir's parts make together; `palantir-showcase` shows
  each part alone. So nothing in it explains palantir: no page header, no source path, no search of
  APIs. Flutter calls its Gallery
  [deprecated](https://raw.githubusercontent.com/flutter/gallery/main/README.md) and sends people to
  Wonderous first, "[a fully functional app](https://flutter.dev/blog/wonderous-explore-the-world-with-flutter)".
  Refused: a gallery with sample apps in it, which holds most features twice.
- **It reaches palantir's public API alone**, so all it does another app can do.
- **It has one look, dark, whatever the system says.** The picture is dark, so a light window would
  outshine it, as Lightroom and Darktable are dark. Refused: a light scheme and an accent to pick,
  hundreds of lines for what `palantir-showcase` shows.
- **The picture is the window.** It covers every view, and what is worked on changes behind the
  controls. Glass lies on what floats over it and never on the picture, as Apple [says of its
  own](https://developer.apple.com/design/human-interface-guidelines/materials). Refused: the
  picture in a card on a flat ground, which made it the smallest thing on the screen.
- **Text grows as far as the window has room for every view**, and the size a person set waits for a
  larger window, as Android
  [caps its display size](https://github.com/aosp-mirror/platform_frameworks_base/blob/master/packages/SettingsLib/src/com/android/settingslib/display/DisplayDensityUtils.java)
  at 320 dp. Refused: a second, narrow layout of each view, which an app that is read as an example
  would hold twice; a page that scrolls both ways, which
  [WCAG](https://www.w3.org/WAI/WCAG22/Understanding/reflow.html) advises against.
- **It opens on a night half done**, so the first screen holds a picture and half-filled charts.
- **Every setting does something in another view**: the latitude and the horizon limit decide when the
  target is high enough, the plan which frames are taken. Refused: settings that stand for a real
  mount's, as its Wi-Fi, which nothing here reads.
- **A bar over the picture, and no rail**: a rail of pages is what a gallery looks like.
- **A step goes in and out of a wire whole.** The plus on a wire puts a step there and moves the rest
  on, and a step that goes leaves its wire closed, so the picture never breaks on the way. Refused: a
  menu on the board, which nothing on the screen tells of.
- **Before and after meet on the picture**, at a handle to drag, with no pane or button to hold. The
  handle is the one lens: bent glass shows best over a picture that differs on its two sides. Refused:
  docks, which `palantir-showcase` shows, and which hid the settings behind tabs here.
- **A setting rests at 0 and says which way it went**, by its sign and by a fill that starts at the
  middle. A preset is a small picture of what it does.
- **Settings hold as they change**, on a sheet over the view, so what a change does shows at once.
  Reset asks no question, as Undo stands in its place. Refused: a draft with Save and Discard, and
  a question at the close, state that a person has to leave again.

## The code

- **It is the first palantir code a newcomer reads**, so it is one flat folder with a file for each
  thing on the screen, read from `app` down. Refused: docks, dialogs and a theme part, which
  `palantir-showcase` shows each alone.
- **`FirstLight` alone knows every part.** It hands a view what the view shows, never itself, so a
  view can change inside with no edit in another.
- **What is worked out flows one way**: the settings and the clock make the night, the night's
  light and the graph make the picture, and Develop's recipe prints it. Each part reads the ones
  before it and names none after it, so an edit late in the chain works nothing out again before it.
- **An action is a case of an enum**: `Action` holds one for each part of the app, and a part with
  more than one has an enum of its own, beside the state it changes, as
  [Elm](https://guide.elm-lang.org/architecture/) types its messages. A test can read what a widget
  gave. Refused: a boxed closure over the app's state, which no log, test or `match` can read.
- **Process and Develop record under `ui.map`**, so their rows give their own action and neither view
  names the app. The settings and the timeline wrap each row, as the settings' rows give the app's own
  actions too and the timeline has two rows.
- **An edit says what to change**, one step larger or this exposure, and is worked out on what the app
  holds when it lands. Refused: a copy of all the settings with one field changed, by which three
  presses of a held key in one slow frame made one step.
- **The app writes no macro, derives nothing of palantir's and implements `App` alone** of its traits,
  so its code reads without them. `fmt!` stays, as each app needs it.
- **One timeline, in every view**: the hour, the target's height and a tick for each frame, on one
  axis. It runs by the time passed, and while it plays every view follows it. Refused: a gauge, bars
  and a slider, each with an axis of its own.
- **A slider with no colors lies over the timeline** and takes the drag and the arrow keys, so the
  strip only draws. Develop's handle is a widget of its own size. Refused there: such a slider across
  the window, whose focus ring crosses the picture and which takes each click beside the handle.
- **The night is a function of the hour and the settings.** `night` works out where the target
  stands, when the mount may shoot it and which frames are taken, and keeps nothing but the hour, so
  a seek costs what a frame costs and no two views can disagree.
- **The picture is what the frames give.** The noise of a stack falls with the square root of the
  light in it, so a filter's stack is the galaxy, the glow of a town, and one fixed grain scaled by
  that root. Refused: adding up each frame, a hundred times the work for a picture no eye tells
  apart.
- **The filters take turns**, so the picture is in color from the first half hour, and has
  [some of each if clouds come](https://app.astrobin.com/forum/topic/179656/sequences-for-lrgb).
  Refused: one filter after another, which left the app to open on a picture with no green or blue.
- **The galaxy is a photograph**, [Andromeda
  (M31)](https://www.flickr.com/photos/133259498@N05/55042239452/) by Giuseppe Donatiello, CC0. Its
  own lift is taken off, so the graph starts from faint light as a telescope does and brings the
  picture back. Refused: a galaxy made by code, which was no Andromeda.
- **Denoise smooths by the luminance**, the guided filter, all channels in the same places. Refused: a
  wavelet for each channel, which stood rings of one color around the stars.
- **The graph's steps are an astrophotographer's**, and a wire carries one channel or three. Each step
  takes either, so no wire is refused for its kind.
- **Every picture is made on one thread**, the print included, as a new frame's light takes longer to
  work through than a display's frame lasts. The view shows the last pictures until the next are
  there. The thread skips to the newest order, so a dragged knob piles up no work, and one that has
  begun is finished, or a long drag would show nothing. It keeps each node's plate and works out only
  what a change reaches.
- **Develop opens on the picture as Process shows it.** A recipe that sets nothing changes nothing, so
  each setting shows what it does alone. Refused: a film's shoulder under every recipe, which made
  the picture change on the way from one view to the next.
- **The app's colors are constants**, in `look`, and palantir's own widgets wear them through one
  theme built at the start.
- **Who waits for the pictures asks `FirstLight::is_busy`**: the shot tool before each picture, and
  the tests that measure or compare a frame, as palantir knows of no work off the frame.
- **A view holds still while the clock stands**, so nothing on it moves unasked: the allocator's
  gates of a still frame run over it.
- **Every view is played by tests** in `palantir-showcase`: palantir's oracles over random sessions,
  and the allocator's budget of zero a frame.
