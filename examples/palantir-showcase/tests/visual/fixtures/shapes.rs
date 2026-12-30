//! Shapes added straight to a node: rects, lines, polylines, curves,
//! arcs and triangles, and the order they paint in.

use std::time::Duration;

use palantir::glam::{UVec2, Vec2};
use palantir::internals::{HiddenFragments, Ui, main_pass_counts};
use palantir::{
    Block, Border, Chrome, ClipMode, ColorRamp, Configure, Corners, CubicBezier, Gradient, Image,
    LineCap, LineJoin, Paint, PaintAnimation, Panel, QuadraticBezier, Rect, RgbaF32, Shape,
    SizeSpec, Sizing, Stroke,
};

use crate::fixtures;
use crate::golden_name::GoldenName;
use crate::goldens;
use crate::visual_rig::VisualRig;

/// Pin the slot mechanism: three sub-rect shapes interleaved with two child Frames, each overlapping the children that paint under it, so pixels tell "right slot" from "all collapsed to slot 0".
///
/// Layout (220×60 hstack): red 0..30 (slot 0, under cyan child 0..60); green 30..90 (slot 1); yellow child 60..120; blue 90..150 (slot 2).
///
/// Expected: cyan(0..30), green(30..60), yellow(60..90), blue(90..150). Collapsed: cyan(0..60), yellow(60..120), blue(120..150).
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn interleaved_shapes_paint_in_record_order() {
    GoldenName::InterleavedShapesPaintOrder.assert_scene(UVec2::new(220, 60), |ui| {
        Panel::hstack()
            .auto_id()
            .size(SizeSpec::FILL)
            .padding(0.0)
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 30.0, 60.0)),
                    RgbaF32::srgb(1.0, 0.0, 0.0),
                );
                Block::new()
                    .id_salt("cyan")
                    .chrome(Chrome::new(RgbaF32::srgb(0.0, 1.0, 1.0)))
                    .size((60.0, Sizing::FILL))
                    .show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(30.0, 0.0, 60.0, 60.0)),
                    RgbaF32::srgb(0.0, 1.0, 0.0),
                );
                Block::new()
                    .id_salt("yellow")
                    .chrome(Chrome::new(RgbaF32::srgb(1.0, 1.0, 0.0)))
                    .size((60.0, Sizing::FILL))
                    .show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(90.0, 0.0, 60.0, 60.0)),
                    RgbaF32::srgb(0.2, 0.4, 1.0),
                );
            });
    });
}

/// Pin: `Shape::line` paints a fringe-AA stroke; a non-AA path stair-steps a diagonal and fails the channel tolerance.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn line_diagonal_aa_matches_golden() {
    GoldenName::LineDiagonalAa.assert_scene(UVec2::new(160, 120), |ui| {
        fixtures::canvas(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(
                Shape::line(Vec2::new(10.0, 10.0), Vec2::new(150.0, 110.0)),
                Stroke::new(RgbaF32::srgb(0.2, 0.9, 1.0), 4.0),
            );
            // Sub-pixel hairlines must appear dim, not vanish. On a pixel boundary (y = 80) a 0.4 px line splits 0.2 + 0.2 over two rows; through a center (y = 40.5) it lands 0.4 on one. Equal energy, so brightness does not pulse.
            for y in [80.0, 40.5] {
                ui.add_shape(
                    Shape::line(Vec2::new(10.0, y), Vec2::new(150.0, y)),
                    Stroke::new(RgbaF32::srgb(1.0, 1.0, 1.0), 0.4),
                );
            }
        });
    });
}

/// Pin: `Shape::polyline` with `point_colors` paints a gradient by vertex interpolation; a stride-1 cross-section would collapse to single-color strips.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn polyline_gradient_matches_golden() {
    GoldenName::PolylineGradient.assert_scene(UVec2::new(160, 140), |ui| {
        fixtures::canvas(ui, |canvas| {
            let points = [
                Vec2::new(10.0, 10.0),
                Vec2::new(50.0, 130.0),
                Vec2::new(90.0, 20.0),
                Vec2::new(150.0, 130.0),
            ];
            let cols = [
                RgbaF32::srgb(1.0, 0.2, 0.2),
                RgbaF32::srgb(1.0, 0.85, 0.2),
                RgbaF32::srgb(0.2, 1.0, 0.4),
                RgbaF32::srgb(0.2, 0.6, 1.0),
            ];
            canvas.ui().add_shape(
                Shape::polyline(&points).point_colors(&cols),
                Stroke::new(RgbaF32::WHITE, 5.0),
            );
        });
    });
}

