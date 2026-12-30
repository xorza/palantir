//! Backdrops over the Settings sample add no allocation to a steady frame.

use palantir::{
    Canvas, Configure, Lens, Material, MaterialPaint, Paint, Panel, Rect, RgbaF32, Shape, SizeSpec,
    Ui,
};
use palantir_showcase2::{Action, MAIN_WINDOW, Page, Shell};

use crate::gates::audit_compose_frames;

#[derive(Clone, Copy, Debug)]
enum Look {
    Plain,
    Frosted,
    Glass,
}

/// A toolbar, a sidebar and a popup as backdrops over the tree in `look`, and a square under the
/// toolbar's backdrop in `under`.
fn backdrops(ui: &mut Ui<Action>, shell: &Shell, look: Look, under: RgbaF32) {
    Panel::zstack()
        .id_salt("alloc-backdrop")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            shell.show(MAIN_WINDOW, ui);
            Canvas::new()
                .id_salt("alloc-backdrops")
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    ui.add_shape(Shape::rect().at(Rect::new(300.0, 20.0, 12.0, 12.0)), under);
                    for rect in [
                        Rect::new(0.0, 0.0, 1280.0, 48.0),
                        Rect::new(0.0, 48.0, 240.0, 672.0),
                        Rect::new(500.0, 200.0, 320.0, 220.0),
                    ] {
                        let paint = match look {
                            Look::Plain => MaterialPaint::from(Material::blur(12.0)),
                            Look::Frosted => Paint::from(RgbaF32::new(1.0, 1.0, 1.0, 0.2))
                                .with_material(Material::frosted(16.0)),
                            Look::Glass => MaterialPaint::from(
                                Material::glass(Lens::WINDOW_GLASS).with_backdrop_blur(2.0),
                            ),
                        };
                        ui.add_shape(Shape::rect().at(rect), paint);
                    }
                });
        });
}

/// Record through compose with backdrops, deviceless, strict zero: a still frame, whose skip paints
/// the whole scene again, and a frame whose change under a backdrop makes it and the sidebar's
/// stale, for every look.
#[test]
fn backdrop_cpu_frames_alloc_free() {
    for look in [Look::Plain, Look::Frosted, Look::Glass] {
        for flips in [false, true] {
            let mut shell = None;
            let mut odd = false;
            audit_compose_frames(0, |frontend| {
                odd = flips && !odd;
                let under = if odd {
                    RgbaF32::srgb(1.0, 0.3, 0.1)
                } else {
                    RgbaF32::srgb(0.1, 0.3, 1.0)
                };
                let shell =
                    shell.get_or_insert_with(|| Shell::open(Page::Settings, frontend.assets()));
                frontend.frame(|ui| backdrops(ui, shell, look, under))
            });
        }
    }
}
