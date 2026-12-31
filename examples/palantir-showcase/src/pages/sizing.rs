//! Sizing and spacing: how wide a widget gets, and what is left around it.

use palantir::{Block, Chrome, Configure, Justify, Panel, SizeSpec, Sizing, VAlign, Visibility};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, tile, tray};
use crate::style::{BLUE, GREEN, ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/sizing.rs",
    text: include_str!("sizing.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    first: Sizing,
    second: Sizing,
    third: Sizing,
    justify: Justify,
    padding: f32,
    gap: f32,
    room: f32,
    align: VAlign,
    margin: f32,
    visibility: Visibility,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    First(Sizing),
    Second(Sizing),
    Third(Sizing),
    Justify(Justify),
    Padding(f32),
    Gap(f32),
    Room(f32),
    Align(VAlign),
    Margin(f32),
    Visibility(Visibility),
}

impl Default for State {
    fn default() -> Self {
        Self {
            first: FIXED,
            second: Sizing::HUG,
            third: Sizing::FILL,
            justify: Justify::Start,
            padding: 12.0,
            gap: 12.0,
            room: 320.0,
            align: VAlign::Center,
            margin: -24.0,
            visibility: Visibility::Visible,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::First(sizing) => self.first = sizing,
            Edit::Second(sizing) => self.second = sizing,
            Edit::Third(sizing) => self.third = sizing,
            Edit::Justify(justify) => self.justify = justify,
            Edit::Padding(padding) => self.padding = padding,
            Edit::Gap(gap) => self.gap = gap,
            Edit::Room(room) => self.room = room,
            Edit::Align(align) => self.align = align,
            Edit::Margin(margin) => self.margin = margin,
            Edit::Visibility(visibility) => self.visibility = visibility,
        }
    }
}

const FIXED: Sizing = Sizing::fixed(120.0);
const SIZINGS: [(Sizing, &str); 3] = [
    (FIXED, "120 px"),
    (Sizing::HUG, "Hug"),
    (Sizing::FILL, "Fill"),
];

const LINE: Demo = Demo::new("Three in a line", SOURCE, "fn line")
    .about("Hug is as wide as what it holds. Fill takes what the others leave, and several of them share it.");
const BOUNDS: Demo = Demo::new("Fill, between bounds", SOURCE, "fn bounds").about(
    "The blue one never gets narrower than 90 px or wider than 200 px. The other takes the rest.",
);
const ALIGN: Demo = Demo::new("Across the line", SOURCE, "fn align").about(
    "The panel places all of them. The orange one says for itself that it goes to the bottom.",
);
const MARGIN: Demo = Demo::new("Margin", SOURCE, "fn margin")
    .about("Room around one widget. Below zero it pulls the widget over its neighbor.");
const HIDDEN: Demo = Demo::new("Hidden or gone", SOURCE, "fn hidden")
    .about("A hidden widget keeps its place, and a collapsed one gives it up.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const JUSTIFY: [(Justify, &str); 5] = [
        (Justify::Start, "Start"),
        (Justify::Center, "Center"),
        (Justify::End, "End"),
        (Justify::SpaceBetween, "Space between"),
        (Justify::SpaceAround, "Space around"),
    ];
    const ALIGNS: [(VAlign, &str); 3] = [
        (VAlign::Top, "Top"),
        (VAlign::Center, "Center"),
        (VAlign::Bottom, "Bottom"),
    ];
    const VISIBILITY: [(Visibility, &str); 3] = [
        (Visibility::Visible, "Visible"),
        (Visibility::Hidden, "Hidden"),
        (Visibility::Collapsed, "Collapsed"),
    ];
    let state = &app.pages.sizing;
    LINE.show_with(
        ui,
        app,
        |ui| line(ui, state),
        |ui| {
            choice(ui, "First", state.first, &SIZINGS, |v| {
                Action::Sizing(Edit::First(v))
            });
            choice(ui, "Second", state.second, &SIZINGS, |v| {
                Action::Sizing(Edit::Second(v))
            });
            choice(ui, "Third", state.third, &SIZINGS, |v| {
                Action::Sizing(Edit::Third(v))
            });
            choice(ui, "Where the rest goes", state.justify, &JUSTIFY, |v| {
                Action::Sizing(Edit::Justify(v))
            });
            knob(ui, "Padding", state.padding, 0.0..=40.0, " px", |v| {
                Action::Sizing(Edit::Padding(v))
            });
            knob(ui, "Gap", state.gap, 0.0..=40.0, " px", |v| {
                Action::Sizing(Edit::Gap(v))
            });
        },
    );
    BOUNDS.show_with(
        ui,
        app,
        |ui| bounds(ui, state),
        |ui| {
            knob(
                ui,
                "Width of the panel",
                state.room,
                160.0..=360.0,
                " px",
                |v| Action::Sizing(Edit::Room(v)),
            );
        },
    );
    ALIGN.show_with(
        ui,
        app,
        |ui| align(ui, state),
        |ui| {
            choice(ui, "The panel's align", state.align, &ALIGNS, |v| {
                Action::Sizing(Edit::Align(v))
            });
        },
    );
    MARGIN.show_with(
        ui,
        app,
        |ui| margin(ui, state),
        |ui| {
            knob(
                ui,
                "Margin at the left",
                state.margin,
                -60.0..=60.0,
                " px",
                |v| Action::Sizing(Edit::Margin(v)),
            );
        },
    );
    HIDDEN.show_with(
        ui,
        app,
        |ui| hidden(ui, state),
        |ui| {
            choice(ui, "The orange one", state.visibility, &VISIBILITY, |v| {
                Action::Sizing(Edit::Visibility(v))
            });
        },
    );
}