/// Pin: sharp Miter joins downgrade to a bevel instead of an unbounded spike. A join regression shows as missing pixels in the sharp stroke only.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn polyline_bevel_join_matches_golden() {
    GoldenName::PolylineBevelJoin.assert_scene(UVec2::new(180, 140), |ui| {
        fixtures::canvas(ui, |canvas| {
            let cyan = RgbaF32::srgb(0.2, 0.9, 1.0);
            let shallow = [
                Vec2::new(15.0, 30.0),
                Vec2::new(60.0, 60.0),
                Vec2::new(105.0, 30.0),
            ];
            let ui = canvas.ui();
            ui.add_shape(Shape::polyline(&shallow), Stroke::new(cyan, 5.0));
            let sharp = [
                Vec2::new(15.0, 100.0),
                Vec2::new(80.0, 115.0),
                Vec2::new(20.0, 130.0),
            ];
            ui.add_shape(Shape::polyline(&sharp), Stroke::new(cyan, 5.0));
        });
    });
}

/// Pin: `LineCap::Round` paints a half-disc fan at each endpoint, beside Butt and Square.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn polyline_round_caps_match_golden() {
    GoldenName::PolylineRoundCaps.assert_scene(UVec2::new(180, 140), |ui| {
        fixtures::canvas(ui, |canvas| {
            for (y, cap, color) in [
                (30.0_f32, LineCap::Butt, RgbaF32::srgb(1.0, 0.4, 0.4)),
                (70.0, LineCap::Square, RgbaF32::srgb(0.4, 1.0, 0.4)),
                (110.0, LineCap::Round, RgbaF32::srgb(0.4, 0.6, 1.0)),
            ] {
                canvas.ui().add_shape(
                    Shape::line(Vec2::new(40.0, y), Vec2::new(140.0, y)),
                    Stroke::new(color, 10.0).with_cap(cap),
                );
            }
        });
    });
}

/// Pin: `LineJoin::Round` paints a circular arc at interior joins; Miter / Bevel / Round must differ visibly.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn polyline_round_join_matches_golden() {
    GoldenName::PolylineRoundJoin.assert_scene(UVec2::new(180, 200), |ui| {
        fixtures::canvas(ui, |canvas| {
            let cyan = RgbaF32::srgb(0.2, 0.9, 1.0);
            for (y, join) in [
                (30.0_f32, LineJoin::Miter),
                (90.0, LineJoin::Bevel),
                (150.0, LineJoin::Round),
            ] {
                let points = [
                    Vec2::new(20.0, y + 40.0),
                    Vec2::new(90.0, y),
                    Vec2::new(160.0, y + 40.0),
                ];
                canvas.ui().add_shape(
                    Shape::polyline(&points),
                    Stroke::new(cyan, 8.0).with_join(join),
                );
            }
        });
    });
}

/// A translucent polyline a join kind, each a rise to an apex and a fall from it.
fn translucent_joins() -> Image {
    VisualRig::new(UVec2::new(180, 160))
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                for (i, join) in [LineJoin::Miter, LineJoin::Bevel, LineJoin::Round]
                    .iter()
                    .enumerate()
                {
                    let y = 40.0 + i as f32 * 45.0;
                    let points = [
                        Vec2::new(20.0, y),
                        Vec2::new(90.0, y - 25.0),
                        Vec2::new(160.0, y),
                    ];
                    canvas.ui().add_shape(
                        Shape::polyline(&points),
                        Stroke::new(RgbaF32::srgba(0.0, 1.0, 0.0, 0.5), 14.0).with_join(*join),
                    );
                }
            });
        })
        .image
}

