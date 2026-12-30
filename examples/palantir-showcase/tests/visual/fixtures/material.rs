//! Materials over the pixels painted before them.

use palantir::glam::{UVec2, Vec2};
use palantir::internals::Ui;
use palantir::{
    Border, Canvas, ColorScheme, Configure, Lens, Material, Paint, PaintAnimation, PaintRepeat,
    Panel, PopupTrigger, Rect, RgbaF32, Shape, SizeSpec, Text, WidgetId,
};
use palantir_showcase::internals::{self, PageScene};
use palantir_showcase2::Page;
use palantir_showcase2::internals::{self as tour, PageScene as TourScene};

use crate::golden_name::GoldenName;
use crate::visual_rig::FIXTURE_PALETTE;

/// Stripes of three colors and widths, and two lines of text over them, filling `size`.
fn backdrop_scene(ui: &mut Ui, size: UVec2) {
    for i in 0..size.x / 6 {
        let color = match i % 3 {
            0 => RgbaF32::WHITE,
            1 => RgbaF32::srgb(1.0, 0.3, 0.1),
            _ => RgbaF32::srgb(0.1, 0.4, 1.0),
        };
        let width = 1.0 + (i % 3) as f32;
        ui.add_shape(
            Shape::rect().at(Rect::new(i as f32 * 6.0, 0.0, width, size.y as f32)),
            color,
        );
    }
    Text::new("Materials blur what lies under them")
        .id(WidgetId::from_hash("backdrop-text"))
        .show(ui);
}

/// Pin: materials over stripes and text, left to right: a plain blur, a frosted material under a
/// translucent fill (saturated and grained), a rounded material with a border, a material over a
/// material, and a material cut by the surface's edge, whose blur mirrors there.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn materials_match_golden() {
    let size = UVec2::new(640, 120);
    GoldenName::Materials.assert_scene(size, |ui| {
        Canvas::new()
            .id(WidgetId::from_hash("backdrop-canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                backdrop_scene(ui, size);
                ui.add_shape(
                    Shape::rect().at(Rect::new(10.0, 20.0, 90.0, 80.0)),
                    Material::blur(6.0),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(110.0, 20.0, 90.0, 80.0)),
                    Paint::from(RgbaF32::new(1.0, 1.0, 1.0, 0.2))
                        .with_material(Material::frosted(12.0)),
                );
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(210.0, 20.0, 90.0, 80.0))
                        .corners(16.0),
                    Paint::from(Border::new(RgbaF32::WHITE, 2.0))
                        .with_material(Material::blur(8.0)),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(410.0, 20.0, 90.0, 80.0)),
                    Material::blur(3.0),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(440.0, 40.0, 90.0, 40.0)),
                    Paint::from(RgbaF32::new(0.0, 0.0, 0.0, 0.3))
                        .with_material(Material::blur(10.0)),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(560.0, 0.0, 80.0, 60.0)),
                    Material::blur(16.0),
                );
            });
    });
}

/// Pin: a triangle wears a material as a rect does. Over stripes and text, a sharp triangle's
/// plain blur, a rounded one's frosted material under a translucent fill with a border, and a
/// rounded blur turned 30° about its own owner's center.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn triangle_materials_match_golden() {
    let size = UVec2::new(330, 120);
    GoldenName::TriangleMaterials.assert_scene(size, |ui| {
        Canvas::new()
            .id(WidgetId::from_hash("backdrop-triangles"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                backdrop_scene(ui, size);
                ui.add_shape(
                    Shape::triangle(
                        Vec2::new(10.0, 105.0),
                        Vec2::new(100.0, 105.0),
                        Vec2::new(55.0, 15.0),
                    ),
                    Material::blur(6.0),
                );
                ui.add_shape(
                    Shape::triangle(
                        Vec2::new(120.0, 105.0),
                        Vec2::new(210.0, 105.0),
                        Vec2::new(165.0, 15.0),
                    )
                    .radius(10.0_f32),
                    Paint::from(RgbaF32::new(1.0, 1.0, 1.0, 0.2))
                        .with_border(Border::new(RgbaF32::WHITE, 2.0))
                        .with_material(Material::frosted(12.0)),
                );
                canvas.at(
                    (225.0, 10.0),
                    |ui| // In an owner of its own, so it turns about its own center.
                Panel::zstack()
                    .id(WidgetId::from_hash("backdrop-triangle-turned"))
                    .size(100.0)
                    .show(ui, |ui| {
                        if let Some(shape) = ui.add_shape(
                            Shape::triangle(
                                Vec2::new(5.0, 95.0),
                                Vec2::new(95.0, 95.0),
                                Vec2::new(50.0, 5.0),
                            )
                            .radius(8.0_f32),
                            Material::blur(8.0),
                        ) {
                            shape.animate(
                                PaintAnimation::turn(1.0 / 12.0, 1.0 / 12.0)
                                    .with_repeat(PaintRepeat::Held),
                            );
                        }
                    }),
                );
            });
    });
}