fn line(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(state.padding)
        .gap(state.gap)
        .justify(state.justify)
        .chrome(tray(ui))
        .show(ui, |ui| {
            tile(ui, "First", BLUE, (state.first, 40.0));
            tile(ui, "Second", GREEN, (state.second, 40.0));
            tile(ui, "Third", VIOLET, (state.third, 40.0));
        });
}

fn bounds(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size((state.room, Sizing::HUG))
        .padding(12.0)
        .gap(12.0)
        .chrome(tray(ui))
        .show(ui, |ui| {
            Block::new()
                .size((Sizing::FILL, 40.0))
                .min_size((90.0, 0.0))
                .max_size((200.0, f32::INFINITY))
                .chrome(Chrome::rounded(BLUE, 8.0))
                .show(ui);
            tile(ui, "The rest", GREEN, (Sizing::fill(2.0), 40.0));
        });
}

fn align(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size((Sizing::FILL, 130.0))
        .padding(12.0)
        .gap(12.0)
        .child_align(state.align)
        .chrome(tray(ui))
        .show(ui, |ui| {
            tile(ui, "One", BLUE, (80.0, 36.0));
            tile(ui, "Two", GREEN, (80.0, 60.0));
            Block::new()
                .size((80.0, 36.0))
                .align(VAlign::Bottom)
                .chrome(Chrome::rounded(ORANGE, 8.0))
                .show(ui);
        });
}

fn margin(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(12.0)
        .chrome(tray(ui))
        .show(ui, |ui| {
            tile(ui, "One", BLUE, (100.0, 48.0));
            Block::new()
                .size((100.0, 48.0))
                .margin((state.margin, 8.0, 0.0, 0.0))
                .chrome(Chrome::rounded(ORANGE.with_alpha(0.85), 8.0))
                .show(ui);
        });
}

fn hidden(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .padding(12.0)
        .gap(12.0)
        .chrome(tray(ui))
        .show(ui, |ui| {
            tile(ui, "One", BLUE, (80.0, 36.0));
            Block::new()
                .size((80.0, 36.0))
                .visibility(state.visibility)
                .chrome(Chrome::rounded(ORANGE, 8.0))
                .show(ui);
            tile(ui, "Three", BLUE, (80.0, 36.0));
        });
}