/// Translucent polyline joints must not double-blend: a point 4 px below each apex lies in the
/// concave overlap and equals a straight-run pixel. Blending α 0.5 twice would raise green by
/// about 35 sRGB steps.
#[test]
fn polyline_translucent_joins_have_uniform_coverage() {
    let image = translucent_joins();
    for i in 0..3u32 {
        let y = 40 + i * 45;
        let joint = image.texel(UVec2::new(90, y - 21));
        let straight = image.texel(UVec2::new(55, y - 12));
        assert_eq!(
            joint, straight,
            "row {i}: the joint interior differs from a straight one — \
             adjacent segments double-blended their concave overlap",
        );
    }
}

/// Pin: each join kind's silhouette under a translucent stroke.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn polyline_translucent_joins_match_golden() {
    GoldenName::PolylineTranslucentJoins.assert_matches(&translucent_joins());
}

/// Pin: a translucent polyline blends correctly through `PREMULTIPLIED_ALPHA_BLENDING`. Green α=0.5 over magenta gives linear `(0.5, 0.5, 0.5)`, sRGB 188 gray; a straight-alpha source tints green (>220).
#[test]
fn polyline_translucent_premultiplies_in_stroke_shader() {
    let image = VisualRig::new(UVec2::new(120, 120))
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                let ui = canvas.ui();
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 120.0, 120.0)),
                    RgbaF32::srgb(1.0, 0.0, 1.0),
                );
                let points = [Vec2::new(10.0, 60.0), Vec2::new(110.0, 60.0)];
                ui.add_shape(
                    Shape::polyline(&points),
                    Stroke::new(RgbaF32::srgba(0.0, 1.0, 0.0, 0.5), 24.0),
                );
            });
        })
        .image;
    let gray = RgbaF32::new(0.5, 0.5, 0.5, 1.0).to_srgba8();
    fixtures::assert_px(
        image.texel(UVec2::new(60, 60)),
        gray,
        "the stroke's center blends to gray; green means the stroke shader skipped premultiplying",
    );
}

/// Pin the curve pipeline: `Shape::cubic_bezier` lowers to `ShapeRecord::Stroke` and draws per scissor group. Three identical cubics with Butt / Square / Round caps differ only at the endpoints; a fourth quadratic pins quadratic→cubic promotion.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn curve_caps_match_golden() {
    GoldenName::CurveCaps.assert_scene(UVec2::new(220, 240), |ui| {
        fixtures::canvas(ui, |canvas| {
            let ui = canvas.ui();
            for (i, (cap, color)) in [
                (LineCap::Butt, RgbaF32::srgb(1.0, 0.4, 0.4)),
                (LineCap::Square, RgbaF32::srgb(0.4, 1.0, 0.4)),
                (LineCap::Round, RgbaF32::srgb(0.4, 0.6, 1.0)),
            ]
            .iter()
            .enumerate()
            {
                let dy = 20.0 + i as f32 * 55.0;
                ui.add_shape(
                    Shape::cubic_bezier(CubicBezier {
                        p0: Vec2::new(30.0, dy + 40.0),
                        p1: Vec2::new(60.0, dy - 10.0),
                        p2: Vec2::new(140.0, dy - 10.0),
                        p3: Vec2::new(170.0, dy + 40.0),
                    }),
                    Stroke::new(*color, 8.0).with_cap(*cap),
                );
            }
            ui.add_shape(
                Shape::quadratic_bezier(QuadraticBezier {
                    p0: Vec2::new(30.0, 215.0),
                    p1: Vec2::new(100.0, 170.0),
                    p2: Vec2::new(170.0, 215.0),
                }),
                Stroke::new(RgbaF32::srgb(1.0, 0.85, 0.2), 4.0).with_cap(LineCap::Round),
            );
        });
    });
}

