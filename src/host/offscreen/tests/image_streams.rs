//! What an image streamed in paints: the texels a whole upload puts there.

use glam::UVec2;

use crate::gpu::test_gpu::headless_test_gpu;
use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::paint::image::Image;
use crate::shape::Shape;
use crate::shape::image_paint::ImagePaint;
use crate::text::shaper::TextShaper;
use crate::ui::internals::Ui;

/// At 2048 texels wide a frame's 8 MiB are 1024 rows. An image of 1020 ahead leaves 4 of them to one
/// of 8 rows, whose bands are 0..4 and 4..8: each row, of a color and an alpha of its own, lands
/// where a whole upload puts it.
#[test]
fn an_image_split_over_frames_paints_as_a_whole_one() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let ahead = Image::blank(UVec2::new(2048, 1020));
    let mut split = Image::blank(UVec2::new(2048, 8));
    split.fill_with(|at| SrgbaU8 {
        r: 20 * at.y as u8,
        g: 255 - 30 * at.y as u8,
        b: 90,
        a: 255 - 25 * at.y as u8,
    });

    let whole = host.assets().load_image(&split).unwrap();
    let ahead = host.assets().stream_image(ahead).unwrap();
    let split = host.assets().stream_image(split).unwrap();
    assert!(ahead.is_resident());
    assert!(!split.is_resident(), "4 rows wait for a frame");

    let painted = [whole, split].map(|handle| {
        let mut app = recorded_app(|ui: &mut Ui| {
            let at = Rect::new(0.0, 0.0, 2048.0, 8.0);
            ui.add_shape(Shape::rect().at(at), ImagePaint::new(handle.clone()));
        });
        let target = gpu.target("palantir.test.image_streams", UVec2::new(2048, 8));
        host.frame(target.as_target(), &mut app);
        assert!(handle.is_resident());
        target.read_back()
    });
    let rows = (0..8).map(|y| painted[0].texel(UVec2::new(1000, y)));
    let mut rows = rows.collect::<Vec<_>>();
    rows.dedup();
    assert_eq!(rows.len(), 8, "each row has a color of its own");
    assert_eq!(painted[1], painted[0]);
}

/// An app that updates an image it never draws paints nothing after its first frame, so no submit
/// of its own takes the writes along; the next frame's opening does, and one image's 64 × 32 × 4 =
/// 8192 bytes at most wait. Where a frame that paints nothing still presents, its copy out of the
/// backbuffer takes them.
#[test]
fn an_image_updated_out_of_sight_waits_for_one_frame() {
    let gpu = headless_test_gpu();
    for (presents, want) in [(true, [0, 0, 0]), (false, [0, 8192, 8192])] {
        let mut builder = OffscreenHost::builder(gpu.handles()).shaper(TextShaper::test_mono());
        if !presents {
            builder = builder.swapchain_present();
        }
        let mut host = builder.build();
        let image = Image::blank(UVec2::new(64, 32));
        let hidden = host.assets().load_image(&image).unwrap();
        let target = gpu.target("palantir.test.image_streams", UVec2::splat(16));
        let waiting = [(); 3].map(|()| {
            host.frame(
                target.as_target(),
                &mut recorded_app(|_: &mut Ui| {
                    hidden.update(&image).unwrap();
                }),
            );
            host.device.backend.image_store().unsubmitted_bytes()
        });
        assert_eq!(waiting, want, "presents {presents}");
    }
}
