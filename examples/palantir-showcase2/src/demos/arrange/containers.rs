//! Containers: the same six sheets in each kind of panel, a grid's tracks, and a splitter's halves.

use palantir::widget::WidgetLayout;
use std::num::NonZeroU16;

use palantir::{
    Align, Block, Canvas, Chrome, Configure, Grid, GridCell, GridScope, Justify, Panel, SizeSpec,
    Sizing, SplitHalf, SplitSize, Splitter, Text, Track, VAlign, WrapStack,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::kit::on_swatch_style;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::change;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
    Row,
    Column,
    WrappingRow,
    WrappingColumn,
    Layers,
    Canvas,
    Grid,
    Splitter,
}
const LAYOUTS: [Choice<Layout>; 8] = [
    choice!("Row", Layout::Row),
    choice!("Column", Layout::Column),
    choice!("Wrapping row", Layout::WrappingRow),
    choice!("Wrapping column", Layout::WrappingColumn),
    choice!("Layers", Layout::Layers),
    choice!("Canvas", Layout::Canvas),
    choice!("Grid", Layout::Grid),
    choice!("Splitter", Layout::Splitter),
];
const JUSTIFY: [Choice<Justify>; 5] = [
    choice!("Start", Justify::Start),
    choice!("Center", Justify::Center),
    choice!("End", Justify::End),
    choice!("Space between", Justify::SpaceBetween),
    choice!("Space around", Justify::SpaceAround),
];
const ALIGNS: [Choice<Align>; 3] = [
    choice!("Start", Align::TOP_LEFT),
    choice!("Center", Align::CENTER),
    choice!("End", Align::BOTTOM_RIGHT),
];
const TRACKS: [Choice<Track>; 4] = [
    choice!("Fixed", Track::fixed(96.0)),
    choice!("Hug", Track::HUG),
    choice!("Fill", Track::FILL),
    choice!("Fill, 160 at most", Track::FILL.with_max(160.0)),
];

#[derive(Debug)]
pub(crate) struct Containers {
    layout: Layout,
    width: f32,
    height: f32,
    gap: f32,
    line_gap: f32,
    justify: Justify,
    align: Align,
    nav: Track,
    split: SplitSize,
}

impl Default for Containers {
    fn default() -> Self {
        Self {
            layout: Layout::WrappingRow,
            width: 400.0,
            height: 280.0,
            gap: 8.0,
            line_gap: 8.0,
            justify: Justify::Start,
            align: Align::TOP_LEFT,
            nav: Track::fixed(96.0),
            split: SplitSize::Ratio(0.35),
        }
    }
}

