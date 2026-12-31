//! Strokes: lines and curves, their joins, caps, dashes and colors.

use std::f32::consts::{FRAC_PI_2, PI};

use palantir::glam::Vec2;
use palantir::{
    ColorRamp, CubicBezier, Dash, LineCap, LineJoin, QuadraticBezier, RgbaF32, Shape, Stroke,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, figure, knob};
use crate::style::{self, BLUE, GREEN, ORANGE, RED, VIOLET};

const SOURCE: Source = Source {
    file: "pages/strokes.rs",
    text: include_str!("strokes.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    width: f32,
    join: LineJoin,
    cap: LineCap,
    dash: f32,
    gap: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Width(f32),
    Join(LineJoin),
    Cap(LineCap),
    Dash(f32),
    Gap(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            width: 14.0,
            join: LineJoin::Round,
            cap: LineCap::Round,
            dash: 10.0,
            gap: 12.0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Width(width) => self.width = width,
            Edit::Join(join) => self.join = join,
            Edit::Cap(cap) => self.cap = cap,
            Edit::Dash(dash) => self.dash = dash,
            Edit::Gap(gap) => self.gap = gap,
        }
    }
}

const ZIGZAG: Demo = Demo::new("Width, join and cap", SOURCE, "fn zigzag").drawing(360.0, 170.0);
const THIN: Demo = Demo::new("Thinner than a pixel", SOURCE, "fn thin")
    .about("From 1 px down to 0.1 px: a line fades as it gets thinner, and never jumps to a whole pixel.")
    .drawing(360.0, 110.0);
const CURVES: Demo = Demo::new("Curves and arcs", SOURCE, "fn curves").figures();
const DASHED: Demo = Demo::new("Dashes", SOURCE, "fn dashed")
    .about(
        "Each dash ends in the cap of its line, so dashes of no length with a round cap are dots.",
    )
    .drawing(360.0, 150.0);
const COLORS: Demo = Demo::new("Colors along a line", SOURCE, "fn colors").figures();

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const JOINS: [(LineJoin, &str); 3] = [
        (LineJoin::Miter, "Miter"),
        (LineJoin::Bevel, "Bevel"),
        (LineJoin::Round, "Round"),
    ];
    const CAPS: [(LineCap, &str); 3] = [
        (LineCap::Butt, "Butt"),
        (LineCap::Square, "Square"),
        (LineCap::Round, "Round"),
    ];
    let state = &app.pages.strokes;
    ZIGZAG.show_with(
        ui,
        app,
        |ui| zigzag(ui, state),
        |ui| {
            knob(ui, "Width", state.width, 1.0..=28.0, " px", |v| {
                Action::Strokes(Edit::Width(v))
            });
            choice(ui, "Join", state.join, &JOINS, |v| {
                Action::Strokes(Edit::Join(v))
            });
            choice(ui, "Cap", state.cap, &CAPS, |v| {
                Action::Strokes(Edit::Cap(v))
            });
        },
    );
    THIN.show(ui, app, thin);
    CURVES.show(ui, app, curves);
    DASHED.show_with(
        ui,
        app,
        |ui| dashed(ui, state),
        |ui| {
            knob(ui, "Dash", state.dash, 0.0..=40.0, " px", |v| {
                Action::Strokes(Edit::Dash(v))
            });
            knob(ui, "Gap", state.gap, 4.0..=40.0, " px", |v| {
                Action::Strokes(Edit::Gap(v))
            });
        },
    );
    COLORS.show(ui, app, colors);
}

fn zigzag(ui: &mut Ui, state: &State) {
    let points = [
        Vec2::new(20.0, 140.0),
        Vec2::new(100.0, 30.0),
        Vec2::new(180.0, 140.0),
        Vec2::new(260.0, 40.0),
        Vec2::new(340.0, 130.0),
    ];
    let stroke = Stroke::new(BLUE, state.width)
        .with_join(state.join)
        .with_cap(state.cap);
    ui.add_shape(Shape::polyline(&points), stroke);
}

fn thin(ui: &mut Ui) {
    let ink = style::colors(ui).ink;
    for (line, width) in [1.0, 0.75, 0.5, 0.25, 0.1].into_iter().enumerate() {
        let y = 15.0 + 20.0 * line as f32;
        let line = Shape::line(Vec2::new(0.0, y), Vec2::new(360.0, y));
        ui.add_shape(line, Stroke::new(ink, width));
    }
}

const SIZE: (f32, f32) = (150.0, 130.0);
const CUBIC: CubicBezier = CubicBezier {
    p0: Vec2::new(8.0, 122.0),
    p1: Vec2::new(40.0, -30.0),
    p2: Vec2::new(110.0, 160.0),
    p3: Vec2::new(142.0, 8.0),
};
const QUADRATIC: QuadraticBezier = QuadraticBezier {
    p0: Vec2::new(8.0, 122.0),
    p1: Vec2::new(75.0, -80.0),
    p2: Vec2::new(142.0, 122.0),
};

fn curves(ui: &mut Ui) {
    figure(ui, "Four points", SIZE, |ui| {
        ui.add_shape(Shape::cubic_bezier(CUBIC), Stroke::new(BLUE, 4.0));
    });
    figure(ui, "Three points", SIZE, |ui| {
        ui.add_shape(Shape::quadratic_bezier(QUADRATIC), Stroke::new(GREEN, 4.0));
    });
    figure(ui, "An arc", (120.0, 130.0), |ui| {
        // From the top, three quarters of the way round.
        let arc = Shape::arc(-FRAC_PI_2, 1.5 * PI);
        ui.add_shape(arc, Stroke::new(ORANGE, 8.0).with_cap(LineCap::Round));
    });
}

fn dashed(ui: &mut Ui, state: &State) {
    let dash = Dash::new(state.dash, state.gap);
    let stroke = Stroke::new(BLUE, 5.0)
        .with_cap(LineCap::Round)
        .with_dash(dash);
    let line = Shape::line(Vec2::new(10.0, 14.0), Vec2::new(350.0, 14.0));
    ui.add_shape(line, stroke);
    let curve = QuadraticBezier {
        p0: Vec2::new(10.0, 140.0),
        p1: Vec2::new(180.0, -40.0),
        p2: Vec2::new(350.0, 140.0),
    };
    ui.add_shape(Shape::quadratic_bezier(curve), stroke);
}

fn colors(ui: &mut Ui) {
    // The color of the stroke multiplies those along it, so white leaves them as they are.
    let white = Stroke::new(RgbaF32::WHITE, 6.0).with_cap(LineCap::Round);
    let points = [
        Vec2::new(8.0, 110.0),
        Vec2::new(50.0, 20.0),
        Vec2::new(100.0, 110.0),
        Vec2::new(142.0, 20.0),
    ];
    figure(ui, "A ramp", SIZE, |ui| {
        let ramp = ColorRamp::from([RED, ORANGE, BLUE]);
        ui.add_shape(Shape::cubic_bezier(CUBIC), white.with_ramp(ramp));
    });
    figure(ui, "At each point", SIZE, |ui| {
        let line = Shape::polyline(&points).point_colors(&[RED, ORANGE, GREEN, BLUE]);
        ui.add_shape(line, white);
    });
    figure(ui, "On each piece", SIZE, |ui| {
        let line = Shape::polyline(&points).segment_colors(&[RED, GREEN, VIOLET]);
        ui.add_shape(line, white);
    });
}
