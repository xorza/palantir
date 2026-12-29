use glam::UVec2;

use crate::widgets::{block::Block, panel::Panel};
use palantir_core::parts::{LoweredBrush, RgbaF16};
use palantir_core::{Chrome, Configure, Corners, Layer, RgbaF32, Sense, WidgetId};
use palantir_host::Harness;

#[test]
fn frame_paints_a_single_rounded_rect() {
    let mut h = Harness::mono(UVec2::new(200, 100));
    let frame_node = h.frame_value(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("decoration"))
                    .size((80.0, 40.0))
                    .chrome(
                        Chrome::NONE
                            .with_corners(6.0)
                            .with_fill(RgbaF32::srgb(0.2, 0.4, 0.8)),
                    )
                    .show(ui)
                    .node(ui)
            })
            .inner
    });
    // Chrome lives in `Tree::chrome_table`, not the shape stream.
    assert!(
        h.ui()
            .tree(Layer::Main)
            .shapes_of(frame_node)
            .next()
            .is_none()
    );
    let chrome = h
        .ui()
        .tree(Layer::Main)
        .chrome(frame_node)
        .expect("frame chrome recorded in chrome table");
    let want = RgbaF16::of(RgbaF32::srgb(0.2, 0.4, 0.8));
    assert!(
        matches!(chrome.fill, LoweredBrush::Solid(fill) if fill == want),
        "the fill it was given, got {:?}",
        chrome.fill,
    );
    assert_eq!(
        chrome.corners,
        Corners::all(6.0),
        "the rounding it was given"
    );

    let r = h.ui().arranged_rect(Layer::Main, frame_node);
    assert_eq!(r.size.w, 80.0);
    assert_eq!(r.size.h, 40.0);
}

#[test]
fn frame_with_sense_click_is_clickable() {
    use glam::Vec2;

    let scene = |ui: &mut palantir_core::Ui<()>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("hitbox"))
                .size((100.0, 50.0))
                .sense(Sense::CLICK)
                .show(ui)
                .on_click(ui, |_| ());
        });
    };
    let mut h = Harness::acting(UVec2::new(200, 100));
    h.frame(scene);
    h.click(Vec2::new(50.0, 25.0));
    assert_eq!(h.acts(scene), [()]);
}