/// Pin the triangle forms: sharp vs rounded corners, solid vs fill+inner-stroke vs stroke-only, and both windings (bottom-right is CW).
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn triangle_matches_golden() {
    GoldenName::Triangle.assert_scene(UVec2::new(240, 240), |ui| {
        fixtures::canvas(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(
                Shape::triangle(
                    Vec2::new(20.0, 100.0),
                    Vec2::new(65.0, 15.0),
                    Vec2::new(110.0, 100.0),
                ),
                RgbaF32::srgb(1.0, 0.4, 0.4),
            );
            ui.add_shape(
                Shape::triangle(
                    Vec2::new(130.0, 100.0),
                    Vec2::new(175.0, 15.0),
                    Vec2::new(220.0, 100.0),
                )
                .radius(12.0_f32),
                RgbaF32::srgb(0.4, 1.0, 0.5),
            );
            ui.add_shape(
                Shape::triangle(
                    Vec2::new(20.0, 220.0),
                    Vec2::new(65.0, 135.0),
                    Vec2::new(110.0, 220.0),
                )
                .radius(8.0_f32),
                Paint::from(RgbaF32::srgb(0.2, 0.5, 1.0))
                    .with_border(Border::new(RgbaF32::WHITE, 3.0)),
            );
            ui.add_shape(
                Shape::triangle(
                    Vec2::new(220.0, 220.0),
                    Vec2::new(175.0, 135.0),
                    Vec2::new(130.0, 220.0),
                )
                .radius(6.0_f32),
                Paint::from(RgbaF32::TRANSPARENT)
                    .with_border(Border::new(RgbaF32::srgb(1.0, 0.85, 0.2), 3.0)),
            );
        });
    });
}

/// Pin: `Shape::arc` on the curve pipeline. A full ±2π circle closes seamlessly under Butt caps; a 3/4-sweep gradient arc fades and ends in a round head cap.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn arc_shapes_match_golden() {
    use std::f32::consts::{FRAC_PI_2, PI};
    GoldenName::ArcShapes.assert_scene(UVec2::new(180, 140), |ui| {
        fixtures::canvas(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(
                Shape::circle().at(Rect::new(15.0, 40.0, 60.0, 60.0)),
                Stroke::new(RgbaF32::srgb(0.2, 0.9, 1.0), 4.0),
            );
            let comet = ColorRamp::from([
                RgbaF32::srgb(1.0, 0.85, 0.2).with_alpha(0.0),
                RgbaF32::srgb(1.0, 0.85, 0.2),
            ]);
            ui.add_shape(
                Shape::arc(-FRAC_PI_2, 1.5 * PI).at(Rect::new(100.0, 40.0, 60.0, 60.0)),
                Stroke::new(RgbaF32::WHITE, 8.0)
                    .with_ramp(comet)
                    .with_cap(LineCap::Round),
            );
        });
    });
}

/// A rect off the pixel grid covers, per side, the pixel its edge crosses, even where that pixel's center is outside. With snap off, (40.75, 20.75)..(100.25, 60.25) covers column 40 and row 20 by 0.25 and column 100 and row 60 likewise; pixels just inside are full. Black over white leaves `1 − coverage`.
#[test]
fn an_unsnapped_rect_covers_the_pixels_across_each_edge() {
    let mut h = VisualRig::unsnapped(UVec2::new(140, 80));
    let image = h
        .clear(RgbaF32::WHITE)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                canvas.ui().add_shape(
                    Shape::rect().at(Rect::new(40.75, 20.75, 59.5, 39.5)),
                    RgbaF32::BLACK,
                );
            });
        })
        .image;
    let encode = |coverage: f32| {
        RgbaF32::new(1.0 - coverage, 1.0 - coverage, 1.0 - coverage, 1.0)
            .to_srgba8()
            .r
    };
    for (x, y, coverage) in [
        (39, 40, 0.0),
        (40, 40, 0.25),
        (41, 40, 1.0),
        (99, 40, 1.0),
        (100, 40, 0.25),
        (101, 40, 0.0),
        (70, 19, 0.0),
        (70, 20, 0.25),
        (70, 21, 1.0),
        (70, 59, 1.0),
        (70, 60, 0.25),
        (70, 61, 0.0),
    ] {
        let got = image.texel(UVec2::new(x, y)).r;
        let want = encode(coverage);
        assert!(
            got.abs_diff(want) <= 1,
            "({x}, {y}) is covered {coverage}: got {got}, want {want}",
        );
    }
}

