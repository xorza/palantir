//! Colors: the picker, its parts, and the button that opens it.

use palantir::{
    ColorButton, ColorCoords, ColorField, ColorModel, ColorPicker, ColorStrip, ColorSwatch,
    Configure, Panel, RgbaF32, Sizing, SwatchRow,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, knob, row};
use crate::style::{BLUE, DEMO_COLORS, GREEN, ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/colors.rs",
    text: include_str!("colors.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    color: RgbaF32,
    other: RgbaF32,
    /// The last colors picked, the newest first.
    recent: Vec<RgbaF32>,
    parts: ColorCoords,
    texel: i32,
    on_button: RgbaF32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Color(RgbaF32),
    /// The color a person settled on, at the end of a drag.
    Keep(RgbaF32),
    Other(RgbaF32),
    Parts(ColorCoords),
    Texel(i32),
    OnButton(RgbaF32),
}

const RECENT: usize = 12;

impl Default for State {
    fn default() -> Self {
        Self {
            color: BLUE,
            other: VIOLET,
            recent: DEMO_COLORS.to_vec(),
            parts: ColorCoords::from_color(GREEN, ColorModel::Okhsv, 0.0),
            texel: 1,
            on_button: ORANGE,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Color(color) => self.color = color,
            Edit::Keep(color) => {
                self.recent.truncate(RECENT - 1);
                self.recent.insert(0, color);
            }
            Edit::Other(color) => self.other = color,
            Edit::Parts(parts) => self.parts = parts,
            Edit::Texel(texel) => self.texel = texel,
            Edit::OnButton(color) => self.on_button = color,
        }
    }
}

const PICKERS: Demo = Demo::new("The picker", SOURCE, "fn pickers")
    .about("The left one keeps a history of its own. The right one shows colors the app gives it: those picked at the left.");
const PARTS: Demo = Demo::new("Its parts", SOURCE, "fn parts").about(
    "For a picker of your own. They share one value, so the strip sets the hue of the field.",
);
const BUTTON: Demo = Demo::new("A button that opens it", SOURCE, "fn button");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.colors;
    PICKERS.show(ui, app, |ui| pickers(ui, state));
    PARTS.show_with(
        ui,
        app,
        |ui| parts(ui, state),
        |ui| {
            knob(ui, "Size of a texel", state.texel, 1.0..=24.0, " px", |v| {
                Action::Colors(Edit::Texel(v))
            });
        },
    );
    BUTTON.show(ui, app, |ui| button(ui, state));
}

fn pickers(ui: &mut Ui, state: &State) {
    Panel::hstack().gap(40.0).show(ui, |ui| {
        ColorPicker::new(state.color)
            .alpha(true)
            .swatches(SwatchRow::History)
            .show(ui)
            .on_change(ui, |color| Action::Colors(Edit::Color(color)))
            .on_commit(ui, |color| Action::Colors(Edit::Keep(color)));
        ColorPicker::new(state.other)
            .swatches(SwatchRow::Fixed(&state.recent))
            .show(ui)
            .on_change(ui, |color| Action::Colors(Edit::Other(color)));
    });
}

fn parts(ui: &mut Ui, state: &State) {
    Panel::hstack().gap(20.0).show(ui, |ui| {
        ColorField::new(state.parts)
            .texel_size(state.texel.unsigned_abs())
            .size((200.0, 160.0))
            .show(ui)
            .on_change(ui, |parts| Action::Colors(Edit::Parts(parts)));
        Panel::vstack()
            .gap(16.0)
            .size((150.0, Sizing::HUG))
            .show(ui, |ui| {
                ColorStrip::hue(state.parts)
                    .size((Sizing::FILL, 16.0))
                    .show(ui)
                    .on_change(ui, |parts| Action::Colors(Edit::Parts(parts)));
                ColorSwatch::new(state.parts.to_color()).size(48.0).show(ui);
            });
    });
}

fn button(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        ColorButton::new(ColorPicker::new(state.on_button).alpha(true))
            .show(ui)
            .on_change(ui, |color| Action::Colors(Edit::OnButton(color)));
        ColorSwatch::new(state.on_button).show(ui);
    });
}
