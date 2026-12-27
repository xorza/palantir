//! Testing: a counter, and a test that clicks it in a window of its own, run on the spot.

use crate::action::Action;
use palantir::InspectedWidget;
use std::time::{Duration, Instant};

use crate::action::Ui;
use palantir::glam::UVec2;
use palantir::{
    Button, Configure, FrameReport, Harness, InputDelta, Panel, RgbaF32, Sizing, Text, WidgetId,
    fmt,
};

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

/// [`Harness::frame`] of the tour's action.
type Frame = fn(&mut Harness<Action>, fn(&mut Ui)) -> FrameReport;

impl Demo for Testing {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[],
            apis: &[
                api!(Harness::new),
                api!(Harness::frame as Frame),
                api!(Harness::click as fn(&mut Harness<Action>, WidgetId) -> InputDelta),
                api!(
                    Harness::widgets as fn(&Harness<Action>, Option<&str>) -> Vec<InspectedWidget>
                ),
            ],
        }),
        label: "Testing",
        blurb: "A window without a screen: it records, takes clicks and keys, and says what it shows.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/extend/testing.rs"),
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

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        if ui.response_for(run_id()).clicked() {
            let started = Instant::now();
            let mut h = Harness::new(UVec2::new(200, 80));
            let mut count = 0;
            h.frame(|ui| counter(ui, &mut count, self.adds));
            for _ in 0..self.clicks {
                h.click(counter_id());
                h.frame(|ui| counter(ui, &mut count, self.adds));
            }
            // What stands on its screen, not what the app's variable holds.
            let shown = h.widgets(Some("clicked"));
            self.ran = Some(Ran {
                test: (self.clicks, self.adds),
                shown: shown[0].text.clone(),
                expected: format!("clicked {}", self.clicks),
                took: started.elapsed(),
            });
        }
        card(ui, k, |ui| {
            counter(ui, &mut self.live, self.adds);
            Button::new().id(run_id()).label("Run the test").show(ui);
            // A verdict stands only for the test it was given to.
            let ran = self.ran.as_ref();
            let ran = ran.filter(|ran| ran.test == (self.clicks, self.adds));
            verdict(ui, k, ran);
        });
    }
}

/// The app under test, on the stage and in the test alike: a button that says how often it was
/// clicked.
fn counter<A: 'static>(ui: &mut palantir::Ui<A>, count: &mut i32, adds: i32) {
    if ui.response_for(counter_id()).clicked() {
        *count += adds;
    }
    let label = fmt!(ui, "clicked {count}");
    Button::new().id(counter_id()).label(label).show(ui);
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

    use crate::app_state::MAIN_WINDOW;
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
            shell.frame(&mut h, |shell, ui| {
                set_preset::<Testing>(shell, preset);
                shell.show(MAIN_WINDOW, ui);
            });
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
