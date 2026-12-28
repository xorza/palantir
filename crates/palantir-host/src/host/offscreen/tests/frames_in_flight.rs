//! Frames of an app that waits for nothing stay within the frames in flight a window would have.

use glam::{UVec2, Vec2};

use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::{Rect, RgbaF32, Shape, Stroke, TextShaper};
use palantir_render::GpuWait;
use palantir_render::internals::isolated_headless_test_gpu;

const FRAMES: u32 = 40;

/// `count` rects and as many lines, all of them moved each frame, so every frame stages every one.
fn shapes(ui: &mut Ui, frame: u32, count: u32) {
    for i in 0..count {
        let at = Vec2::new(
            (i % 400) as f32 * 4.0 + (frame % 2) as f32,
            (i / 400) as f32 * 8.0,
        );
        let color = RgbaF32::hex(0x20_40_60);
        ui.add_shape(Shape::rect().at(Rect::new(at.x, at.y, 3.0, 1.0)), color);
        let line = Shape::line(at + Vec2::new(0.0, 3.0), at + Vec2::new(3.0, 6.0));
        ui.add_shape(line, Stroke::new(color, 1.0));
    }
}

/// 40 frames with no wait between them, each staging the same: ten rects and lines, whose frame
/// one chunk holds, and 8,000, whose frame takes two or more. At most three frames are in flight,
/// so the chunks are at most three times what one frame takes.
#[test]
fn a_run_that_waits_for_nothing_holds_three_frames_of_chunks() {
    for (count, one_chunk) in [(10, true), (8_000, false)] {
        let gpu = isolated_headless_test_gpu();
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::new())
            .build();
        host.set_window_bg(RgbaF32::WHITE);
        let target = gpu.target("palantir.test.frames_in_flight", UVec2::new(1600, 1000));
        let frame = |host: &mut OffscreenHost, n| {
            host.frame(
                target.as_target(),
                &mut recorded_app(|ui: &mut Ui| shapes(ui, n, count)),
            );
            host.device.backend.upload_chunks()
        };
        // The first frame fills the buffers it makes, and stages none of the shapes.
        frame(&mut host, 0);
        assert_eq!(host.wait_for_gpu(), GpuWait::Done);
        let a_frame = frame(&mut host, 1);
        assert_eq!(a_frame == 1, one_chunk, "{a_frame} chunks for {count}");
        for n in 2..FRAMES {
            let held = frame(&mut host, n);
            assert!(
                (a_frame..=3 * a_frame).contains(&held),
                "{count}: {held} at frame {n}, {a_frame} a frame"
            );
        }
    }
}
