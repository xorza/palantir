//! Shapes: a player's buttons, of a square, a disc, a triangle or two bars, and a star.

use palantir::Recording;
use std::f32::consts::{FRAC_PI_2, PI};

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{Border, Configure, Mesh, Paint, Panel, Rect, RgbaF32, Shape, Sizing, WidgetId};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

const DISC: Rect = Rect::new(120.0, 0.0, 180.0, 180.0);
/// The play sign's corners, their mean at the disc's center.
const PLAY: [Vec2; 3] = [
    Vec2::new(186.0, 48.0),
    Vec2::new(186.0, 132.0),
    Vec2::new(258.0, 90.0),
];
const PAUSE: [Rect; 2] = [
    Rect::new(178.0, 52.0, 24.0, 76.0),
    Rect::new(218.0, 52.0, 24.0, 76.0),
];
const STOP: Rect = Rect::new(12.0, 54.0, 72.0, 72.0);
const STAR: Rect = Rect::new(336.0, 54.0, 72.0, 72.0);
const BLUE: RgbaF32 = RgbaF32::hex(0x3b82f6);
const INK: RgbaF32 = RgbaF32::hex(0xf6f7fa);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sign {
    Play,
    Pause,
}
const SIGNS: [Choice<Sign>; 2] = [choice!("Play", Sign::Play), choice!("Pause", Sign::Pause)];

#[derive(Debug)]
pub(crate) struct Shapes {
    sign: Sign,
    fill: RgbaF32,
    radius: f32,
    border: f32,
    edge: RgbaF32,
    center: RgbaF32,
    points: RgbaF32,
}

impl Default for Shapes {
    fn default() -> Self {
        Self {
            sign: Sign::Play,
            fill: BLUE,
            radius: 10.0,
            border: 0.0,
            edge: INK,
            center: RgbaF32::hex(0xfacc15),
            points: RgbaF32::hex(0xf97316),
        }
    }
}

impl Demo for Shapes {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[Page::Telemetry],
            apis: &[
                api!(Shape::rect),
                api!(Shape::circle),
                api!(Shape::triangle),
                api!(Shape::mesh),
                api!(Mesh::add_triangle),
                api!(Paint::with_border),
            ],
        }),
        label: "Shapes",
        blurb: "Rects, circles, triangles and meshes, every corner, border and edge sharp at any size.",
        gestures: &[],
        source: source!("src/demos/paint/shapes.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Rounded",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Sharp",
            set: |d| {
                *d = Self {
                    radius: 0.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Bordered",
            set: |d| {
                *d = Self {
                    border: 4.0,
                    edge: RgbaF32::hex(0x1e3a8a),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Outline",
            set: |d| {
                *d = Self {
                    fill: RgbaF32::TRANSPARENT,
                    border: 3.0,
                    edge: BLUE,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Paused",
            set: |d| {
                *d = Self {
                    sign: Sign::Pause,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Flat star",
            set: |d| {
                *d = Self {
                    center: BLUE,
                    points: BLUE,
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
        inspector.group("Button");
        inspector.choice("sign", &mut self.sign, &SIGNS);
        inspector.color("fill", &mut self.fill);
        inspector.number("radius", &mut self.radius, px(0.0..=24.0));
        inspector.number("border", &mut self.border, px(0.0..=12.0));
        inspector.color("edge", &mut self.edge);
        inspector.group("Star");
        inspector.color("center", &mut self.center);
        inspector.color("points", &mut self.points);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, _k: Kit) {
        let border = Border::new(self.edge, self.border);
        let button = Paint::from(self.fill).with_border(border);
        let sign = Paint::from(INK).with_border(border);
        board(ui, |ui| {
            ui.add_shape(Shape::rect().at(STOP).corners(self.radius), button.clone());
            ui.add_shape(Shape::circle().at(DISC), button);
            match self.sign {
                Sign::Play => {
                    let [a, b, c] = PLAY;
                    ui.add_shape(Shape::triangle(a, b, c).radius(self.radius), sign);
                }
                Sign::Pause => {
                    for bar in PAUSE {
                        let bar = Shape::rect().at(bar).corners(self.radius);
                        ui.add_shape(bar, sign.clone());
                    }
                }
            }
            star(ui, self.center, self.points);
        });
    }
}

fn board(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::canvas()
        .size((Sizing::fixed(420.0), Sizing::fixed(180.0)))
        .show(ui, body);
}

/// A star of ten triangles about its center, each vertex in a color of its own, the ones between
/// blended. The mesh is kept and built again only for other colors: a new one each frame allocates.
fn star(ui: &mut Ui, center: RgbaF32, points: RgbaF32) {
    #[derive(Debug)]
    struct Star {
        of: [RgbaF32; 2],
        mesh: Mesh,
    }
    let id = WidgetId::from_hash("showcase::shapes::star");
    ui.with_state::<Option<Star>, _>(id, |ui, held| {
        held.take_if(|held| held.of != [center, points]);
        let star = held.get_or_insert_with(|| Star {
            of: [center, points],
            mesh: star_mesh(center, points),
        });
        ui.add_shape(Shape::mesh(&star.mesh), RgbaF32::WHITE);
    });
}

fn star_mesh(center: RgbaF32, points: RgbaF32) -> Mesh {
    let middle = STAR.center();
    let outer = STAR.size.w / 2.0;
    // The inner corners of a pentagram lie at 1/φ² of its radius.
    let inner = outer * 0.381_966;
    let mut mesh = Mesh::with_capacity(11, 30);
    let hub = mesh.add_vertex(middle, center);
    for (idx, radius) in (0_u8..10).zip([outer, inner].into_iter().cycle()) {
        let turn = Vec2::from_angle(f32::from(idx) * PI / 5.0 - FRAC_PI_2);
        mesh.add_vertex(middle + turn * radius, points);
    }
    for idx in 0..10 {
        mesh.add_triangle(hub, 1 + idx, 1 + (idx + 1) % 10);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use palantir::RgbaF32;
    use palantir::glam::Vec2;

    use crate::demos::paint::shapes::{STAR, star_mesh};

    /// Ten triangles about a hub, one point up: the star is as high as its top point, 36 px over
    /// the middle, and its lowest two, 36·cos 36° ≈ 29.12 px under it.
    #[test]
    fn the_star_stands_on_two_points() {
        let mesh = star_mesh(RgbaF32::WHITE, RgbaF32::BLACK);
        let bbox = mesh.bbox();
        let middle = STAR.center();
        assert_eq!(middle, Vec2::new(372.0, 90.0));
        assert!((bbox.min.y - 54.0).abs() < 1e-4, "{bbox:?}");
        assert!(
            (bbox.min.y + bbox.size.h - 119.124_6).abs() < 1e-3,
            "{bbox:?}"
        );
    }
}
