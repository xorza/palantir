//! Testing: a counter, and a test that clicks it in a window of its own, run on the spot.

use std::time::{Duration, Instant};
use std::vec;

use palantir::glam::UVec2;
use palantir::{
    App, Button, Commands, Configure, Frame, Harness, InputDelta, InspectedWidget, Panel, RgbaF32,
    Sizing, Text, WidgetId, Window, WindowSettings, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, field};
use crate::stage::{self, Demo, Preset};

#[derive(Debug)]
pub(crate) struct Testing {
    clicks: i32,
    /// What the counter's button adds: a bug for the test to find, past 1.
    adds: i32,
    live: i32,
    ran: Option<Ran>,
}

impl Default for Testing {
    fn default() -> Self {
        Self {
            clicks: 3,
            adds: 1,
            live: 0,
            ran: None,
        }
    }
}

impl Demo for Testing {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[],
            apis: &[
                api!(type App),
                api!(Harness::builder),
                api!(Harness::frame_app as fn(_, &mut Counter) -> _),
                api!(Harness::click as fn(&mut Harness<Clicked>, WidgetId) -> InputDelta),
                api!(
                    Harness::widgets as fn(&Harness<Clicked>, Option<&str>) -> Vec<InspectedWidget>
                ),
            ],
        }),
        label: "Testing",
        blurb: "A window without a screen: it records, takes clicks and keys, and says what it shows.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/extend/testing.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "A counter that counts",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "One with a bug",
            set: |d| {
                *d = Self {
                    adds: 2,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.group("The test");
        inspector.count(field!(clicks), 1..=20);
        inspector.group("The counter");
        inspector.count(field!(adds), 1..=3);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let (clicks, adds) = (self.clicks, self.adds);
        card(ui, k, |ui| {
            let add = move || Self::add(adds);
            counter(ui, self.live, add);
            Button::new()
                .id(run_id())
                .label("Run the test")
                .show(ui)
                .on_click(ui, move |_| {
                    let started = Instant::now();
                    let mut app = Counter { count: 0, adds };
                    let mut h = Harness::builder(UVec2::new(200, 80)).actions().build();
                    h.frame_app(&mut app);
                    for _ in 0..clicks {
                        h.click(counter_id());
                        h.frame_app(&mut app);
                    }
                    // What stands on its screen, not what the app's variable holds.
                    let shown = h.widgets(Some("clicked"));
                    let ran = Ran {
                        test: (clicks, adds),
                        shown: shown[0].text.clone(),
                        expected: format!("clicked {clicks}"),
                        took: started.elapsed(),
                    };
                    Self::report(ran)
                });
            // A verdict stands only for the test it was given to.
            let ran = self.ran.as_ref();
            let ran = ran.filter(|ran| ran.test == (self.clicks, self.adds));
            verdict(ui, k, ran);
        });
    }
}

impl Testing {
    fn add(adds: i32) -> Action {
        stage::change(move |demo: &mut Self| demo.live += adds)
    }

    fn report(ran: Ran) -> Action {
        stage::change(|demo: &mut Self| demo.ran = Some(ran))
    }
}

/// The app under test: a button that says how often it was clicked.
#[derive(Debug)]
struct Counter {
    count: i32,
    adds: i32,
}

/// Its button was clicked.
#[derive(Debug)]
struct Clicked;

impl App for Counter {
    type Action = Clicked;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, Clicked>, _: &mut Commands<Clicked>) {
        for Clicked in actions {
            self.count += self.adds;
        }
    }

    fn record(&self, frame: Frame<'_, Clicked>) {
        let ui = frame.begin(WindowSettings::default());
        counter(ui, self.count, || Clicked);
    }
}

/// The button, on the stage and in the test alike.
fn counter<A: 'static>(ui: &mut palantir::Ui<A>, count: i32, clicked: impl Fn() -> A + 'static) {
    let label = fmt!(ui, "clicked {count}");
    Button::new()
        .id(counter_id())
        .label(label)
        .show(ui)
        .on_click(ui, move |_| clicked());
}

fn counter_id() -> WidgetId {
    WidgetId::from_hash("showcase::testing::counter")
}

/// What a run found.
#[derive(Clone, Debug)]
struct Ran {
    /// The clicks and what each adds.
    test: (i32, i32),
    shown: String,
    expected: String,
    took: Duration,
}

fn run_id() -> WidgetId {
    WidgetId::from_hash("showcase::testing::run")
}

fn card(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(360.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .show(ui, body);
}

fn verdict(ui: &mut Ui, k: Kit, ran: Option<&Ran>) {
    let Some(ran) = ran else {
        Text::new("not run yet").style(&k.t.caption()).show(ui);
        return;
    };
    let Ran {
        shown,
        expected,
        took,
        ..
    } = ran;
    let (word, ink): (_, RgbaF32) = if shown == expected {
        ("passed", k.swatch.teal)
    } else {
        ("failed", k.swatch.red)
    };
    let millis = 1e3 * took.as_secs_f32();
    let line = fmt!(ui, "{word} in {millis:.1} ms");
    Text::new(line)
        .style(&k.t.strong().with_color(ink))
        .show(ui);
    let line = fmt!(ui, "shown    {shown:?}\nexpected {expected:?}");
    Text::new(line).style(&k.t.mono(k.t.ink_dim)).show(ui);
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness};

    use crate::demos::extend::testing::Testing;
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    /// Three clicks on a counter that adds one show 3, on one that adds two 6.
    #[test]
    fn the_page_s_test_passes_and_finds_the_bug() {
        for (preset, shown) in [
            ("A counter that counts", "clicked 3"),
            ("One with a bug", "clicked 6"),
        ] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .mono()
                .actions()
                .build();
            let mut shell = Shell::open(Page::Testing, h.assets());
            set_preset::<Testing>(&mut shell, preset);
            h.frame_app(&mut shell);
            h.session(&mut shell).settle().unwrap();
            h.click("Run the test");
            h.session(&mut shell).settle().unwrap();
            let ran = demo::<Testing, _>(&mut shell, |testing| testing.ran.clone()).unwrap();
            assert_eq!(
                (ran.shown.as_str(), ran.expected.as_str()),
                (shown, "clicked 3")
            );
        }
    }
}