/// Boxes with a radius past half a side, whose arc ends at a neighbor too sharp to be as deep as
/// their border: a half disk, a leaf, a tab's end, a half disk as wide as its corners, a
/// quarter beside corners of 6, 0 and 2, and a leaf wider than its arcs, whose sharp corners lie
/// inside both only under a thick border.
fn past_half() -> [(Vec2, Corners); 6] {
    [
        (Vec2::new(56.0, 28.0), Corners::top(28.0)),
        (Vec2::new(56.0, 56.0), Corners::new(56.0, 0.0, 56.0, 0.0)),
        (Vec2::new(6.0, 24.0), Corners::left(6.0)),
        (Vec2::new(40.0, 20.0), Corners::top(20.0)),
        (Vec2::new(56.0, 40.0), Corners::new(38.0, 6.0, 0.0, 2.0)),
        (Vec2::new(56.0, 40.0), Corners::new(40.0, 0.0, 40.0, 0.0)),
    ]
}

/// The cases of [`a_template_matches_the_one_quad_form`], one to a cell, all off the pixel grid
/// and translucent, so a pixel shaded twice or missed moves its value.
fn template_sweep(ui: &mut Ui) {
    const CELL: f32 = 72.0;
    const COLS: usize = 8;
    let fill = RgbaF32::srgba(0.2, 0.55, 0.9, 0.7);
    let border =
        |w: f32| Paint::from(fill).with_border(Border::new(RgbaF32::srgba(1.0, 0.6, 0.1, 0.8), w));
    let turn = PaintAnimation::turn(0.07, 0.07).with_period(Duration::from_secs(1));
    let cell = |i: usize, w: f32, h: f32| {
        let x = (i % COLS) as f32 * CELL + 6.3;
        let y = (i / COLS) as f32 * CELL + 6.6;
        Rect::new(x, y, w, h)
    };
    fixtures::canvas(ui, |canvas| {
        let mut i = 0;
        let mut next = || {
            i += 1;
            i - 1
        };
        let ui = canvas.ui();
        for (corners, w) in [
            (Corners::all(0.0), 0.0),
            (Corners::all(9.5), 0.0),
            (Corners::all(9.5), 2.5),
            (Corners::all(3.0), 6.0),
            (Corners::new(0.0, 14.0, 4.0, 22.0), 1.5),
            (Corners::all(0.0), 30.0),
            (Corners::all(28.0), 0.0),
            (Corners::all(28.0), 3.0),
        ] {
            ui.add_shape(
                Shape::rect().at(cell(next(), 56.0, 56.0)).corners(corners),
                border(w),
            );
        }
        for (size, corners) in past_half() {
            for border_w in [0.0, 1.5] {
                ui.add_shape(
                    Shape::rect()
                        .at(cell(next(), size.x, size.y))
                        .corners(corners),
                    border(border_w),
                );
            }
        }
        for (h, corners) in [(0.6, 0.0), (1.5, 0.0), (3.2, 1.0), (9.0, 4.5)] {
            ui.add_shape(
                Shape::rect().at(cell(next(), 58.0, h)).corners(corners),
                border(0.0),
            );
        }
        ui.add_shape(
            Shape::rect().at(cell(next(), 60.0, 24.0)).corners(12.0),
            border(2.0),
        );
        ui.add_shape(
            Shape::rect().at(cell(next(), 2.4, 50.0)).corners(1.2),
            border(0.0),
        );
        for d in [3.0, 9.0, 31.0, 57.0] {
            ui.add_shape(
                Shape::circle().at(cell(next(), d, d)),
                border(if d > 20.0 { 2.0 } else { 0.0 }),
            );
        }
        let triangle = |i: usize| {
            let c = cell(i, 0.0, 0.0).min;
            (
                c + Vec2::new(4.0, 52.0),
                c + Vec2::new(30.0, 3.0),
                c + Vec2::new(57.0, 44.0),
            )
        };
        for (r, w) in [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 2.5),
            (1.0, 9.0),
            (40.0, 0.0),
            (40.0, 2.5),
        ] {
            let (a, b, c) = triangle(next());
            ui.add_shape(Shape::triangle(a, b, c).radius(r), border(w));
        }
        let (a, b, c) = triangle(next());
        ui.add_shape(Shape::triangle(c, b, a).radius(3.0_f32), border(1.0));
        let at = cell(next(), 4.0, 4.0).min;
        ui.add_shape(
            Shape::triangle(at, at + Vec2::new(60.0, 2.0), at + Vec2::new(1.0, 8.0)),
            border(0.0),
        );
        ui.add_shape(
            Shape::rect().at(cell(next(), 56.0, 40.0)).corners(10.0),
            Gradient::linear(
                0.6,
                [
                    RgbaF32::srgba(1.0, 0.3, 0.2, 0.9),
                    RgbaF32::srgba(0.1, 0.8, 0.4, 0.5),
                ],
            ),
        );
        ui.add_shape(
            Shape::circle().at(cell(next(), 50.0, 50.0)),
            Gradient::centered_radial([
                RgbaF32::srgba(1.0, 1.0, 1.0, 0.9),
                RgbaF32::srgba(0.2, 0.3, 1.0, 0.4),
            ]),
        );
        if let Some(shape) = ui.add_shape(
            Shape::rect().at(cell(next(), 44.0, 30.0)).corners(8.0),
            border(2.0),
        ) {
            shape.animate(turn);
        }
        let (a, b, c) = triangle(next());
        if let Some(shape) = ui.add_shape(Shape::triangle(a, b, c).radius(4.0_f32), border(1.5)) {
            shape.animate(turn);
        }
    });
}

