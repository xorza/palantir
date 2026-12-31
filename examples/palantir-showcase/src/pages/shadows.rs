//! Shadows: under a widget, inside it, and several at once.

use palantir::glam::Vec2;
use palantir::{Block, Canvas, Chrome, Configure, Rect, RgbaF32, Shadow, Shape, SizeSpec};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob};
use crate::style::{BLUE, GREY, VIOLET};

const SOURCE: Source = Source {
    file: "pages/shadows.rs",
    text: include_str!("shadows.rs"),
};

const CARD: RgbaF32 = RgbaF32::hex(0xf2f2f7);

#[derive(Debug)]
pub(crate) struct State {
    offset: f32,
    blur: f32,
    spread: f32,
    darkness: f32,
    color: RgbaF32,
    depth: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Offset(f32),
    Blur(f32),
    Spread(f32),
    Darkness(f32),
    Color(RgbaF32),
    Depth(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            offset: 14.0,
            blur: 16.0,
            spread: 0.0,
            darkness: 0.4,
            color: RgbaF32::BLACK,
            depth: 6.0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Offset(offset) => self.offset = offset,
            Edit::Blur(blur) => self.blur = blur,
            Edit::Spread(spread) => self.spread = spread,
            Edit::Darkness(darkness) => self.darkness = darkness,
            Edit::Color(color) => self.color = color,
            Edit::Depth(depth) => self.depth = depth,
        }
    }
}

const DROP: Demo = Demo::new("Drop shadow", SOURCE, "fn drop")
    .drawing(220.0, 140.0)
    .over(GREY);
const INSET: Demo = Demo::new("Inset shadow", SOURCE, "fn inset")
    .about("Drawn over the fill, inside the edge, so the box reads as a hollow.")
    .drawing(220.0, 140.0)
    .over(GREY);
const STACKED: Demo = Demo::new("Several at once", SOURCE, "fn stacked")
    .about("One widget wears one shadow. A drawing can lay down as many as it wants, the deepest first.")
    .drawing(220.0, 140.0)
    .over(GREY);

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const COLORS: [(RgbaF32, &str); 3] = [
        (RgbaF32::BLACK, "Black"),
        (BLUE, "Blue"),
        (VIOLET, "Violet"),
    ];
    let state = &app.pages.shadows;
    DROP.show_with(
        ui,
        app,
        |ui| drop(ui, state),
        |ui| {
            choice(ui, "Color", state.color, &COLORS, |v| {
                Action::Shadows(Edit::Color(v))
            });
            knob(ui, "Offset", state.offset, 0.0..=40.0, " px", |v| {
                Action::Shadows(Edit::Offset(v))
            });
            knob(ui, "Blur", state.blur, 0.0..=40.0, " px", |v| {
                Action::Shadows(Edit::Blur(v))
            });
            knob(ui, "Spread", state.spread, -16.0..=16.0, " px", |v| {
                Action::Shadows(Edit::Spread(v))
            });
            knob(ui, "Darkness", state.darkness, 0.0..=1.0, "", |v| {
                Action::Shadows(Edit::Darkness(v))
            });
        },
    );
    INSET.show_with(
        ui,
        app,
        |ui| inset(ui, state),
        |ui| {
            knob(ui, "Depth", state.depth, 0.0..=20.0, " px", |v| {
                Action::Shadows(Edit::Depth(v))
            });
        },
    );
    STACKED.show(ui, app, stacked);
}

fn drop(ui: &mut Ui, state: &State) {
    let color = state.color.with_alpha(state.darkness);
    let shadow = Shadow::drop(color, Vec2::new(0.0, state.offset), state.blur);
    Block::new()
        .size(SizeSpec::FILL)
        .chrome(Chrome::rounded(CARD, 18.0).with_shadow(shadow.with_spread(state.spread)))
        .show(ui);
}

fn inset(ui: &mut Ui, state: &State) {
    let color = RgbaF32::BLACK.with_alpha(0.45);
    let shadow = Shadow::inset(color, Vec2::new(0.0, state.depth / 2.0), state.depth);
    Block::new()
        .size(SizeSpec::FILL)
        .chrome(Chrome::rounded(CARD, 18.0).with_shadow(shadow))
        .show(ui);
}

fn stacked(ui: &mut Ui) {
    Canvas::new().size(SizeSpec::FILL).show(ui, |canvas| {
        let ui = canvas.ui();
        let card = Shape::rect()
            .at(Rect::new(0.0, 0.0, 220.0, 140.0))
            .corners(18.0);
        for (offset, blur, darkness) in [(30.0, 24.0, 0.18), (12.0, 10.0, 0.22), (2.0, 2.0, 0.3)] {
            let color = RgbaF32::BLACK.with_alpha(darkness);
            ui.add_shape(card, Shadow::drop(color, Vec2::new(0.0, offset), blur));
        }
        ui.add_shape(card, CARD);
    });
}
