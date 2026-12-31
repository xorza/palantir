//! Containers: stacks, a canvas, lines that wrap, and a grid.

use std::num::NonZeroU16;

use palantir::{Align, Canvas, Configure, Grid, GridCell, Panel, SizeSpec, Sizing, Track};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, figure, knob, tile, tray};
use crate::style::{BLUE, GREEN, ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/containers.rs",
    text: include_str!("containers.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    width: f32,
    gap: f32,
    line_gap: f32,
    grid_width: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Width(f32),
    Gap(f32),
    LineGap(f32),
    GridWidth(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            width: 360.0,
            gap: 8.0,
            line_gap: 8.0,
            grid_width: 360.0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Width(width) => self.width = width,
            Edit::Gap(gap) => self.gap = gap,
            Edit::LineGap(gap) => self.line_gap = gap,
            Edit::GridWidth(width) => self.grid_width = width,
        }
    }
}

const STACKS: Demo = Demo::new("Stacks", SOURCE, "fn stacks").figures();
const PLACED: Demo = Demo::new("A canvas", SOURCE, "fn placed")
    .about("Each child lies where its position says. The later ones lie over the earlier.")
    .drawing(360.0, 170.0);
const WRAPPED: Demo = Demo::new("Lines that wrap", SOURCE, "fn wrapped").about(
    "What does not fit in a line starts the next. Panel::wrap_vstack does the same with columns.",
);
const GRID: Demo = Demo::new("A grid", SOURCE, "fn grid")
    .about("The columns are 80 px, what is left between 90 and 180 px, and twice what is left. The top one spans all three.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.containers;
    STACKS.show(ui, app, stacks);
    PLACED.show(ui, app, placed);
    WRAPPED.show_with(
        ui,
        app,
        |ui| wrapped(ui, state),
        |ui| {
            knob(ui, "Width", state.width, 140.0..=360.0, " px", |v| {
                Action::Containers(Edit::Width(v))
            });
            knob(ui, "Gap", state.gap, 0.0..=32.0, " px", |v| {
                Action::Containers(Edit::Gap(v))
            });
            knob(
                ui,
                "Gap of the lines",
                state.line_gap,
                0.0..=32.0,
                " px",
                |v| Action::Containers(Edit::LineGap(v)),
            );
        },
    );
    GRID.show_with(
        ui,
        app,
        |ui| grid(ui, state),
        |ui| {
            knob(ui, "Width", state.grid_width, 240.0..=360.0, " px", |v| {
                Action::Containers(Edit::GridWidth(v))
            });
        },
    );
}

fn stacks(ui: &mut Ui) {
    figure(ui, "Panel::hstack", (170.0, 120.0), |ui| {
        Panel::hstack()
            .align(Align::CENTER)
            .gap(8.0)
            .show(ui, |ui| {
                tile(ui, "1", BLUE, (44.0, 60.0));
                tile(ui, "2", GREEN, (44.0, 60.0));
                tile(ui, "3", VIOLET, (44.0, 60.0));
            });
    });
    figure(ui, "Panel::vstack", (170.0, 120.0), |ui| {
        Panel::vstack()
            .align(Align::CENTER)
            .gap(8.0)
            .show(ui, |ui| {
                tile(ui, "1", BLUE, (120.0, 34.0));
                tile(ui, "2", GREEN, (120.0, 34.0));
                tile(ui, "3", VIOLET, (120.0, 34.0));
            });
    });
    figure(ui, "Panel::zstack", (170.0, 120.0), |ui| {
        Panel::zstack()
            .align(Align::CENTER)
            .child_align(Align::CENTER)
            .show(ui, |ui| {
                tile(ui, "", BLUE, (160.0, 112.0));
                tile(ui, "2", ORANGE, (70.0, 50.0));
            });
    });
}

fn placed(ui: &mut Ui) {
    Canvas::new().size(SizeSpec::FILL).show(ui, |canvas| {
        canvas.at((0.0, 10.0), |ui| tile(ui, "0, 10", BLUE, (120.0, 60.0)));
        canvas.at((90.0, 50.0), |ui| tile(ui, "90, 50", ORANGE, (120.0, 60.0)));
        canvas.at((240.0, 90.0), |ui| {
            tile(ui, "240, 90", GREEN, (120.0, 60.0));
        });
    });
}

fn wrapped(ui: &mut Ui, state: &State) {
    const FILTERS: [&str; 9] = [
        "Luminance",
        "Red",
        "Green",
        "Blue",
        "Hydrogen",
        "Oxygen",
        "Sulfur",
        "Clear",
        "Dark",
    ];
    Panel::wrap_hstack()
        .size((state.width, Sizing::HUG))
        .padding(12.0)
        .gap(state.gap)
        .line_gap(state.line_gap)
        .chrome(tray(ui))
        .show(ui, |ui| {
            for name in FILTERS {
                tile(ui, name, BLUE, SizeSpec::HUG);
            }
        });
}

fn grid(ui: &mut Ui, state: &State) {
    let three = NonZeroU16::new(3).unwrap();
    Grid::new()
        .cols(&[
            Track::fixed(80.0),
            Track::fill(1.0).with_min(90.0).with_max(180.0),
            Track::fill(2.0),
        ])
        .rows(&[Track::HUG, Track::fixed(110.0)])
        .gap(8.0)
        .line_gap(8.0)
        .size((state.grid_width, Sizing::HUG))
        .show(ui, |grid| {
            let top = GridCell::at(0, 0).with_span(NonZeroU16::MIN, three);
            grid.cell(top, |ui| tile(ui, "Top", ORANGE, SizeSpec::FILL_W));
            grid.cell((1, 0), |ui| tile(ui, "Left", GREEN, SizeSpec::FILL));
            grid.cell((1, 1), |ui| tile(ui, "Middle", BLUE, SizeSpec::FILL));
            grid.cell((1, 2), |ui| tile(ui, "Right", VIOLET, SizeSpec::FILL));
        });
}
