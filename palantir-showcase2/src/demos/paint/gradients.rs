//! Gradients: the sky of a poster.

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    Chrome, ColorRamp, Configure, ConicGeometry, Corners, Gradient, GradientGeometry,
    Interpolation, Justify, LinearGeometry, Panel, RadialGeometry, RgbaF32, SizeSpec, Spread, Text,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

const NIGHT: RgbaF32 = RgbaF32::hex(0x0b1026);
const VIOLET: RgbaF32 = RgbaF32::hex(0x5b3a8c);
const EMBER: RgbaF32 = RgbaF32::hex(0xf0803c);
const RED: RgbaF32 = RgbaF32::hex(0xff3b30);
const GREEN: RgbaF32 = RgbaF32::hex(0x34c759);
const BLUE: RgbaF32 = RgbaF32::hex(0x2f6bff);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Run {
    Linear,
    Radial,
    Conic,
}
const RUNS: [Choice<Run>; 3] = [
    choice!("Linear", Run::Linear),
    choice!("Radial", Run::Radial),
    choice!("Conic", Run::Conic),
];
const SPREADS: [Choice<Spread>; 3] = [
    choice!("Pad", Spread::Pad),
    choice!("Repeat", Spread::Repeat),
    choice!("Reflect", Spread::Reflect),
];
const BLENDS: [Choice<Interpolation>; 2] = [
    choice!("Oklab", Interpolation::Oklab),
    choice!("Linear RGB", Interpolation::Linear),
];

#[derive(Debug)]
pub(crate) struct Gradients {
    run: Run,
    angle: f32,
    x: f32,
    y: f32,
    radius: f32,
    spread: Spread,
    from: RgbaF32,
    middle: RgbaF32,
    to: RgbaF32,
    blend: Interpolation,
}

impl Default for Gradients {
    fn default() -> Self {
        Self {
            run: Run::Linear,
            angle: 90.0,
            x: 0.5,
            y: 0.5,
            radius: 0.5,
            spread: Spread::Pad,
            from: NIGHT,
            middle: VIOLET,
            to: EMBER,
            blend: Interpolation::Oklab,
        }
    }
}

impl Demo for Gradients {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[],
            apis: &[
                api!(GradientGeometry::Linear),
                api!(GradientGeometry::Radial),
                api!(GradientGeometry::Conic),
                api!(ColorRamp::with_interpolation),
                api!(Spread::Reflect),
                api!(Interpolation::Oklab),
            ],
        }),
        label: "Gradients",
        blurb: "Along a line, out from a point or around it, blended by eye in Oklab or as light in linear RGB.",
        gestures: &[],
        source: source!("src/demos/paint/gradients.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Dusk",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Diagonal",
            set: |d| {
                *d = Self {
                    angle: 45.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Moonrise",
            set: |d| {
                *d = Self {
                    run: Run::Radial,
                    x: 0.75,
                    y: 0.3,
                    radius: 0.8,
                    from: RgbaF32::hex(0xf5e6c8),
                    middle: VIOLET,
                    to: NIGHT,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Rings",
            set: |d| {
                *d = Self {
                    run: Run::Radial,
                    radius: 0.12,
                    spread: Spread::Repeat,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Mirrored rings",
            set: |d| {
                *d = Self {
                    run: Run::Radial,
                    radius: 0.12,
                    spread: Spread::Reflect,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Searchlight",
            set: |d| {
                *d = Self {
                    run: Run::Conic,
                    y: 1.0,
                    angle: 180.0,
                    from: NIGHT,
                    middle: RgbaF32::hex(0xcfe3ff),
                    to: NIGHT,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Blended in Oklab",
            set: |d| {
                *d = Self {
                    angle: 0.0,
                    from: RED,
                    middle: GREEN,
                    to: BLUE,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "In linear RGB",
            set: |d| {
                *d = Self {
                    angle: 0.0,
                    from: RED,
                    middle: GREEN,
                    to: BLUE,
                    blend: Interpolation::Linear,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let share = |range| Number {
            range,
            step: 0.01,
            unit: "",
        };
        inspector.group("Shape");
        inspector.choice("run", &mut self.run, &RUNS);
        let angle = Number {
            range: 0.0..=360.0,
            step: 5.0,
            unit: "°",
        };
        inspector.number("angle", &mut self.angle, angle);
        inspector.number("x", &mut self.x, share(0.0..=1.0));
        inspector.number("y", &mut self.y, share(0.0..=1.0));
        inspector.number("radius", &mut self.radius, share(0.02..=1.5));
        inspector.choice("spread", &mut self.spread, &SPREADS);
        inspector.group("Colors");
        inspector.color("from", &mut self.from);
        inspector.color("middle", &mut self.middle);
        inspector.color("to", &mut self.to);
        inspector.choice("blend", &mut self.blend, &BLENDS);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, _k: Kit) {
        let angle = f32::to_radians(self.angle);
        let center = Vec2::new(self.x, self.y);
        let geometry = match self.run {
            Run::Linear => GradientGeometry::Linear(LinearGeometry { angle }),
            Run::Radial => GradientGeometry::Radial(RadialGeometry {
                center,
                radius: Vec2::splat(self.radius),
                spread: self.spread,
            }),
            Run::Conic => GradientGeometry::Conic(ConicGeometry {
                center,
                start_angle: angle,
            }),
        };
        let ramp =
            ColorRamp::evenly([self.from, self.middle, self.to]).with_interpolation(self.blend);
        poster(ui, Gradient::new(geometry, ramp));
    }
}

fn poster(ui: &mut Ui, sky: Gradient) {
    Panel::vstack()
        .size(SizeSpec::FILL)
        .margin(M.space.xl)
        .padding(M.space.xl)
        .justify(Justify::End)
        .chrome(Chrome::from(sky).with_corners(Corners::all(M.radius.card)))
        .show(ui, |ui| {
            Text::new("Perseids")
                .color(RgbaF32::WHITE)
                .font_size(56.0)
                .bold()
                .show(ui);
            Text::new("12 August, from 23:00, on the hill")
                .color(RgbaF32::WHITE)
                .font_size(M.text.title)
                .show(ui);
        });
}
