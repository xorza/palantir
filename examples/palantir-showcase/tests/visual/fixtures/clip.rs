//! Every draw kind at a rect clip's edge: flush inside it, which no scissor need cut, and across
//! it, which the clip cuts.

use palantir::glam::{UVec2, Vec2};
use palantir::{
    Block, Canvas, Chrome, ClipMode, Configure, Corners, CubicBezier, Fit, IconPaint, Image,
    ImagePaint, Mesh, Paint, PaintAnimation, PaintRepeat, Rect, RgbaF32, Shadow, Shape, SrgbaU8,
    Stroke, Text,
};

use crate::fixtures::{self, icon};
use crate::golden_name::GoldenName;
use crate::visual_rig::VisualRig;

const FILL: RgbaF32 = RgbaF32::srgb(0.42, 0.55, 0.78);
const INK: RgbaF32 = RgbaF32::srgb(0.95, 0.65, 0.25);

/// 240 × 180 with, under a rect clip of (20, 20, 200 × 140), each kind flush inside the clip's left
/// edge and across its right: a rect, a text run, an image and an icon; a curve across the left
/// edge and one inside; a shadowed block across the bottom; a mesh across the left; a rect turned
/// 30° across the top.
fn draws_at_a_clip_edge() -> Image {
    let mut rig = VisualRig::new(UVec2::new(240, 180));
    let image = Image::from_srgba8(
        UVec2::new(2, 1),
        [[230, 60, 60, 255], [60, 120, 230, 255]].concat(),
    )
    .unwrap();
    let handle = rig.host.assets().load_image(&image).unwrap();
    let mut mesh = Mesh::new();
    let a = mesh.add_vertex(Vec2::new(-20.0, 110.0), RgbaF32::srgb(1.0, 0.3, 0.3));
    let b = mesh.add_vertex(Vec2::new(30.0, 125.0), RgbaF32::srgb(0.3, 1.0, 0.4));
    let c = mesh.add_vertex(Vec2::new(-20.0, 140.0), RgbaF32::srgb(0.3, 0.5, 1.0));
    mesh.add_triangle(a, b, c);
    rig.frame(|ui| {
        let icons = ui.assets().load_icons(icon::atlas());
        let solid = IconPaint::new(icons.by_name("solid").expect("fixture icon")).fit(Fit::Fill);
        let picture = ImagePaint::new(handle.clone()).fit(Fit::Fill);
        fixtures::canvas(ui, |ui, canvas| {
            canvas.at(ui, (20.0, 20.0), |ui| {
                Canvas::new()
                    .id_salt("clip")
                    .size((200.0, 140.0))
                    .clip(ClipMode::Rect)
                    .show(ui, |ui, canvas| {
                        fixtures::cell(ui, canvas, Rect::new(0.0, 0.0, 40.0, 14.0), FILL);
                        fixtures::cell(ui, canvas, Rect::new(180.0, 0.0, 40.0, 14.0), FILL);
                        canvas.at(ui, (0.0, 18.0), |ui| {
                            Text::new("Edge").id_salt("text-in").show(ui)
                        });
                        canvas.at(ui, (150.0, 18.0), |ui| {
                            Text::new("Across the edge").id_salt("text-across").show(ui)
                        });
                        fixtures::cell(
                            ui,
                            canvas,
                            Rect::new(0.0, 42.0, 40.0, 20.0),
                            picture.clone(),
                        );
                        fixtures::cell(ui, canvas, Rect::new(180.0, 42.0, 40.0, 20.0), picture);
                        fixtures::cell(ui, canvas, Rect::new(0.0, 66.0, 20.0, 20.0), solid);
                        fixtures::cell(ui, canvas, Rect::new(190.0, 66.0, 20.0, 20.0), solid);
                        for (from, to) in [(-20.0, 40.0), (60.0, 100.0)] {
                            ui.add_shape(
                                Shape::cubic_bezier(CubicBezier {
                                    p0: Vec2::new(from, 96.0),
                                    p1: Vec2::new(from + 15.0, 86.0),
                                    p2: Vec2::new(to - 15.0, 106.0),
                                    p3: Vec2::new(to, 96.0),
                                }),
                                Stroke::new(INK, 3.0),
                            );
                        }
                        canvas.at(ui, (60.0, 118.0), |ui| {
                            Block::new()
                                .id_salt("shadowed")
                                .size((60.0, 40.0))
                                .chrome(Chrome {
                                    corners: Corners::all(6.0),
                                    paint: Paint {
                                        shadow: Shadow::drop(
                                            RgbaF32::BLACK,
                                            Vec2::new(0.0, 2.0),
                                            4.0,
                                        ),
                                        ..Paint::from(FILL)
                                    },
                                })
                                .show(ui)
                        });
                        ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE);
                        if let Some(shape) =
                            ui.add_shape(Shape::rect().at(Rect::new(110.0, -8.0, 40.0, 20.0)), INK)
                        {
                            shape.animate(
                                PaintAnimation::turn(1.0 / 12.0, 1.0 / 12.0)
                                    .with_repeat(PaintRepeat::Held),
                            );
                        }
                    })
            });
        });
    })
    .image
}

/// A cut draw paints to the clip's edge.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn every_draw_kind_at_a_clip_edge_matches_golden() {
    GoldenName::ClipEdgeDraws.assert_matches(&draws_at_a_clip_edge());
}

/// Every pixel outside (20, 20)..(220, 160) keeps the background, and the clip's last column holds
/// the rect that crosses it.
#[test]
fn no_draw_kind_passes_a_rect_clip() {
    let image = draws_at_a_clip_edge();
    let background = SrgbaU8::rgb(20, 20, 26);
    for y in 0..180 {
        for x in 0..240 {
            if !((20..220).contains(&x) && (20..160).contains(&y)) {
                let got = image.texel(UVec2::new(x, y));
                fixtures::assert_px(got, background, format_args!("({x}, {y})"));
            }
        }
    }
    let fill = FILL.to_srgba8();
    fixtures::assert_px(image.texel(UVec2::new(219, 27)), fill, "the cut rect");
}
