//! Values: a camera's exposure, slid, dragged or typed, and shown as it runs.

use palantir::{
    Configure, DragValue, Panel, ProgressBar, SizeSpec, Sizing, Slider, Spinner, Text, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    Slider,
    DragValue,
    Progress,
    Spinner,
}
const CONTROLS: [Choice<Control>; 4] = [
    choice!("Slider", Control::Slider),
    choice!("Number field", Control::DragValue),
    choice!("Progress bar", Control::Progress),
    choice!("Spinner", Control::Spinner),
];

#[derive(Debug)]
pub(crate) struct Values {
    control: Control,
    seconds: f32,
    most: f32,
    step: f32,
    speed: f32,
    range_fill: bool,
    disabled: bool,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            control: Control::Slider,
            seconds: 120.0,
            most: 300.0,
            step: 1.0,
            speed: 1.0,
            range_fill: false,
            disabled: false,
        }
    }
}

impl Demo for Values {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Settings],
            apis: &[
                api!(type Slider),
                api!(Slider::step as fn(Slider<'static, f32>, f64) -> Slider<'static, f32>),
                api!(type DragValue),
                api!(
                    DragValue::speed as fn(DragValue<'static, f32>, f64) -> DragValue<'static, f32>
                ),
                api!(
                    DragValue::range_fill
                        as fn(DragValue<'static, f32>, bool) -> DragValue<'static, f32>
                ),
                api!(ProgressBar::new),
                api!(Spinner::new),
            ],
        }),
        label: "Values",
        blurb: "A number to slide along, drag through or type, and how far a job has got.",
        gestures: &[
            Gesture::Act("drag"),
            Gesture::Act("click to type"),
            Gesture::Act("←→"),
        ],
        source: source!("src/demos/control/values.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Slider",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "In steps of 30",
            set: |d| {
                *d = Self {
                    step: 30.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Number field",
            set: |d| {
                *d = Self {
                    control: Control::DragValue,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Filled field",
            set: |d| {
                *d = Self {
                    control: Control::DragValue,
                    range_fill: true,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Progress bar",
            set: |d| {
                *d = Self {
                    control: Control::Progress,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Spinner",
            set: |d| {
                *d = Self {
                    control: Control::Spinner,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Disabled",
            set: |d| {
                *d = Self {
                    disabled: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let seconds = |range, step| Number {
            range,
            step,
            unit: " s",
        };
        inspector.choice(field!(control), &CONTROLS);
        inspector.number(field!(most), seconds(60.0..=600.0, 30.0));
        inspector.number(field!(step), seconds(0.5..=60.0, 0.5));
        inspector.flag(field!(disabled));
        inspector.group("Number field");
        let speed = Number {
            range: 0.1..=10.0,
            step: 0.1,
            unit: " s/px",
        };
        inspector.number(field!(speed), speed);
        inspector.flag(field!(range_fill));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let range = 0.0..=f64::from(self.most);
        let share = (self.seconds / self.most).min(1.0);
        let reading = fmt!(ui, "{:.1} s of {:.0}", self.seconds, self.most);
        exposure_card(ui, k, self.disabled, |ui| {
            match self.control {
                Control::Slider => {
                    Slider::new(self.seconds, range)
                        .step(f64::from(self.step))
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                        .on_change(ui, Self::expose);
                }
                Control::DragValue => {
                    DragValue::new(self.seconds)
                        .range(range)
                        .step(f64::from(self.step))
                        .speed(f64::from(self.speed))
                        .decimals(1)
                        .suffix(" s")
                        .range_fill(self.range_fill)
                        .size((Sizing::fixed(160.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, Self::expose);
                }
                Control::Progress => {
                    ProgressBar::new(share).show(ui);
                }
                Control::Spinner => {
                    Spinner::new().size(32.0).show(ui);
                }
            }
            Text::new(reading).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
    }
}

impl Values {
    fn expose(seconds: f32) -> Action {
        stage::change(move |app: &mut Self| app.seconds = seconds)
    }
}

fn exposure_card(ui: &mut Ui, k: Kit, disabled: bool, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(360.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .disabled(disabled)
        .show(ui, |ui| {
            Text::new("Exposure").style(&k.t.strong()).show(ui);
            body(ui);
        });
}
