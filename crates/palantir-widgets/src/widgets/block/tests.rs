use crate::tests_kit::face::Face;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use glam::UVec2;

use crate::widgets::{block::Block, panel::Panel};
use palantir_core::{Border, Chrome, Configure, Corners, Rect, RgbaF32, Sense, WidgetId};

#[test]
fn frame_paints_a_single_rounded_rect() {
    let mut h = harness_kit::mono(UVec2::new(200, 100));
    let id = WidgetId::from_hash("decoration");
    let fill = RgbaF32::srgb(0.2, 0.4, 0.8);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(id)
                .size((80.0, 40.0))
                .chrome(Chrome::NONE.with_corners(6.0).with_fill(fill))
                .show(ui);
        });
    });
    let drawn = h.drawn(id);
    let [only] = &*drawn else {
        panic!("one box: {drawn:?}");
    };
    assert_eq!(only.rect, Rect::new(0.0, 0.0, 80.0, 40.0));
    let want = Face::new(Corners::all(6.0), fill, Border::NONE);
    assert_eq!(Face::read(only), Some(want));
}

#[test]
fn frame_with_sense_click_is_clickable() {
    use glam::Vec2;

    let scene = |ui: &mut Ui<()>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("hitbox"))
                .size((100.0, 50.0))
                .sense(Sense::CLICK)
                .show(ui)
                .on_click(ui, |_| ());
        });
    };
    let mut h = harness_kit::acting(UVec2::new(200, 100));
    h.frame(scene);
    h.click(Vec2::new(50.0, 25.0));
    assert_eq!(h.frame_actions(scene), [()]);
}
