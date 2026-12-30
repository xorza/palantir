//! Rounded clips against what crosses them: curves, text, shapes, strokes and other clips, each
//! placed so part of it falls outside. Every edge it crosses should be the clip's own arc,
//! antialiased, with nothing past it.

use palantir::glam::Vec2;
use palantir::{
    Block, Border, Canvas, CanvasScope, Chrome, ClipMode, Configure, Corners, CubicBezier,
    Gradient, LineCap, Paint, Panel, QuadraticBezier, Rect, RgbaF32, Shape, SizeSpec, Stroke, Text,
    TranslateScale,
};

use crate::action::Ui;
use crate::look::kit::Kit;

/// How far a clip's content hangs over it on every side.
const SPILL: f32 = 18.0;
/// The side of the board each case draws on.
pub(super) const BOARD: f32 = 200.0;

#[derive(Debug)]
pub(super) struct Case {
    pub(super) label: &'static str,
    pub(super) show: fn(&mut Ui, &mut CanvasScope, Kit),
}

pub(super) const CASES: [Case; 10] = [
    Case {
        label: "circle: a curve leaves it",
        show: curve_in_circle,
    },
    Case {
        label: "circle in an offset circle",
        show: circle_in_circle,
    },
    Case {
        label: "four radii: 56, 6, 36, 0",
        show: four_radii,
    },
    Case {
        label: "pill: text runs past",
        show: text_in_pill,
    },
    Case {
        label: "three nested, each offset",
        show: three_nested,
    },
    Case {
        label: "child fills its clip exactly",
        show: filled_clip,
    },
    Case {
        label: "hairlines across a corner",
        show: hairlines,
    },
    Case {
        label: "shapes poke out of a circle",
        show: shapes_in_circle,
    },
    Case {
        label: "a scaled subtree in a circle",
        show: scaled_in_circle,
    },
    Case {
        label: "inside a 6 px border",
        show: inside_border,
    },
];

/// A `w` × `h` rounded clip at `pos`, framed so its edge shows, holding `body`.
fn clip_at(
    ui: &mut Ui,
    canvas: &mut CanvasScope,
    k: Kit,
    pos: Vec2,
    size: Vec2,
    corners: Corners,
    body: impl FnOnce(&mut Ui, &mut CanvasScope),
) {
    canvas.at(ui, pos, |ui| {
        Canvas::new()
            .size((size.x, size.y))
            .chrome(Chrome::rounded(k.t.ground, corners).with_border(Border::new(k.t.border, 1.0)))
            .clip(ClipMode::Rounded)
            .show(ui, body)
    });
}

fn layer(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::zstack().size(SizeSpec::FILL).show(ui, body);
}

fn wash(ui: &mut Ui, color: RgbaF32) {
    layer(ui, |ui| {
        ui.add_shape(Shape::rect(), color);
    });
}

fn circle_at(
    ui: &mut Ui,
    canvas: &mut CanvasScope,
    k: Kit,
    pos: Vec2,
    d: f32,
    body: impl FnOnce(&mut Ui, &mut CanvasScope),
) {
    clip_at(
        ui,
        canvas,
        k,
        pos,
        Vec2::splat(d),
        Corners::all(d / 2.0),
        body,
    );
}

fn curve_in_circle(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    circle_at(ui, canvas, k, Vec2::splat(25.0), 150.0, |ui, _| {
        layer(ui, |ui| {
            ui.add_shape(
                Shape::cubic_bezier(CubicBezier {
                    p0: Vec2::new(-40.0, 120.0),
                    p1: Vec2::new(30.0, -60.0),
                    p2: Vec2::new(110.0, 210.0),
                    p3: Vec2::new(190.0, 30.0),
                }),
                Stroke::new(k.swatch.orange, 14.0).with_cap(LineCap::Round),
            );
            ui.add_shape(
                Shape::quadratic_bezier(QuadraticBezier {
                    p0: Vec2::new(-20.0, -20.0),
                    p1: Vec2::new(150.0, 40.0),
                    p2: Vec2::new(60.0, 180.0),
                }),
                Stroke::new(k.swatch.teal, 4.0),
            );
        });
    });
}

fn circle_in_circle(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    circle_at(ui, canvas, k, Vec2::new(10.0, 25.0), 150.0, |ui, canvas| {
        wash(ui, k.swatch.violet.with_alpha(0.35));
        circle_at(ui, canvas, k, Vec2::new(70.0, 45.0), 110.0, |ui, _| {
            layer(ui, |ui| {
                ui.add_shape(Shape::rect(), k.swatch.lime);
                for i in 0..6 {
                    let x = i as f32 * 20.0 - 4.0;
                    ui.add_shape(
                        Shape::rect().at(Rect::new(x, -10.0, 8.0, 130.0)),
                        k.swatch.teal,
                    );
                }
            });
        });
    });
}

