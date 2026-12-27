//! Strokes: one stroke set on a route, a curve and a gauge in turn.

use std::f32::consts::PI;

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    ColorRamp, Configure, CubicBezier, Dash, Fit, LineCap, LineJoin, Panel, QuadraticBezier,
    RgbaF32, Shape, SizeSpec, Stroke,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

const ROUTE: [Vec2; 7] = [
    Vec2::new(0.0, 90.0),
    Vec2::new(60.0, 30.0),
    Vec2::new(105.0, 100.0),
    Vec2::new(150.0, 20.0),
    Vec2::new(205.0, 80.0),
    Vec2::new(245.0, 0.0),
    Vec2::new(300.0, 60.0),
];
const CUBIC: CubicBezier = CubicBezier {
    p0: Vec2::new(0.0, 100.0),
    p1: Vec2::new(120.0, -90.0),
    p2: Vec2::new(180.0, 190.0),
    p3: Vec2::new(300.0, 0.0),
};
const ARCH: QuadraticBezier = QuadraticBezier {
    p0: Vec2::new(0.0, 100.0),
    p1: Vec2::new(150.0, -100.0),
    p2: Vec2::new(300.0, 100.0),
};
const TEAL: RgbaF32 = RgbaF32::hex(0x2a9d8f);
const SUNSET: [RgbaF32; 3] = [
    RgbaF32::hex(0x7c3aed),
    RgbaF32::hex(0xec4899),
    RgbaF32::hex(0xf59e0b),
];
/// One a point of the route; its six segments take the first six.
const HUES: [RgbaF32; 7] = [
    RgbaF32::hex(0xef4444),
    RgbaF32::hex(0xf97316),
    RgbaF32::hex(0xeab308),
    RgbaF32::hex(0x22c55e),
    RgbaF32::hex(0x06b6d4),
    RgbaF32::hex(0x3b82f6),
    RgbaF32::hex(0x8b5cf6),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Path {
    Route,
    Points,
    Segments,
    Cubic,
    Arch,
    Gauge,
}
const PATHS: [Choice<Path>; 6] = [
    choice!("Route", Path::Route),
    choice!("Route, a color a point", Path::Points),
    choice!("Route, a color a segment", Path::Segments),
    choice!("Cubic Bézier", Path::Cubic),
    choice!("Quadratic Bézier", Path::Arch),
    choice!("Arc", Path::Gauge),
];
const JOINS: [Choice<LineJoin>; 3] = [
    choice!("Miter", LineJoin::Miter),
    choice!("Bevel", LineJoin::Bevel),
    choice!("Round", LineJoin::Round),
];
const CAPS: [Choice<LineCap>; 3] = [
    choice!("Butt", LineCap::Butt),
    choice!("Square", LineCap::Square),
    choice!("Round", LineCap::Round),
];

#[derive(Debug)]
pub(crate) struct Strokes {
    path: Path,
    color: RgbaF32,
    width: f32,
    join: LineJoin,
    cap: LineCap,
    dashed: bool,
    on: f32,
    off: f32,
    ramp: bool,
}

impl Default for Strokes {
    fn default() -> Self {
        Self {
            path: Path::Route,
            color: TEAL,
            width: 12.0,
            join: LineJoin::Round,
            cap: LineCap::Round,
            dashed: false,
            on: 24.0,
            off: 24.0,
            ramp: false,
        }
    }
}

impl Demo for Strokes {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[Page::Telemetry, Page::Patchbay],
            apis: &[
                api!(Shape::polyline),
                api!(Shape::cubic_bezier),
                api!(Shape::quadratic_bezier),
                api!(Shape::arc),
                api!(Stroke::with_join),
                api!(Stroke::with_cap),
                api!(Stroke::with_dash),
                api!(Stroke::with_ramp),
            ],
        }),
        label: "Strokes",
        blurb: "Lines, Béziers and arcs: width, corners, ends, dashes, and a color that runs along the stroke.",
        gestures: &[],
        source: source!("src/demos/paint/strokes.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Route",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Sharp corners",
            set: |d| {
                *d = Self {
                    join: LineJoin::Miter,
                    cap: LineCap::Butt,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Hairline",
            set: |d| {
                *d = Self {
                    width: 0.5,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Dashes",
            set: |d| {
                *d = Self {
                    path: Path::Cubic,
                    width: 6.0,
                    dashed: true,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Dots",
            set: |d| {
                *d = Self {
                    path: Path::Arch,
                    dashed: true,
                    on: 0.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Color a point",
            set: |d| {
                *d = Self {
                    path: Path::Points,
                    color: RgbaF32::WHITE,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Color a segment",
            set: |d| {
                *d = Self {
                    path: Path::Segments,
                    color: RgbaF32::WHITE,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Ramp",
            set: |d| {
                *d = Self {
                    path: Path::Cubic,
                    color: RgbaF32::WHITE,
                    width: 20.0,
                    ramp: true,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Gauge",
            set: |d| {
                *d = Self {
                    path: Path::Gauge,
                    color: RgbaF32::WHITE,
                    width: 28.0,
                    ramp: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let px = |range| Number {
            range,
            step: 0.5,
            unit: " px",
        };
        inspector.choice("path", &mut self.path, &PATHS);
        inspector.color("color", &mut self.color);
        inspector.number("width", &mut self.width, px(0.0..=40.0));
        inspector.choice("cap", &mut self.cap, &CAPS);
        inspector.group("Route");
        inspector.choice("join", &mut self.join, &JOINS);
        inspector.group("Curves and arcs");
        inspector.flag("dashed", &mut self.dashed);
        inspector.number("on", &mut self.on, px(0.0..=60.0));
        inspector.number("off", &mut self.off, px(1.0..=60.0));
        inspector.flag("ramp", &mut self.ramp);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, _k: Kit) {
        let route = Shape::polyline(&ROUTE).fit(Fit::Contain);
        let stroke = Stroke::new(self.color, self.width).with_cap(self.cap);
        // A polyline turns corners; a curve and an arc take dashes and a ramp.
        let angled = stroke.with_join(self.join);
        let mut smooth = stroke;
        if self.dashed {
            smooth = smooth.with_dash(Dash::new(self.on, self.off));
        }
        if self.ramp {
            smooth = smooth.with_ramp(ColorRamp::from(SUNSET));
        }
        board(ui, |ui| {
            match self.path {
                Path::Route => ui.add_shape(route, angled),
                Path::Points => ui.add_shape(route.point_colors(&HUES), angled),
                Path::Segments => ui.add_shape(route.segment_colors(&HUES[..6]), angled),
                Path::Cubic => ui.add_shape(Shape::cubic_bezier(CUBIC).fit(Fit::Contain), smooth),
                Path::Arch => ui.add_shape(Shape::quadratic_bezier(ARCH).fit(Fit::Contain), smooth),
                Path::Gauge => ui.add_shape(Shape::arc(0.75 * PI, 1.5 * PI), smooth),
            };
        });
    }
}

/// The stage less the room a wide stroke's corner takes past its points.
fn board(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::canvas()
        .size(SizeSpec::FILL)
        .margin(56.0)
        .show(ui, body);
}