impl Demo for Containers {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Arrange,
            seen_in: &[Page::Telemetry],
            apis: &[
                api!(Panel::hstack),
                api!(Panel::vstack),
                api!(Panel::wrap_hstack),
                api!(Panel::wrap_vstack),
                api!(Panel::zstack),
                api!(type Canvas),
                api!(Panel::<WrapStack>::line_gap),
                api!(type Grid),
                api!(type Track),
                api!(GridCell::with_span),
                api!(Splitter::row),
            ],
        }),
        label: "Containers",
        blurb: "Rows, columns, wrapping lines, layers, free places, grids and splits, all sized in one pass.",
        gestures: &[],
        source: source!("src/demos/arrange/containers.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Wrapping row",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Row",
            set: |d| {
                *d = Self {
                    layout: Layout::Row,
                    width: 680.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Column",
            set: |d| {
                *d = Self {
                    layout: Layout::Column,
                    height: 440.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Wrapping column",
            set: |d| {
                *d = Self {
                    layout: Layout::WrappingColumn,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Centered lines",
            set: |d| {
                *d = Self {
                    justify: Justify::Center,
                    align: Align::CENTER,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Layers",
            set: |d| {
                *d = Self {
                    layout: Layout::Layers,
                    align: Align::CENTER,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Canvas",
            set: |d| {
                *d = Self {
                    layout: Layout::Canvas,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Grid",
            set: |d| {
                *d = Self {
                    layout: Layout::Grid,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Splitter",
            set: |d| {
                *d = Self {
                    layout: Layout::Splitter,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 4.0,
            unit: " px",
        };
        inspector.choice(field!(layout), &LAYOUTS);
        inspector.number(field!(width), px(120.0..=800.0));
        inspector.number(field!(height), px(80.0..=480.0));
        inspector.number(field!(gap), px(0.0..=32.0));
        inspector.number(field!(line_gap), px(0.0..=32.0));
        inspector.group("Stacks");
        inspector.choice(field!(justify), &JUSTIFY);
        inspector.choice(field!(align), &ALIGNS);
        inspector.group("Grid");
        inspector.choice(field!(nav), &TRACKS);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let size = SizeSpec::new(Sizing::fixed(self.width), Sizing::fixed(self.height));
        let align = self.align;
        let stack = |panel: Panel| panel.gap(self.gap).justify(self.justify);
        let wrap = |panel: Panel<WrapStack>| {
            let panel = panel.gap(self.gap).line_gap(self.line_gap);
            panel.justify(self.justify)
        };
        match self.layout {
            Layout::Row => sheets(ui, k, stack(Panel::hstack()).size(size), align),
            Layout::Column => sheets(ui, k, stack(Panel::vstack()).size(size), align),
            Layout::WrappingRow => sheets(ui, k, wrap(Panel::wrap_hstack()).size(size), align),
            Layout::WrappingColumn => sheets(ui, k, wrap(Panel::wrap_vstack()).size(size), align),
            Layout::Layers => sheets(ui, k, Panel::zstack().size(size), align),
            Layout::Canvas => {
                let canvas = Canvas::new().size(size).padding(16.0).chrome(k.t.card());
                canvas.show(ui, |ui, canvas| {
                    for (idx, at) in SHEETS_AT.into_iter().enumerate() {
                        canvas.at(ui, at, |ui| sheet(ui, k, idx));
                    }
                });
            }
            Layout::Grid => {
                Grid::new()
                    .cols(&[self.nav, Track::FILL, Track::HUG])
                    .rows(&[Track::fixed(40.0), Track::FILL])
                    .gap(self.gap)
                    .line_gap(self.line_gap)
                    .size(size)
                    .show(ui, |ui, grid| window(ui, grid, k));
            }
            Layout::Splitter => {
                Splitter::row(self.split)
                    .min_pane(48.0)
                    .size(size)
                    .show(ui, |ui, half| pane(ui, k, half))
                    .on_change(ui, Self::split_at);
            }
        }
    }
}

impl Containers {
    fn split_at(split: SplitSize) -> Action {
        change(move |demo: &mut Self| demo.split = split)
    }
}

/// Paper sizes, each half of the one before.
const SHEETS: [(&str, f32, f32); 6] = [
    ("A3", 168.0, 119.0),
    ("A4", 119.0, 84.0),
    ("A5", 84.0, 59.5),
    ("A6", 59.5, 42.0),
    ("A7", 42.0, 29.75),
    ("A8", 29.75, 21.0),
];

/// Where a canvas puts each of [`SHEETS`].
const SHEETS_AT: [(f32, f32); 6] = [
    (0.0, 0.0),
    (134.0, 84.0),
    (274.0, 24.0),
    (24.0, 154.0),
    (290.0, 160.0),
    (230.0, 214.0),
];

/// The sheets in `panel`, in order.
fn sheets<L: WidgetLayout>(ui: &mut Ui, k: Kit, panel: Panel<L>, align: Align) {
    let panel = panel.padding(16.0).child_align(align).chrome(k.t.card());
    panel.show(ui, |ui| {
        for idx in 0..SHEETS.len() {
            sheet(ui, k, idx);
        }
    });
}

fn sheet(ui: &mut Ui, k: Kit, idx: usize) {
    let (label, width, height) = SHEETS[idx];
    let colors = [k.swatch.teal, k.swatch.orange, k.swatch.lime];
    Panel::zstack()
        .id_salt(label)
        .size((width, height))
        .padding((6.0, 3.0))
        .chrome(Chrome::rounded(colors[idx % 3], M.radius.control))
        .show(ui, |ui| name(ui, label));
}

fn name(ui: &mut Ui, name: &'static str) {
    Text::new(name).style(&on_swatch_style()).show(ui);
}

/// An app's window: a bar over all three columns, then each one's own cell.
fn window(ui: &mut Ui, grid: &mut GridScope, k: Kit) {
    let bar = GridCell::at(0, 0).with_span(NonZeroU16::MIN, const { NonZeroU16::new(3).unwrap() });
    for (label, cell, color) in [
        ("Bar, spans 3", bar, k.swatch.orange),
        ("Library", GridCell::at(1, 0), k.swatch.lime),
        ("Page, Fill", GridCell::at(1, 1), k.swatch.teal),
        ("Notes, Hug", GridCell::at(1, 2), k.swatch.violet),
    ] {
        grid.cell(ui, cell, |ui| {
            Panel::zstack()
                .id_salt(label)
                .size(SizeSpec::FILL)
                .padding(M.space.md)
                .chrome(Chrome::rounded(color, M.radius.control))
                .show(ui, |ui| name(ui, label))
        });
    }
}

/// A half of the splitter; the divider between them drags.
fn pane(ui: &mut Ui, k: Kit, half: SplitHalf) {
    let (label, color) = match half {
        SplitHalf::First => ("First", k.swatch.lime),
        SplitHalf::Second => ("Second", k.swatch.teal),
    };
    Panel::hstack()
        .size(SizeSpec::FILL)
        .padding(M.space.md)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Block::new()
                .size(12.0)
                .chrome(Chrome::rounded(color, 6.0))
                .show(ui);
            Text::new(label).style(&k.t.body()).show(ui);
        });
}
