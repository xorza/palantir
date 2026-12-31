//! Clip and transform: what a panel cuts off, and how it moves and scales all it holds.

use palantir::glam::Vec2;
use palantir::{
    Align, Block, Border, Button, Canvas, Chrome, ClipMode, Configure, CubicBezier, LineCap, Panel,
    Rect, Shape, SizeSpec, Stroke, Text, TranslateScale, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, figure, knob, tray};
use crate::style::{self, BLUE, GREEN, ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/clip.rs",
    text: include_str!("clip.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    mode: ClipMode,
    padding: f32,
    right: f32,
    down: f32,
    scale: f32,
    clicks: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Mode(ClipMode),
    Padding(f32),
    Right(f32),
    Down(f32),
    Scale(f32),
    Click,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mode: ClipMode::Rounded,
            padding: 24.0,
            right: 0.0,
            down: 0.0,
            scale: 1.25,
            clicks: 0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Mode(mode) => self.mode = mode,
            Edit::Padding(padding) => self.padding = padding,
            Edit::Right(right) => self.right = right,
            Edit::Down(down) => self.down = down,
            Edit::Scale(scale) => self.scale = scale,
            Edit::Click => self.clicks += 1,
        }
    }
}

const CUT: Demo = Demo::new("What a panel cuts off", SOURCE, "fn cut")
    .about("The orange child is 18 px larger than the panel on each side. Padding moves the cut inward.")
    .drawing(240.0, 240.0);
const HELD: Demo = Demo::new("Anything in a round panel", SOURCE, "fn held")
    .about("The edge is smooth, and panels within panels are cut by both.")
    .figures();
const MOVED: Demo = Demo::new("Moved and scaled", SOURCE, "fn moved")
    .about("The outer panel takes all it holds along, the frame and its clicks too.")
    .drawing(280.0, 200.0);

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const MODES: [(ClipMode, &str); 3] = [
        (ClipMode::None, "None"),
        (ClipMode::Rect, "Square"),
        (ClipMode::Rounded, "Round"),
    ];
    let state = &app.pages.clip;
    CUT.show_with(
        ui,
        app,
        |ui| cut(ui, state),
        |ui| {
            choice(ui, "Cut", state.mode, &MODES, |v| {
                Action::Clip(Edit::Mode(v))
            });
            knob(ui, "Padding", state.padding, 0.0..=48.0, " px", |v| {
                Action::Clip(Edit::Padding(v))
            });
        },
    );
    HELD.show(ui, app, held);
    MOVED.show_with(
        ui,
        app,
        |ui| moved(ui, state),
        |ui| {
            knob(ui, "To the right", state.right, -40.0..=80.0, " px", |v| {
                Action::Clip(Edit::Right(v))
            });
            knob(ui, "Down", state.down, -40.0..=80.0, " px", |v| {
                Action::Clip(Edit::Down(v))
            });
            knob(ui, "Scale", state.scale, 0.5..=2.0, "×", |v| {
                Action::Clip(Edit::Scale(v))
            });
        },
    );
}

fn cut(ui: &mut Ui, state: &State) {
    let edge = Border::new(style::colors(ui).dim, 1.5);
    Panel::zstack()
        .size(200.0)
        .align(Align::CENTER)
        .padding(state.padding)
        .chrome(Chrome::rounded(BLUE, 36.0).with_border(edge))
        .clip(state.mode)
        .show(ui, |ui| {
            Block::new()
                .size(SizeSpec::FILL)
                .margin(-18.0)
                .chrome(Chrome::new(ORANGE))
                .show(ui);
        });
}

fn held(ui: &mut Ui) {
    let round = Chrome::rounded(style::colors(ui).well, 80.0);
    figure(ui, "A curve", (160.0, 160.0), |ui| {
        Panel::zstack()
            .size(160.0)
            .chrome(round.clone())
            .clip(ClipMode::Rounded)
            .show(ui, |ui| {
                let curve = CubicBezier {
                    p0: Vec2::new(-20.0, 130.0),
                    p1: Vec2::new(50.0, -60.0),
                    p2: Vec2::new(110.0, 220.0),
                    p3: Vec2::new(180.0, 30.0),
                };
                let stroke = Stroke::new(ORANGE, 14.0).with_cap(LineCap::Round);
                ui.add_shape(Shape::cubic_bezier(curve), stroke);
            });
    });
    figure(ui, "A text", (160.0, 160.0), |ui| {
        Panel::zstack()
            .size(160.0)
            .chrome(round.clone())
            .clip(ClipMode::Rounded)
            .show(ui, |ui| {
                Text::new("Andromeda")
                    .font_size(48.0)
                    .color(GREEN)
                    .margin((-20.0, 48.0, 0.0, 0.0))
                    .show(ui);
            });
    });
    figure(ui, "Another panel", (160.0, 160.0), |ui| {
        Canvas::new()
            .size(160.0)
            .chrome(round.clone())
            .clip(ClipMode::Rounded)
            .show(ui, |canvas| {
                canvas.at((60.0, 40.0), |ui| {
                    Panel::zstack()
                        .size(130.0)
                        .chrome(Chrome::rounded(VIOLET, 65.0))
                        .clip(ClipMode::Rounded)
                        .show(ui, |ui| {
                            for line in 0..5 {
                                let left = 14.0 + 24.0 * line as f32;
                                let stripe = Shape::rect().at(Rect::new(left, 0.0, 10.0, 130.0));
                                ui.add_shape(stripe, BLUE);
                            }
                        });
                });
            });
    });
}

fn moved(ui: &mut Ui, state: &State) {
    let by = Vec2::new(state.right, state.down);
    Panel::zstack()
        .transform(TranslateScale::new(by, state.scale))
        .show(ui, |ui| {
            Panel::vstack()
                .padding(16.0)
                .gap(10.0)
                .chrome(tray(ui).with_border(Border::new(VIOLET, 2.0)))
                .show(ui, |ui| {
                    Text::new(fmt!(ui, "Clicked {} times", state.clicks)).show(ui);
                    Button::new()
                        .label("Click me")
                        .show(ui)
                        .on_click(ui, |_| Action::Clip(Edit::Click));
                });
        });
}
