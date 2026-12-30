//! Which path a frame paints by, from the scene the present path reads: the share a partial frame
//! stays partial under follows the rows and the backdrops on the surface.

use std::cell::Cell;

use glam::{UVec2, Vec2};

use crate::host::offscreen::OffscreenHost;
use crate::host::window_frames::presenter::present_facts::PaintPath;
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::parts::Damage;
use palantir_core::{
    Chrome, Configure, Material, Paint, Rect, RgbaF32, Shape, SizeSpec, TextShaper,
};
use palantir_render::internals::headless_test_gpu;
use palantir_render::parts::Route;
use palantir_widgets::{Block, Canvas, CanvasScope};

/// 0.08 Mpx, on a logical window of 80,000 px² at scale 1.
const SIZE: UVec2 = UVec2::new(400, 200);

#[derive(Clone, Copy, Debug)]
struct Screen {
    filler_count: u32,
    backdrop: bool,
}

/// A 100 × 80 block that flips, 10 % of the window; a 4 × 4 one that flips; and `screen` around them.
fn record(ui: &mut Ui, screen: Screen, big: RgbaF32, tiny: RgbaF32) {
    let block = |ui: &mut Ui,
                 canvas: &mut CanvasScope,
                 salt: (&str, u32),
                 at: Vec2,
                 side: Vec2,
                 fill: RgbaF32| {
        canvas.at(ui, at, |ui| {
            Block::new()
                .id_salt(salt)
                .size((side.x, side.y))
                .chrome(Chrome::new(fill))
                .show(ui)
        });
    };
    Canvas::new()
        .id_salt("promote-scene")
        .size(SizeSpec::FILL)
        .show(ui, |ui, canvas| {
            block(
                ui,
                canvas,
                ("big", 0),
                Vec2::ZERO,
                Vec2::new(100.0, 80.0),
                big,
            );
            block(
                ui,
                canvas,
                ("tiny", 0),
                Vec2::new(110.0, 0.0),
                Vec2::splat(4.0),
                tiny,
            );
            for i in 0..screen.filler_count {
                let at = Vec2::new((i % 50) as f32 * 3.0, 100.0 + (i / 50) as f32 * 3.0);
                block(
                    ui,
                    canvas,
                    ("filler", i),
                    at,
                    Vec2::splat(2.0),
                    RgbaF32::WHITE,
                );
            }
            if screen.backdrop {
                ui.add_shape(
                    Shape::rect().at(Rect::new(220.0, 0.0, 180.0, 200.0)),
                    Paint::from(RgbaF32::TRANSPARENT).with_material(Material::blur(2.0)),
                );
            }
        });
}

/// The path of the frame that flips the big block, on a backbuffer the frame before left fresh.
fn path_of_a_tenth(screen: Screen) -> PaintPath {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::test_mono())
        .swapchain_present()
        .build();
    let target = gpu.target("palantir.test.promote", SIZE);
    let big = Cell::new(RgbaF32::hex(0x204060));
    let tiny = Cell::new(RgbaF32::hex(0x602040));
    let app = |ui: &mut Ui| record(ui, screen, big.get(), tiny.get());
    let frame = |host: &mut OffscreenHost, app: &dyn Fn(&mut Ui)| {
        host.frame_path(target.as_target(), &mut recorded_app(app))
            .expect("each frame changes something")
    };
    let _ = frame(&mut host, &app);
    // A small change, which paints through the backbuffer and leaves it fresh.
    tiny.set(RgbaF32::hex(0x20A040));
    let _ = frame(&mut host, &app);
    big.set(RgbaF32::hex(0xA04020));
    frame(&mut host, &app)
}

/// The same 10 % damage, on three screens. Two rows on 0.08 Mpx read a thin scene, so a whole frame
/// is cheaper and it paints direct. Four hundred rows more read a dense one, and it stays partial.
/// A backdrop over half of the thin scene counts for a whole frame's captures, and it stays partial too.
#[test]
fn the_scene_decides_how_a_partial_frame_paints() {
    let thin = Screen {
        filler_count: 0,
        backdrop: false,
    };
    let path = path_of_a_tenth(thin);
    assert_eq!(path.route, Route::Direct);
    assert_eq!(path.plan.damage, Damage::Full);
    for screen in [
        Screen {
            filler_count: 400,
            backdrop: false,
        },
        Screen {
            filler_count: 0,
            backdrop: true,
        },
    ] {
        let path = path_of_a_tenth(screen);
        assert_eq!(path.route, Route::ViaBackbuffer, "{screen:?}");
        assert!(
            matches!(path.plan.damage, Damage::Partial(_)),
            "{screen:?}: {path:?}"
        );
    }
}
