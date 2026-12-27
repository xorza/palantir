//! Sizing: a toolbar whose three parts each take their width another way.

use crate::action::Ui;
use palantir::{Configure, Justify, Panel, SizeSpec, Sizing, Text, VAlign, Visibility, WidgetId};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset, ruler};

const FIXED: Sizing = Sizing::fixed(120.0);
const WIDTHS: [Choice<Sizing>; 3] = [
    choice!("Fixed", Sizing::fixed(120.0)),
    choice!("Hug", Sizing::HUG),
    choice!("Fill", Sizing::FILL),
];
const JUSTIFY: [Choice<Justify>; 5] = [
    choice!("Start", Justify::Start),
    choice!("Center", Justify::Center),
    choice!("End", Justify::End),
    choice!("Space between", Justify::SpaceBetween),
    choice!("Space around", Justify::SpaceAround),
];
const VISIBILITY: [Choice<Visibility>; 3] = [
    choice!("Visible", Visibility::Visible),
    choice!("Hidden", Visibility::Hidden),
    choice!("Collapsed", Visibility::Collapsed),
];
const SPACE: Number = Number {
    range: 0.0..=40.0,
    step: 2.0,
    unit: " px",
};

#[derive(Debug)]
pub(crate) struct SizingDemo {
    target: Sizing,
    search: Sizing,
    start: Sizing,
    visibility: Visibility,
    justify: Justify,
    padding: f32,
    gap: f32,
}

impl Default for SizingDemo {
    fn default() -> Self {
        Self {
            target: Sizing::HUG,
            search: Sizing::FILL,
            start: FIXED,
            visibility: Visibility::Visible,
            justify: Justify::Start,
            padding: 16.0,
            gap: 12.0,
        }
    }
}

impl Demo for SizingDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Arrange,
            seen_in: &[],
            apis: &[
                api!(Sizing::fixed),
                api!(Sizing::HUG),
                api!(Sizing::FILL),
                api!(Panel::justify),
                api!(Panel::padding as fn(Panel, f32) -> Panel),
                api!(Panel::gap),
                api!(Panel::visibility),
            ],
        }),
        label: "Sizing",
        blurb: "Fixed takes its pixels, Hug takes its content, Fill shares what is left.",
        gestures: &[],
        source: source!("src/demos/arrange/sizing.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Toolbar",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Equal shares",
            set: |d| {
                *d = Self {
                    target: Sizing::FILL,
                    start: Sizing::FILL,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "All hug",
            set: |d| {
                *d = Self {
                    search: Sizing::HUG,
                    start: Sizing::HUG,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Pushed apart",
            set: |d| {
                *d = Self {
                    search: FIXED,
                    justify: Justify::SpaceBetween,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Keeps its place",
            set: |d| {
                *d = Self {
                    visibility: Visibility::Hidden,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.group("Widths");
        inspector.choice("target", &mut self.target, &WIDTHS);
        inspector.choice("search", &mut self.search, &WIDTHS);
        inspector.choice("start", &mut self.start, &WIDTHS);
        inspector.group("Row");
        inspector.choice("justify", &mut self.justify, &JUSTIFY);
        inspector.number("padding", &mut self.padding, SPACE);
        inspector.number("gap", &mut self.gap, SPACE);
        inspector.group("Search");
        inspector.choice("visibility", &mut self.visibility, &VISIBILITY);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        Panel::hstack()
            .size(SizeSpec::FILL_W)
            .max_size((760.0, f32::INFINITY))
            .margin(8.0)
            .padding(self.padding)
            .gap(self.gap)
            .justify(self.justify)
            .chrome(k.t.card())
            .show(ui, |ui| {
                part(ui, k, "Andromeda", self.target, Visibility::Visible);
                part(ui, k, "Search", self.search, self.visibility);
                part(ui, k, "Start", self.start, Visibility::Visible);
            });
    }
}

/// One part of the row, `width` wide, over a ruler of the width it got.
fn part(ui: &mut Ui, k: Kit, label: &'static str, width: Sizing, visibility: Visibility) {
    let id = WidgetId::from_hash(("sizing part", label));
    Panel::vstack()
        .id(id)
        .size((width, Sizing::HUG))
        .visibility(visibility)
        .gap(M.space.sm)
        .show(ui, |ui| {
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(40.0)))
                .padding((M.space.md, 0.0))
                .child_align(VAlign::Center)
                .chrome(k.t.raised_box())
                .show(ui, |ui| {
                    Text::new(label).style(&k.t.strong()).show(ui);
                });
            ruler::width(ui, k, id);
        });
}
