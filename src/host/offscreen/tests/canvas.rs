//! A partial frame on a device whose pass moves its whole target paints its damage into a canvas
//! and copies it into the backbuffer; on any other device it loads the backbuffer. The two paint
//! the same pixels, and the backbuffer reaches the target alike by a copy and by a draw.

use std::cell::Cell;

use glam::{UVec2, Vec2};

use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::gpu::device::backbuffer_out::BackbufferOut;
use crate::gpu::device::pass_traffic::PassTraffic;
use crate::gpu::test_gpu::headless_test_gpu;
use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::mesh::Mesh;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::stroke::Stroke;
use crate::shape::Shape;
use crate::text::shaper::TextShaper;
use crate::ui::frame_report::FramePaint;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::text::Text;

/// A translucent tile whose color turns each frame over a shadowed block, a rounded clip, text,
/// a mesh and a stroke off the pixel grid, so every pipeline that reads its fragment's position,
/// a rounded clip's coverage among them, paints inside the damage.
fn scene(ui: &mut Ui, tile: RgbaF32, mesh: &Mesh) {
    Panel::canvas()
        .id_salt("canvas")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            Block::new()
                .id_salt("shadowed")
                .at((30.0, 40.0))
                .size(16.0)
                .chrome(Chrome {
                    corners: Corners::all(4.0),
                    paint: Paint {
                        fill: RgbaF32::hex(0x30364a).into(),
                        shadow: Shadow::drop(
                            RgbaF32::srgba(0.0, 0.0, 0.0, 0.75),
                            Vec2::new(1.5, 2.0),
                            4.0,
                        ),
                        ..Chrome::NONE.paint
                    },
                })
                .show(ui);
            Panel::canvas()
                .id_salt("rounded")
                .at((52.0, 24.0))
                .size(24.0)
                .chrome(Chrome::rounded(RgbaF32::hex(0x4cd3ff), Corners::all(9.0)))
                .clip(ClipMode::Rounded)
                .show(ui, |ui| {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(0.0, 0.0, 24.0, 12.0)),
                        RgbaF32::BLACK,
                    );
                });
            Text::new("Canvas").at((22.0, 26.0)).show(ui);
            ui.add_shape(Shape::mesh(mesh), RgbaF32::WHITE);
            ui.add_shape(
                Shape::line(Vec2::new(22.5, 22.25), Vec2::new(70.1, 55.9)),
                Stroke::new(RgbaF32::hex(0xffa63d), 1.5),
            );
            ui.add_shape(Shape::rect().at(Rect::new(20.0, 20.0, 60.0, 40.0)), tile);
        });
}

/// Five frames whose tile turns each time: the first whole, the second through the backbuffer
/// whole, as a direct frame left it stale, and the rest partial, as each report says. Painted as a device whose pass
/// moves its whole target, they paint a canvas; as one whose pass moves what it draws, the
/// backbuffer, which a device that draws it out puts on the target by a draw. Every frame's
/// pixels match. Frames painted whole use no canvas, and the last of an expiry window of them drops
/// it.
#[test]
fn a_canvas_paints_what_the_backbuffer_paints() {
    let gpu = headless_test_gpu();
    let mut mesh = Mesh::with_capacity(3, 3);
    let a = mesh.add_vertex(Vec2::new(40.3, 50.7), RgbaF32::hex(0xff5e44));
    let b = mesh.add_vertex(Vec2::new(55.6, 33.1), RgbaF32::hex(0xfacc15));
    let c = mesh.add_vertex(Vec2::new(68.9, 57.45), RgbaF32::hex(0x46c46c));
    mesh.add_triangle(a, b, c);
    let host = |traffic, out| {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::test_mono())
            .swapchain_present()
            .build();
        host.set_window_bg(RgbaF32::BLACK);
        host.device.backend.paint_as(traffic);
        host.device.backend.put_backbuffer_by(out);
        host
    };
    let mut on_backbuffer = host(PassTraffic::Drawn, BackbufferOut::Copy);
    let mut on_canvas = host(PassTraffic::WholeTarget, BackbufferOut::Copy);
    let mut drawn_out = host(PassTraffic::Drawn, BackbufferOut::Draw);
    let backbuffer_target = gpu.target("palantir.test.canvas.backbuffer", UVec2::new(160, 120));
    let canvas_target = gpu.target("palantir.test.canvas.canvas", UVec2::new(160, 120));
    let drawn_target = gpu.target("palantir.test.canvas.drawn", UVec2::new(160, 120));
    let tile = Cell::new(RgbaF32::srgba(1.0, 0.0, 0.0, 0.5));
    for frame in 0..5 {
        tile.set(RgbaF32::srgba(1.0, 0.2 * frame as f32, 0.0, 0.5));
        let mut app = recorded_app(|ui: &mut Ui| scene(ui, tile.get(), &mesh));
        let want = if frame < 2 {
            FramePaint::Full
        } else {
            FramePaint::Partial
        };
        let backbuffer_paint = on_backbuffer.frame(backbuffer_target.as_target(), &mut app);
        let canvas_paint = on_canvas.frame(canvas_target.as_target(), &mut app);
        let drawn_paint = drawn_out.frame(drawn_target.as_target(), &mut app);
        assert_eq!(backbuffer_paint.paint, want, "frame {frame}");
        assert_eq!(canvas_paint.paint, want, "frame {frame}");
        assert_eq!(drawn_paint.paint, want, "frame {frame}");
        let painted = backbuffer_target.read_back();
        assert!(
            painted == canvas_target.read_back(),
            "frame {frame}: the canvas paints other pixels"
        );
        assert!(
            painted == drawn_target.read_back(),
            "frame {frame}: the backbuffer drawn out paints other pixels"
        );
    }
    assert!(!on_backbuffer.window.frames.holds_canvas());
    assert!(
        on_canvas.window.frames.holds_canvas(),
        "the device that moves its whole target painted a canvas"
    );

    let whole = |on_canvas: &mut OffscreenHost, frames: u64| {
        for _ in 0..frames {
            on_canvas.window.frames.invalidate_target_contents();
            let mut app = recorded_app(|ui: &mut Ui| scene(ui, tile.get(), &mesh));
            let report = on_canvas.frame(canvas_target.as_target(), &mut app);
            assert_eq!(report.paint, FramePaint::Full);
        }
        on_canvas.window.frames.holds_canvas()
    };
    assert!(whole(&mut on_canvas, EXPIRY_FRAMES - 1), "in its window");
    assert!(!whole(&mut on_canvas, 1), "an expiry window unused");
}
