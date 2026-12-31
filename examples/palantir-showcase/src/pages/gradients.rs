//! Gradients: along a line, out from a point, and around one.

use palantir::glam::Vec2;
use palantir::{
    Block, Chrome, ColorButton, ColorPicker, Configure, Gradient, GradientGeometry, Interpolation,
    RadialGeometry, RgbaF32, SizeSpec, Spread, Stop, Text,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, figure, knob, row};
use crate::style::{self, BLUE};

const SOURCE: Source = Source {
    file: "pages/gradients.rs",
    text: include_str!("gradients.rs"),
};

const NAVY: RgbaF32 = RgbaF32::hex(0x1a1a2e);
const SKY: RgbaF32 = RgbaF32::hex(0x4c5cdb);
const YELLOW: RgbaF32 = RgbaF32::hex(0xfacc15);
const RED: RgbaF32 = RgbaF32::hex(0xff5e44);
const GREEN: RgbaF32 = RgbaF32::hex(0x46c46c);
const PINK: RgbaF32 = RgbaF32::hex(0xd14fdf);

#[derive(Debug)]
pub(crate) struct State {
    from: RgbaF32,
    to: RgbaF32,
    angle: f32,
    blend: Interpolation,
    reach: f32,
    beyond: Spread,
    start: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    From(RgbaF32),
    To(RgbaF32),
    Angle(f32),
    Blend(Interpolation),
    Reach(f32),
    Beyond(Spread),
    Start(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            from: RED,
            to: GREEN,
            angle: 0.0,
            blend: Interpolation::Oklab,
            reach: 0.5,
            beyond: Spread::Pad,
            start: 0.0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::From(color) => self.from = color,
            Edit::To(color) => self.to = color,
            Edit::Angle(angle) => self.angle = angle,
            Edit::Blend(blend) => self.blend = blend,
            Edit::Reach(reach) => self.reach = reach,
            Edit::Beyond(beyond) => self.beyond = beyond,
            Edit::Start(start) => self.start = start,
        }
    }
}

const LINEAR: Demo = Demo::new("Along a line", SOURCE, "fn linear")
    .about(
        "Light passes through a muddy middle between red and green. Oklab blends as the eye sees.",
    )
    .drawing(360.0, 170.0);
const RADIAL: Demo = Demo::new("Out from a point", SOURCE, "fn radial")
    .about("Past its reach a gradient holds its last color, starts over, or runs back.")
    .drawing(220.0, 220.0);
const CONIC: Demo = Demo::new("Around a point", SOURCE, "fn conic").drawing(220.0, 220.0);
const STOPS: Demo = Demo::new("Stops", SOURCE, "fn stops")
    .about("As many colors as you want, evenly spaced or each at a place of its own.")
    .figures();

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const BLENDS: [(Interpolation, &str); 2] = [
        (Interpolation::Oklab, "Oklab"),
        (Interpolation::Linear, "Light"),
    ];
    const BEYOND: [(Spread, &str); 3] = [
        (Spread::Pad, "Hold"),
        (Spread::Repeat, "Repeat"),
        (Spread::Reflect, "Reflect"),
    ];
    let state = &app.pages.gradients;
    LINEAR.show_with(
        ui,
        app,
        |ui| linear(ui, state),
        |ui| {
            row(ui, |ui| {
                Text::new("From").color(style::colors(ui).dim).show(ui);
                ColorButton::new(ColorPicker::new(state.from))
                    .id_salt("from")
                    .show(ui)
                    .on_change(ui, |color| Action::Gradients(Edit::From(color)));
                Text::new("to").color(style::colors(ui).dim).show(ui);
                ColorButton::new(ColorPicker::new(state.to))
                    .id_salt("to")
                    .show(ui)
                    .on_change(ui, |color| Action::Gradients(Edit::To(color)));
            });
            knob(ui, "Angle", state.angle, 0.0..=360.0, "°", |v| {
                Action::Gradients(Edit::Angle(v))
            });
            choice(ui, "Blend in", state.blend, &BLENDS, |v| {
                Action::Gradients(Edit::Blend(v))
            });
        },
    );
    RADIAL.show_with(
        ui,
        app,
        |ui| radial(ui, state),
        |ui| {
            knob(ui, "Reach", state.reach, 0.05..=1.0, "", |v| {
                Action::Gradients(Edit::Reach(v))
            });
            choice(ui, "Past it", state.beyond, &BEYOND, |v| {
                Action::Gradients(Edit::Beyond(v))
            });
        },
    );
    CONIC.show_with(
        ui,
        app,
        |ui| conic(ui, state),
        |ui| {
            knob(ui, "Start", state.start, 0.0..=360.0, "°", |v| {
                Action::Gradients(Edit::Start(v))
            });
        },
    );
    STOPS.show(ui, app, stops);
}

fn linear(ui: &mut Ui, state: &State) {
    let gradient = Gradient::linear(state.angle.to_radians(), [state.from, state.to])
        .with_interpolation(state.blend);
    Block::new()
        .size(SizeSpec::FILL)
        .chrome(Chrome::rounded(gradient, 14.0))
        .show(ui);
}

fn radial(ui: &mut Ui, state: &State) {
    // The center and the radius are shares of the box.
    let geometry = GradientGeometry::Radial(RadialGeometry {
        center: Vec2::splat(0.5),
        radius: Vec2::splat(state.reach),
        spread: state.beyond,
    });
    Block::new()
        .size(SizeSpec::FILL)
        .chrome(Chrome::rounded(
            Gradient::new(geometry, [YELLOW, RED, NAVY]),
            14.0,
        ))
        .show(ui);
}

fn conic(ui: &mut Ui, state: &State) {
    // The first color is the last one too, so no seam shows.
    let wheel = [RED, YELLOW, GREEN, BLUE, SKY, PINK, RED];
    let gradient = Gradient::conic(Vec2::splat(0.5), state.start.to_radians(), wheel);
    Block::new()
        .size(SizeSpec::FILL)
        .chrome(Chrome::rounded(gradient, 110.0))
        .show(ui);
}

fn stops(ui: &mut Ui) {
    let size = (180.0, 120.0);
    let even = Gradient::vertical([NAVY, SKY, PINK, YELLOW]);
    figure(ui, "Evenly spaced", size, |ui| {
        Block::new()
            .size(SizeSpec::FILL)
            .chrome(Chrome::rounded(even, 14.0))
            .show(ui);
    });
    let placed = Gradient::vertical([
        Stop::new(0.0, NAVY),
        Stop::new(0.7, SKY),
        Stop::new(1.0, YELLOW),
    ]);
    figure(ui, "Each at its place", size, |ui| {
        Block::new()
            .size(SizeSpec::FILL)
            .chrome(Chrome::rounded(placed, 14.0))
            .show(ui);
    });
    let oval = Gradient::radial(
        Vec2::new(0.3, 0.3),
        Vec2::new(0.9, 0.6),
        [YELLOW, RED, NAVY],
    );
    figure(ui, "An oval, off its center", size, |ui| {
        Block::new()
            .size(SizeSpec::FILL)
            .chrome(Chrome::rounded(oval, 14.0))
            .show(ui);
    });
}
