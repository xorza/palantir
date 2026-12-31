//! Stroked geometry: sub-pixel hairlines to wide widths, joins, caps, dashes, per-point and
//! per-segment polyline colors, béziers and circular arcs in solid and ramped colors. Every tile pushes raw
//! `Shape`s through `ui.add_shape` onto the GPU curve pipeline, with no CPU tessellation.

use palantir::glam::Vec2;
use palantir::{
    ColorRamp, ComboBox, Configure, CubicBezier, Dash, LineCap, LineJoin, QuadraticBezier, Rect,
    RgbaF32, Shape, Size, Sizing, Stroke, Text,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    live(ui, k, app);
    Section::new("Width")
        .apis(&[api!(type Stroke)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A float, not an integer: widths under a pixel fade instead of \
                 snapping to 1 px.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("widths 1–8 px").show(ui, k, |ui| widths(ui, k));
                DemoCell::new("hairlines 0.1–1 px").show(ui, k, |ui| hairlines(ui, k));
            });
        });

    Section::new("Joins and caps")
        .apis(&[api!(type LineJoin), api!(type LineCap)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "How a stroke turns a corner, and how it ends. The thin rules mark \
                 the line ends.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("joins — Miter / Bevel / Round").show(ui, k, |ui| joins(ui, k));
                DemoCell::new("line caps — Butt / Square / Round").show(ui, k, |ui| caps(ui, k));
                DemoCell::new("curve caps — Butt / Square / Round")
                    .show(ui, k, |ui| curve_caps(ui, k));
            });
        });

    Section::new("Dashes")
        .apis(&[api!(Stroke::with_dash), api!(Dash::new)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A length of line, then a length of gap, from the start of the path. Each dash \
                 ends in the stroke's cap, so dashes of no length with round caps are dots. A \
                 polyline draws none.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("dashes and dots").show(ui, k, |ui| dashed_lines(ui, k));
                DemoCell::new("along a circle and a bézier").show(ui, k, |ui| dashed_curves(ui, k));
                DemoCell::new("dashed gradient").show(ui, k, |ui| dashed_ramp(ui, k));
            });
        });

    Section::new("Color along a stroke")
        .apis(&[api!(type ColorRamp)])
        .show(ui, k, |ui| {
            scaffold::note(ui, k, "Per point, per segment, or a ramp along the curve.");
            scaffold::tiles(ui, |ui| {
                DemoCell::new("per-point colors").show(ui, k, |ui| per_point(ui, k));
                DemoCell::new("per-segment colors").show(ui, k, |ui| per_segment(ui, k));
                DemoCell::new("gradient along t").show(ui, k, |ui| gradient_cubic(ui, k));
                DemoCell::new("gradient, three stops").show(ui, k, |ui| gradient_multistop(ui, k));
            });
        });

    Section::new("Curves and arcs")
        .apis(&[
            api!(Shape::cubic_bezier),
            api!(Shape::quadratic_bezier),
            api!(Shape::arc),
        ])
        .show(ui, k, |ui| {
            scaffold::tiles(ui, |ui| {
                DemoCell::new("cubic bézier").show(ui, k, |ui| cubic(ui, k));
                DemoCell::new("quadratic bézier").show(ui, k, |ui| quadratic(ui, k));
                DemoCell::new("arcs & circles").show(ui, k, |ui| arcs(ui, k));
            });
        });
}

fn widths(ui: &mut Ui, k: Kit) {
    for (i, w) in [1.0_f32, 2.0, 3.0, 5.0, 8.0].iter().enumerate() {
        let y = 20.0 + i as f32 * 26.0;
        ui.add_shape(
            Shape::line(Vec2::new(16.0, y), Vec2::new(150.0, y)),
            Stroke::new(k.swatch.teal, *w),
        );
    }
}