/// Every box, circle and triangle drawn as its template equals the one quad that measures its
/// distance at each pixel, to three 8-bit levels per channel. The two differ by the rounding of an
/// f32 varying across a triangle, about 0.002 px of distance on a 28 px arc, which the sRGB curve
/// near black (12.92 levels a linear level) turns into two levels at a faint edge; a turned
/// shape's rotation rounds once more, so the turned rounded rect reads three at one pixel near
/// black. A pixel shaded by two triangles, or by none, would move its translucent value by tens of
/// levels, so the tolerance also proves the regions tile the shape.
#[test]
fn a_template_matches_the_one_quad_form() {
    let size = UVec2::new(8 * 72, 6 * 72);
    let mut template = VisualRig::unsnapped(size);
    let mut one_quad = VisualRig::unsnapped(size);
    one_quad.host.disable_shape_template();
    let [template, one_quad] = [&mut template, &mut one_quad].map(|rig| {
        rig.clear(RgbaF32::srgb(0.1, 0.1, 0.12))
            .frame(template_sweep)
            .image
    });
    goldens::assert_within("template_against_one_quad", &template, &one_quad, 3);
}

/// Opaque boxes over and under each other and a translucent one, rounded, bordered, turned and off
/// the pixel grid, two of them under a rounded clip that cuts one, give the same pixels with their
/// cores drawn apart as drawn whole, bit for bit: a core's coverage is 1, so blending it adds
/// nothing.
#[test]
fn a_core_drawn_apart_gives_the_same_pixels() {
    let solid = |r: f32, g: f32, b: f32| Paint::from(RgbaF32::srgb(r, g, b));
    let edge = Border::new(RgbaF32::srgba(1.0, 0.6, 0.1, 0.5), 3.0);
    let add = |ui: &mut Ui, [x, y, w, h]: [f32; 4], corners: f32, paint: Paint| {
        let rect = Shape::rect().at(Rect::new(x, y, w, h)).corners(corners);
        ui.add_shape(rect, paint);
    };
    let scene = |ui: &mut Ui| {
        fixtures::canvas(ui, |canvas| {
            let glass = Paint::from(RgbaF32::srgba(0.1, 0.9, 0.4, 0.5));
            let bordered = solid(0.7, 0.2, 0.3).with_border(edge);
            let ui = canvas.ui();
            add(ui, [10.3, 10.6, 900.0, 900.0], 24.0, solid(0.2, 0.3, 0.5));
            add(ui, [40.5, 30.2, 600.0, 300.0], 12.0, bordered);
            add(ui, [60.0, 50.0, 300.0, 700.0], 0.0, glass);
            add(ui, [90.7, 400.1, 700.0, 250.0], 20.0, solid(0.9, 0.9, 0.8));
            add(ui, [30.0, 800.0, 5.0, 5.0], 2.5, solid(1.0, 1.0, 1.0));
            ui.add_shape(
                Shape::rect()
                    .at(Rect::new(420.0, 520.0, 400.0, 300.0))
                    .corners(9.0),
                solid(0.3, 0.7, 0.7).with_border(edge),
            )
            .expect("the box paints")
            .animate(PaintAnimation::turn(0.07, 0.07).with_period(Duration::from_secs(1)));
        });
    };
    let clipped = |ui: &mut Ui| {
        Panel::zstack()
            .auto_id()
            .size(SizeSpec::FILL)
            .padding(0.0)
            .chrome(Chrome::rounded(RgbaF32::srgba(0.4, 0.4, 0.1, 0.5), 40.0))
            .clip(ClipMode::Rounded)
            .show(ui, |ui| {
                add(ui, [0.0, 0.0, 600.0, 600.0], 0.0, solid(0.2, 0.3, 0.5));
                add(ui, [650.4, 500.2, 300.0, 300.0], 8.0, solid(0.9, 0.9, 0.8));
            });
    };
    // `draws` are the main pass's, whole then apart.
    let assert_same = |label: &str, scene: &dyn Fn(&mut Ui), draws: [u32; 2]| {
        let [whole, apart] = [HiddenFragments::Shaded, HiddenFragments::Dropped].map(|hidden| {
            let mut rig = VisualRig::unsnapped(UVec2::splat(1000));
            rig.host.hide_fragments_as(hidden);
            let image = rig.clear(RgbaF32::srgb(0.1, 0.1, 0.12)).frame(scene).image;
            (image, main_pass_counts(rig.host.window()).draws)
        });
        assert_eq!([whole.1, apart.1], draws, "{label}");
        assert!(
            whole.0.as_srgba8() == apart.0.as_srgba8(),
            "{label}: the pixels moved"
        );
    };
    // One run of six boxes, against a core and a rim for each of the four large opaque ones, the
    // translucent one and the small one.
    assert_same("open", &scene, [1, 10]);
    // One run of the chrome and both boxes, against the run of the chrome and the box the clip
    // cuts, then a core and a rim.
    assert_same("under a rounded clip", &clipped, [1, 3]);
}

