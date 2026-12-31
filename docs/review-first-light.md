# First Light: the second showcase becomes one app

`palantir-showcase2` is a gallery with four small apps in it. This proposal makes it a sample app and
nothing else, `examples/first-light`. The gallery that stays is `palantir-showcase`.

"First light" is the first picture taken through a new telescope. The app follows one night at one:
frames come in, a graph of steps stacks them, and a person develops the result.

## What is wrong today

**The samples are parts of one app that never meet.** Settings holds a telescope mount's latitude,
Telemetry a night at a telescope, Develop a raw picture. None reads another:

- Settings keeps `latitude: 48.2` and `horizon: 15.0`. Telemetry has a `LATITUDE_DEG` of its own and
  no horizon, so moving either setting changes nothing.
- Telemetry counts 100 frames of the Andromeda Galaxy. Develop opens a lake at dusk.
- Patchbay wires sound waves.

**The rest is a second gallery.** Home, 34 feature pages, their stages and code listings are about
12,000 of the crate's 23,200 lines, and nearly all of it shows what the first showcase shows too.
Each change to palantir's API lands in both.

**The screenshot tool is there twice.** `src/shot` is 2,100 lines in each showcase, the same but for
how a page is found by name.

## The app

```
┌ First Light   Tonight │ Process │ Develop        ▶ ━━━━━●━━━ 01:30     ⚙ ┐
│                                                                          │
│  the stack so far, as it gets cleaner        Altitude    66°, past peak  │
│                                              Seeing      1.40″           │
│                                              Guiding     0.44″ rms       │
│  Luminance 40/40 ━━━  Red 16/20 ━━   Green 0/20   Blue 0/20              │
└──────────────────────────────────────────────────────────────────────────┘
```

| View | What a person does there | Made from |
| --- | --- | --- |
| Tonight | watches the night, and drags to any hour of it | Telemetry, with the picture beside it |
| Process | wires how frames become one picture | Patchbay's board, over pictures |
| Develop | sets tones, curves and tint | Develop, on the graph's result |
| Settings | names the mount, sets its limits, plans the night, picks the look | Settings and the Appearance popover |

**The clock runs in every view.** It sits in the bar, so a person can play the night in Process and
watch the grain leave the picture.

**Every setting does something.** Latitude and the horizon limit decide when the target is high
enough to shoot, and the plan decides which frames are taken. Wi-Fi, Bluetooth, the band and the
updates go, as the app has no use for them.

**It opens on a night half done**, at 01:30, so the first screen holds a picture and half-filled
charts.

## One flow, one direction

```
Settings (saved) ─┐
                  ├─► Night ──► frames taken ─┐
clock ────────────┘   │                       ├─► Processor ──► Plate ──► Print ──► the screen
                      └─► the charts   Graph ─┘   (a thread)     Recipe ─┘
```

Each part reads what stands left of it and names nothing to its right. `FirstLight` alone knows them
all and hands the values on:

```rust
/// The app: each part's state, and the order they follow each other in.
pub struct FirstLight {
    assets: Assets,
    window: WindowSettings,
    view: View,
    settings: Settings,
    night: Night,
    process: Process,
    develop: Develop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View { Tonight, Process, Develop, Settings }

pub enum Action {
    Show(View),
    Settings(SettingsAction),
    Night(NightAction),
    Process(ProcessAction),
    Develop(DevelopAction),
}

impl FirstLight {
    /// Ahead of each record.
    fn prepare(&mut self, now: Duration) {
        self.night.advance(now);
        let taken = self.night.taken(self.settings.saved());
        self.process.follow(taken);
        if let Some(plate) = self.process.result() {
            self.develop.follow(&mut self.assets, plate);
        }
    }
}
```

What crosses from part to part:

```rust
/// What the mount and the plan say; the night reads the saved one, never the draft.
pub(crate) struct Config {
    name: String,
    latitude_deg: f64,
    horizon_deg: f32,
    parks: bool,
    plan: [Run; Filter::COUNT],
}

pub(crate) enum Filter { Luminance, Red, Green, Blue }

/// The frames of each filter taken by now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Taken([u16; Filter::COUNT]);

/// A picture in linear light, of one channel or three.
pub(crate) struct Plate {
    /// Another for each result, so a reader knows its own is old.
    revision: u64,
    channels: Channels,
    texels: Vec<f32>,
}
```

## Decisions

**The picture is what the frames give.** The noise of a stack falls with the square root of its
frames, so a filter's stack is the galaxy, the sky's glow, and grain of `σ / √n`. One fixed grain
scaled by the count has the statistics of a real mean and costs the same for 1 frame as for 40.
Refused: adding up each frame, 100 times the work for a picture no eye tells apart.

**The galaxy is made by code**, as the lake is today: nothing to license, and nothing added to the
repository. Cost: close up it reads as a drawing of one. Refused: a real stack, 1 to 2 MB of images
that need a free license, and grain added by code all the same.