fn hairlines(ui: &mut Ui, k: Kit) {
    for (i, w) in [0.1_f32, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
        let y = 20.0 + i as f32 * 26.0;
        ui.add_shape(
            Shape::line(Vec2::new(16.0, y), Vec2::new(150.0, y)),
            Stroke::new(k.t.ink, *w),
        );
    }
}

/// The same 90° corner three times; a non-clamp angle, so Miter really mitres.
fn joins(ui: &mut Ui, k: Kit) {
    for (y, join) in [
        (22.0_f32, LineJoin::Miter),
        (66.0, LineJoin::Bevel),
        (110.0, LineJoin::Round),
    ] {
        let points = [
            Vec2::new(24.0, y + 28.0),
            Vec2::new(84.0, y),
            Vec2::new(144.0, y + 28.0),
        ];
        ui.add_shape(
            Shape::polyline(&points),
            Stroke::new(k.swatch.teal, 5.0).with_join(join),
        );
    }
}

/// Three lines, one per cap style, sharing endpoints; thin marker rules show Butt stopping at the
/// marker, Square a half width past, Round a half-disc.
fn caps(ui: &mut Ui, k: Kit) {
    for y in [32.0_f32, 80.0, 128.0] {
        for x in [40.0_f32, 128.0] {
            ui.add_shape(
                Shape::line(Vec2::new(x, y - 14.0), Vec2::new(x, y + 14.0)),
                Stroke::new(k.t.ink, 1.0),
            );
        }
    }
    for (y, color, cap) in [
        (32.0_f32, k.swatch.red, LineCap::Butt),
        (80.0, k.swatch.lime, LineCap::Square),
        (128.0, k.swatch.teal, LineCap::Round),
    ] {
        ui.add_shape(
            Shape::line(Vec2::new(40.0, y), Vec2::new(128.0, y)),
            Stroke::new(color, 9.0).with_cap(cap),
        );
    }
}

/// Three identical curves, one per cap kind; the endpoint shape is the only delta.
fn curve_caps(ui: &mut Ui, k: Kit) {
    for (i, cap) in [LineCap::Butt, LineCap::Square, LineCap::Round]
        .iter()
        .enumerate()
    {
        let dy = i as f32 * 48.0;
        ui.add_shape(
            Shape::cubic_bezier(CubicBezier {
                p0: Vec2::new(16.0, 34.0 + dy),
                p1: Vec2::new(50.0, 10.0 + dy),
                p2: Vec2::new(114.0, 58.0 + dy),
                p3: Vec2::new(150.0, 34.0 + dy),
            }),
            Stroke::new(k.swatch.orange, 8.0).with_cap(*cap),
        );
    }
}

fn dashed_lines(ui: &mut Ui, k: Kit) {
    for (y, dash, cap) in [
        (28.0, Dash::new(12.0, 6.0), LineCap::Butt),
        (64.0, Dash::new(24.0, 4.0), LineCap::Butt),
        (100.0, Dash::new(8.0, 12.0), LineCap::Round),
        (136.0, Dash::new(0.0, 12.0), LineCap::Round),
    ] {
        ui.add_shape(
            Shape::line(Vec2::new(16.0, y), Vec2::new(150.0, y)),
            Stroke::new(k.swatch.teal, 5.0)
                .with_cap(cap)
                .with_dash(dash),
        );
    }
}

fn dashed_curves(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::circle().at(Rect::new(50.0, 12.0, 64.0, 64.0)),
        Stroke::new(k.swatch.orange, 3.0).with_dash(Dash::new(8.0, 6.0)),
    );
    ui.add_shape(
        Shape::cubic_bezier(CubicBezier {
            p0: Vec2::new(16.0, 136.0),
            p1: Vec2::new(50.0, 80.0),
            p2: Vec2::new(114.0, 176.0),
            p3: Vec2::new(150.0, 116.0),
        }),
        Stroke::new(k.swatch.lime, 4.0).with_dash(Dash::new(10.0, 6.0)),
    );
}