/// Pin: a rounded, bordered material turned 30° about its center, which still blurs by screen
/// position, so the stripes under it stay upright.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn a_turned_material_matches_golden() {
    let size = UVec2::new(200, 160);
    GoldenName::MaterialTurned.assert_scene(size, |ui| {
        Canvas::new()
            .id(WidgetId::from_hash("backdrop-turned"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                backdrop_scene(ui, size);
                if let Some(shape) = ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(40.0, 40.0, 120.0, 80.0))
                        .corners(12.0),
                    Paint::from(RgbaF32::new(1.0, 1.0, 1.0, 0.15))
                        .with_border(Border::new(RgbaF32::WHITE, 2.0))
                        .with_material(Material::blur(8.0)),
                ) {
                    shape.animate(
                        PaintAnimation::turn(1.0 / 12.0, 1.0 / 12.0).with_repeat(PaintRepeat::Held),
                    );
                }
            });
    });
}

/// Pin: glass over stripes and text: a pill, its bezel half its height, bending the stripes in at
/// its rim and spreading the spectrum there, and a flat panel with a narrow bezel and a light
/// blur, glinting where its rim faces the top-left lamp.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn glass_matches_golden() {
    let size = UVec2::new(320, 120);
    GoldenName::MaterialGlass.assert_scene(size, |ui| {
        Canvas::new()
            .id(WidgetId::from_hash("backdrop-glass"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                backdrop_scene(ui, size);
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(16.0, 30.0, 130.0, 60.0))
                        .corners(30.0),
                    Material::glass(Lens {
                        bezel: 30.0,
                        thickness: 18.0,
                        refractive_index: 1.5,
                        dispersion: 0.06,
                        highlight: 0.6,
                    }),
                );
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(170.0, 16.0, 130.0, 90.0))
                        .corners(16.0),
                    Material::glass(Lens {
                        bezel: 12.0,
                        thickness: 10.0,
                        refractive_index: 1.4,
                        dispersion: 0.0,
                        highlight: 0.8,
                    })
                    .with_backdrop_blur(2.0),
                );
            });
    });
}

/// The showcase's materials page as one golden, at the turn's start: the three looks, and the
/// frosted popup open over the page.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn showcase_materials_page_matches_golden() {
    let size = UVec2::new(760, 760);
    GoldenName::ShowcaseMaterialsPage.assert_page(
        size,
        2,
        |commands| PopupTrigger::open(commands, internals::materials_popup_button()),
        |assets| {
            let page = PageScene::new("Materials", ColorScheme::Dark, FIXTURE_PALETTE, assets);
            move |ui| page.record(ui)
        },
    );
}

/// The second tour's materials page, its popup open over the stage.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn showcase2_materials_page_matches_golden() {
    let size = UVec2::new(900, 720);
    GoldenName::Showcase2MaterialsPage.assert_page(
        size,
        2,
        |commands| PopupTrigger::open(commands, tour::materials_popup_button()),
        |assets| {
            let page = TourScene::new(Page::Materials, ColorScheme::Dark, FIXTURE_PALETTE, assets);
            move |ui| page.record(ui)
        },
    );
}