/// Under a thick border the arc of a box with a radius past half a side meets its neighbor's edge
/// deep in the shape. The template splits the two along a line where the points as near to the arc
/// as to the edge lie on a parabola, so the pixels between them beside the border's inner tip and
/// the sharp corner take the arc's distance: 8 of them on one GPU, over 20 of the shapes. A border
/// as wide as the shape is deep, 12 and 20 on most, leaves no fill inside.
#[test]
fn a_template_holds_a_thick_border_beside_an_arc_past_half_a_side() {
    let size = UVec2::new(6 * 72, 5 * 72);
    let mut template = VisualRig::unsnapped(size);
    let mut one_quad = VisualRig::unsnapped(size);
    one_quad.host.disable_shape_template();
    let [template, one_quad] = [&mut template, &mut one_quad].map(|rig| {
        rig.clear(RgbaF32::srgb(0.1, 0.1, 0.12))
            .frame(|ui| {
                fixtures::canvas(ui, |canvas| {
                    for (row, border_w) in [5.0_f32, 8.0, 12.0, 14.0, 20.0].into_iter().enumerate()
                    {
                        for (col, (size, corners)) in past_half().into_iter().enumerate() {
                            let min = Vec2::new(col as f32, row as f32) * 72.0 + 6.3;
                            canvas.ui().add_shape(
                                Shape::rect()
                                    .at(Rect::from_min_max(min, min + size))
                                    .corners(corners),
                                Paint::from(RgbaF32::srgba(0.2, 0.55, 0.9, 0.7)).with_border(
                                    Border::new(RgbaF32::srgba(1.0, 0.6, 0.1, 0.8), border_w),
                                ),
                            );
                        }
                    }
                });
            })
            .image
    });
    let apart = template
        .as_srgba8()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(one_quad.as_srgba8().as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 3))
        .map(|(i, _)| (i as u32 % size.x, i as u32 / size.x))
        .collect::<Vec<_>>();
    assert!(apart.len() <= 12, "{} apart: {apart:?}", apart.len());
}