/// The ramp runs along the whole curve, so each dash takes the colors of its own stretch.
fn dashed_ramp(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::quadratic_bezier(QuadraticBezier {
            p0: Q0,
            p1: Q1,
            p2: Q2,
        }),
        Stroke::new(RgbaF32::WHITE, 8.0)
            .with_ramp(ColorRamp::from([k.swatch.red, k.swatch.teal]))
            .with_cap(LineCap::Round)
            .with_dash(Dash::new(10.0, 16.0)),
    );
}

fn per_point(ui: &mut Ui, k: Kit) {
    let points = [
        Vec2::new(16.0, 20.0),
        Vec2::new(58.0, 148.0),
        Vec2::new(104.0, 40.0),
        Vec2::new(150.0, 148.0),
    ];
    let cols = [k.swatch.red, k.swatch.orange, k.swatch.lime, k.swatch.teal];
    ui.add_shape(
        Shape::polyline(&points).point_colors(&cols),
        Stroke::new(RgbaF32::WHITE, 4.0),
    );
}

fn per_segment(ui: &mut Ui, k: Kit) {
    let points = [
        Vec2::new(16.0, 84.0),
        Vec2::new(40.0, 34.0),
        Vec2::new(66.0, 134.0),
        Vec2::new(92.0, 34.0),
        Vec2::new(118.0, 134.0),
        Vec2::new(144.0, 34.0),
        Vec2::new(150.0, 120.0),
    ];
    let cols = [
        k.swatch.red,
        k.swatch.orange,
        k.swatch.lime,
        k.swatch.teal,
        k.swatch.violet,
        RgbaF32::hex(0xff8fc8),
    ];
    ui.add_shape(
        Shape::polyline(&points).segment_colors(&cols),
        Stroke::new(RgbaF32::WHITE, 4.0),
    );
}

const P0: Vec2 = Vec2::new(16.0, 140.0);
const P1: Vec2 = Vec2::new(48.0, 20.0);
const P2: Vec2 = Vec2::new(118.0, 20.0);
const P3: Vec2 = Vec2::new(150.0, 140.0);

const Q0: Vec2 = Vec2::new(16.0, 140.0);
const Q1: Vec2 = Vec2::new(84.0, 14.0);
const Q2: Vec2 = Vec2::new(150.0, 140.0);

fn cubic(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::cubic_bezier(CubicBezier {
            p0: P0,
            p1: P1,
            p2: P2,
            p3: P3,
        }),
        Stroke::new(k.swatch.teal, 4.0),
    );
}

fn quadratic(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::quadratic_bezier(QuadraticBezier {
            p0: Q0,
            p1: Q1,
            p2: Q2,
        }),
        Stroke::new(k.swatch.lime, 4.0),
    );
}

/// Two-stop ramp along the curve's t (p0 → p3) over a white stroke, so the ramp shows as authored.
fn gradient_cubic(ui: &mut Ui, k: Kit) {
    ui.add_shape(
        Shape::cubic_bezier(CubicBezier {
            p0: P0,
            p1: P1,
            p2: P2,
            p3: P3,
        }),
        Stroke::new(RgbaF32::WHITE, 8.0)
            .with_ramp(ColorRamp::from([k.swatch.red, k.swatch.teal]))
            .with_cap(LineCap::Round),
    );
}

/// Three-stop ramp, through the same atlas and bake path as rounded-rect fills.
fn gradient_multistop(ui: &mut Ui, k: Kit) {
    let ramp = ColorRamp::from([k.swatch.red, k.swatch.orange, k.swatch.teal]);
    ui.add_shape(
        Shape::quadratic_bezier(QuadraticBezier {
            p0: Q0,
            p1: Q1,
            p2: Q2,
        }),
        Stroke::new(RgbaF32::WHITE, 10.0)
            .with_ramp(ramp)
            .with_cap(LineCap::Round),
    );
}