**The graph's steps are an astrophotographer's:** `Stack` of a filter, `Combine`, `Flatten` for the
sky's glow, `Denoise`, `Sharpen`, `Stretch` and `Out`. A wire carries one channel or three, and each
step takes either, so no wire is refused for its kind. Each node shows its own picture where a
Patchbay node drew its wave. Dragging, wiring, the menus and the zoom stay as they are.

**The graph runs on a thread of its own.** A frame at 120 Hz has 8 ms for everything, and I expect a
few steps over 600 × 400 texels to pass that, though it is not measured. So the view never waits: it
shows the last result until the next is there. This is also the background work a sample should
show, where the gallery's job only counts.

```rust
/// A thread that turns orders into plates and wakes the window after each.
pub(crate) struct Processor { /* the thread, and one slot each way */ }

impl Processor {
    /// Ask for `order`, in place of one not begun.
    fn ask(&self, order: Order);
    /// The newest result, once.
    fn take(&mut self) -> Option<Results>;
    fn is_busy(&self) -> bool;
}

/// All the thread reads, so it shares no state with the app.
struct Order { graph: Graph, taken: Taken }

/// `out` is `None` while Out reads nothing.
struct Results { out: Option<Plate>, thumbs: Vec<Thumb> }
```

- One order waits at most, so a dragged knob piles up no work.
- The thread keeps each node's last plate and works out only what a change reaches.
- A graph holds 16 nodes at most, so the kept plates stay under 50 MiB.

**Settings is a view, and the look is in it.** Save and Discard hold for the mount and the plan. The
scheme, the accent and the size of the text apply at once, as a person has to see them to pick one.
Closing the window over unsaved settings asks first. The preferences for motion, transparency and
power follow the system, as an app's should; the first showcase has them to try.

**The app's colors are a theme part.** `Look: ThemePart` holds the inks of the charts and the hues of
the nodes, so they fade with a change of scheme and a reader sees how an app adds its own. It takes
the place of `Kit`, which each view now gets as an argument.

**No trace of the tour stays.** No page header, blurb, keycaps, source paths or *Show parts*, and no
search of APIs. A bar with three tabs takes the rail's place, as a rail of pages is what a gallery
looks like.

**The screenshot tool gets one home**, `examples/shot`, with the rest of the command line: `--page`,
`--shot`, the log and the report of an error, which the two showcases wrote alike as well. A sample
should not hold 2,100 lines that are no part of it. An app says what is its own and runs:

```rust
/// An app of one window, and the pages it opens on.
pub struct Program<A> {
    pub name: &'static str,
    /// A command line and a script name a page by its label.
    pub pages: Vec<&'static str>,
    pub open: fn(usize, Assets) -> A,
    pub host: WinitHostBuilder<A>,
}

impl<A: App + 'static> Program<A> {
    pub fn run(self) -> ExitCode;
}
```

`cargo shot` stays the gallery's, and `cargo shot-app` takes the place of `cargo shot2`.

## What goes, and what has to move first

Home, `demos`, `stage`, `checks`, `catalog` and the parts of samples go. The first showcase already
has a page for nearly all they show. These it had nowhere, so they moved there first, or no page,
random session or allocation gate would reach them:

| Feature | Goes to the page |
| --- | --- |
| dashed strokes | Strokes |
| a loaded font, its fallback, and a run probed under the pointer | Text |
| an image streamed in bands | Images |
| a paint animation that ends on its own | Motion |
| what a pass costs on the GPU | App & windows |

Two smaller ones stay with the tests of the crates that hold them, and no page shows them: italic
text, and a dock that limits where a tab may split it.

Three things are lost, on purpose:

- **A feature's code beside it.** The gallery's pages name their source file instead.
- **A stage with knobs for every feature.** Pages with a live section keep theirs.
- **The way from an app to the feature it uses.**

This reverses a decision in the crate's `AGENTS.md`, which refused "samples alone, which hide what
each part can do". The gallery answers that, and the two then differ in kind: one shows each part,
the other what they make together.

## What else changes

- **The gates over the second showcase** run over the four views. The two that open its Settings, as a
  tree that rests, open the app's.
- **Its two goldens go**, Gradients and Materials; the first showcase has one of each.
- **Waiting for the thread** goes through `is_busy`, as the tests wait for the gallery's job.
- **New tests** hold the flow by exact values: a latitude where the target never clears the limit
  takes no frame; four times the frames halve the grain; a knob turned leaves the plates before it
  alone; the newest order wins.
- **The README** points to `first-light` for an app, and to the gallery's Custom widget page for a
  widget and a panel. A comment in core's `lib.rs` cites that page too.
- **`AGENTS.md`**: "Two showcases stay side by side" becomes "a gallery and an app".

## Order of work

Each step leaves the gate green.

1. `examples/shot`, and both showcases on it.
2. The five features move into the first showcase.
3. The crate becomes `first-light`: the bar, the four views as they are today, the gallery gone.
4. The settings, the plan and the clock join into one night.
5. The galaxy, the plates, the processor, and the graph over them.
6. Develop and Tonight show the graph's result; `Look` takes the place of `Kit`.
7. The documents, and this proposal goes.

By estimate the crate goes from 23,200 lines to about 8,000, and the workspace loses about 14,000.