/// A triangle whose radius reaches its inradius is its incircle: the 30-40-50 one's, 10 about
/// (10, 10), at a radius of 10 and past it, which paints the pixel at its center and none at
/// (22, 5), which the sharp triangle holds.
#[test]
fn a_triangle_rounded_past_its_inradius_paints_its_incircle() {
    for radius in [10.0, 25.0] {
        let mut rig = VisualRig::new(UVec2::new(40, 40));
        let image = rig
            .clear(RgbaF32::BLACK)
            .frame(|ui| {
                fixtures::canvas(ui, |canvas| {
                    let (b, c) = (Vec2::new(30.0, 0.0), Vec2::new(0.0, 40.0));
                    canvas.ui().add_shape(
                        Shape::triangle(Vec2::ZERO, b, c).radius(radius),
                        RgbaF32::WHITE,
                    );
                });
            })
            .image;
        let at = |x, y| image.texel(UVec2::new(x, y)).r;
        assert_eq!((at(10, 10), at(22, 5)), (255, 0), "radius {radius}");
    }
}

/// A border of 20 in white at alpha 0.25 over black, on a box of 80 x 56 with arcs of 56 at two
/// corners across from each other: near a sharp corner, where both arcs run past its edges, pixel
/// (70, 7) takes the border once and reads 0.25.
#[test]
fn a_thick_border_between_two_arcs_paints_a_sharp_corner_once() {
    let mut rig = VisualRig::new(UVec2::new(80, 56));
    let image = rig
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                canvas.ui().add_shape(
                    Shape::rect()
                        .at(Rect::new(0.0, 0.0, 80.0, 56.0))
                        .corners(Corners::new(56.0, 0.0, 56.0, 0.0)),
                    Paint::from(RgbaF32::TRANSPARENT)
                        .with_border(Border::new(RgbaF32::new(1.0, 1.0, 1.0, 0.25), 20.0)),
                );
            });
        })
        .image;
    let got = image.texel(UVec2::new(70, 7)).r;
    let want = RgbaF32::new(0.25, 0.25, 0.25, 1.0).to_srgba8().r;
    assert!(got.abs_diff(want) <= 1, "got {got}, want {want}");
}

/// The fill and the border of a half disk of 40 x 20 count once each along its flat side, which
/// the arcs reach at both ends: pixel (20, 19) of a white fill at alpha 0.5 over black reads
/// 0.5, and under a border of 12, deeper than the shape's 10, the border's own 0.25.
#[test]
fn a_half_disk_paints_its_flat_side_once() {
    let white = |a: f32| RgbaF32::new(1.0, 1.0, 1.0, a);
    for (paint, want) in [
        (Paint::from(white(0.5)), 0.5),
        (
            Paint::from(RgbaF32::TRANSPARENT).with_border(Border::new(white(0.25), 12.0)),
            0.25,
        ),
    ] {
        let mut rig = VisualRig::new(UVec2::new(40, 20));
        let image = rig
            .clear(RgbaF32::BLACK)
            .frame(|ui| {
                fixtures::canvas(ui, |canvas| {
                    canvas.ui().add_shape(
                        Shape::rect()
                            .at(Rect::new(0.0, 0.0, 40.0, 20.0))
                            .corners(Corners::top(20.0)),
                        paint.clone(),
                    );
                });
            })
            .image;
        let got = image.texel(UVec2::new(20, 19)).r;
        let want = RgbaF32::new(want, want, want, 1.0).to_srgba8().r;
        assert!(got.abs_diff(want) <= 1, "got {got}, want {want}");
    }
}