fn four_radii(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    let size = Vec2::new(170.0, 140.0);
    clip_at(
        ui,
        canvas,
        k,
        Vec2::new(15.0, 30.0),
        size,
        Corners::new(56.0, 6.0, 36.0, 0.0),
        |ui, _| {
            layer(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(-20.0, -20.0, size.x + 40.0, size.y + 40.0)),
                    Gradient::linear(0.6, [k.swatch.red, k.swatch.teal]),
                );
                for i in 0..8 {
                    let x = i as f32 * 28.0 - 40.0;
                    ui.add_shape(
                        Shape::line(Vec2::new(x, -10.0), Vec2::new(x + 90.0, size.y + 10.0)),
                        Stroke::new(RgbaF32::WHITE, 2.0),
                    );
                }
            });
        },
    );
}

fn text_in_pill(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    clip_at(
        ui,
        canvas,
        k,
        Vec2::new(10.0, 68.0),
        Vec2::new(180.0, 64.0),
        Corners::all(32.0),
        |ui, canvas| {
            canvas.at(ui, Vec2::new(-14.0, -2.0), |ui| {
                Text::new("Overflowing text")
                    .font_size(46.0)
                    .color(k.swatch.orange)
                    .show(ui)
            });
        },
    );
}

fn three_nested(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    clip_at(
        ui,
        canvas,
        k,
        Vec2::new(8.0, 8.0),
        Vec2::new(150.0, 150.0),
        Corners::all(30.0),
        |ui, canvas| {
            wash(ui, k.swatch.violet.with_alpha(0.3));
            circle_at(ui, canvas, k, Vec2::new(50.0, 50.0), 120.0, |ui, canvas| {
                wash(ui, k.swatch.teal.with_alpha(0.5));
                clip_at(
                    ui,
                    canvas,
                    k,
                    Vec2::new(55.0, 20.0),
                    Vec2::new(90.0, 110.0),
                    Corners::all(12.0),
                    |ui, _| {
                        wash(ui, k.swatch.orange);
                    },
                );
            });
        },
    );
}

fn filled_clip(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    circle_at(ui, canvas, k, Vec2::splat(30.0), 140.0, |ui, _| {
        Block::new()
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(k.swatch.teal))
            .show(ui);
    });
}

fn hairlines(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    clip_at(
        ui,
        canvas,
        k,
        Vec2::new(30.0, 30.0),
        Vec2::new(150.0, 150.0),
        Corners::all(60.0),
        |ui, _| {
            layer(ui, |ui| {
                for i in 0..12 {
                    let t = i as f32 * 12.0;
                    ui.add_shape(
                        Shape::line(Vec2::new(-30.0, t - 20.0), Vec2::new(t + 10.0, -30.0)),
                        Stroke::new(RgbaF32::WHITE, 1.0),
                    );
                    ui.add_shape(
                        Shape::line(Vec2::new(t + 40.0, 180.0), Vec2::new(180.0, t + 40.0)),
                        Stroke::new(k.swatch.lime, 1.0),
                    );
                }
            });
        },
    );
}

fn shapes_in_circle(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    circle_at(ui, canvas, k, Vec2::splat(30.0), 140.0, |ui, _| {
        layer(ui, |ui| {
            ui.add_shape(
                Shape::triangle(
                    Vec2::new(-30.0, 120.0),
                    Vec2::new(60.0, 10.0),
                    Vec2::new(90.0, 160.0),
                )
                .radius(10.0),
                Paint::from(k.swatch.violet).with_border(Border::new(RgbaF32::WHITE, 3.0)),
            );
            ui.add_shape(
                Shape::circle().at(Rect::new(80.0, -20.0, 90.0, 90.0)),
                Paint::from(k.swatch.orange).with_border(Border::new(RgbaF32::WHITE, 3.0)),
            );
            ui.add_shape(
                Shape::rect()
                    .at(Rect::new(95.0, 95.0, 70.0, 70.0))
                    .corners(14.0),
                Border::new(k.swatch.teal, 5.0),
            );
        });
    });
}

fn scaled_in_circle(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    circle_at(ui, canvas, k, Vec2::splat(30.0), 140.0, |ui, _| {
        Canvas::new()
            .transform(TranslateScale::new(Vec2::new(-30.0, -30.0), 1.6))
            .show(ui, |ui, _| {
                layer(ui, |ui| {
                    for row in 0..5 {
                        for col in 0..5 {
                            let color = if (row + col) % 2 == 0 {
                                k.swatch.teal
                            } else {
                                k.swatch.orange
                            };
                            ui.add_shape(
                                Shape::rect()
                                    .at(Rect::new(col as f32 * 26.0, row as f32 * 26.0, 22.0, 22.0))
                                    .corners(4.0),
                                color,
                            );
                        }
                    }
                });
            });
    });
}

fn inside_border(ui: &mut Ui, canvas: &mut CanvasScope, k: Kit) {
    canvas.at(ui, Vec2::splat(30.0), |ui| {
        Panel::zstack()
            .size(140.0)
            .chrome(
                Chrome::rounded(k.t.ground, 40.0).with_border(Border::new(k.swatch.violet, 6.0)),
            )
            .clip(ClipMode::Rounded)
            .show(ui, spiller_of(k.swatch.lime))
    });
}

fn spiller_of(color: RgbaF32) -> impl FnOnce(&mut Ui) {
    move |ui| {
        Block::new()
            .size(SizeSpec::FILL)
            .margin((-SPILL, -SPILL, -SPILL, -SPILL))
            .chrome(Chrome::new(color))
            .show(ui);
    }
}