fn arcs(ui: &mut Ui, k: Kit) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let around =
        |center: Vec2, radius: f32| Rect::from_center_size(center, Size::from(2.0 * radius));
    // Full circle: a ±2π sweep closes seamlessly under Butt caps.
    ui.add_shape(
        Shape::circle().at(around(Vec2::new(44.0, 40.0), 28.0)),
        Stroke::new(k.swatch.teal, 3.0),
    );
    // 3/4 sweep with a ramp along the arc (the spinner's comet): transparent tail to full head,
    // round caps; white ramp, so the stroke color sets the hue.
    let comet = ColorRamp::from([RgbaF32::WHITE.with_alpha(0.0), RgbaF32::WHITE]);
    ui.add_shape(
        Shape::arc(-FRAC_PI_2, 1.5 * PI).at(around(Vec2::new(120.0, 40.0), 28.0)),
        Stroke::new(k.swatch.orange, 6.0)
            .with_ramp(comet)
            .with_cap(LineCap::Round),
    );
    // Gauge-style bottom arc: half sweep, fat stroke, round caps.
    ui.add_shape(
        Shape::arc(PI, PI).at(around(Vec2::new(84.0, 118.0), 36.0)),
        Stroke::new(k.swatch.lime, 10.0).with_cap(LineCap::Round),
    );
    // Thin negative-sweep quarter overlaying the gauge's track.
    ui.add_shape(
        Shape::arc(0.0, -TAU * 0.25).at(around(Vec2::new(84.0, 118.0), 25.0)),
        Stroke::new(k.swatch.red, 2.0),
    );
}

static JOINS: [(&str, LineJoin); 3] = [
    ("Miter", LineJoin::Miter),
    ("Bevel", LineJoin::Bevel),
    ("Round", LineJoin::Round),
];
static CAPS: [(&str, LineCap); 3] = [
    ("Butt", LineCap::Butt),
    ("Square", LineCap::Square),
    ("Round", LineCap::Round),
];

#[derive(Debug)]
pub(crate) struct LiveStroke {
    width: f32,
    join: (&'static str, LineJoin),
    cap: (&'static str, LineCap),
}

impl Default for LiveStroke {
    fn default() -> Self {
        Self {
            width: 10.0,
            join: JOINS[0],
            cap: CAPS[2],
        }
    }
}

fn live(ui: &mut Ui, k: Kit, app: &AppState) {
    Section::new("Live stroke")
        .apis(&[api!(type LineJoin), api!(type LineCap)])
        .show(ui, k, |ui| {
            scaffold::note(ui, k, "Set the width, the join and the cap of one zigzag.");
            let l = &app.pages.strokes;
            scaffold::row(ui, |ui| {
                Knob {
                    label: "width",
                    range: 0.5..=24.0,
                    step: 0.5,
                    unit: " px",
                }
                .show(ui, k, l.width)
                .on_change(ui, |v| Action::set(|pages| &mut pages.strokes.width, v));
                Text::new("join").style(&k.t.caption()).show(ui);
                ComboBox::new(&l.join, JOINS, |join| join.0)
                    .id_salt("join")
                    .size((100.0, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.strokes.join, v));
                Text::new("cap").style(&k.t.caption()).show(ui);
                ComboBox::new(&l.cap, CAPS, |cap| cap.0)
                    .id_salt("cap")
                    .size((100.0, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.strokes.cap, v));
            });
            let (join, cap) = (l.join.1, l.cap.1);
            let width = l.width;
            DemoCell::new("the knobs' polyline")
                .size(480.0, 160.0)
                .show(ui, k, |ui| {
                    let points = [
                        Vec2::new(40.0, 120.0),
                        Vec2::new(140.0, 30.0),
                        Vec2::new(220.0, 120.0),
                        Vec2::new(320.0, 40.0),
                        Vec2::new(420.0, 110.0),
                    ];
                    ui.add_shape(
                        Shape::polyline(&points),
                        Stroke::new(k.swatch.teal, width)
                            .with_join(join)
                            .with_cap(cap),
                    );
                });
        });
}
