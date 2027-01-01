use super::*;
use glam::{UVec2, Vec2};

use crate::tests_kit::harness_kit::{self, HarnessKit as _};
use crate::widgets::panel::Panel;
use palantir_core::{GpuFrameCtx, Rect, RgbaF32, Sense, WidgetId};
use palantir_render::DrawnPaint;

struct NoPaint;

impl GpuPaint for NoPaint {
    fn paint(&mut self, _: &mut GpuFrameCtx<'_>) {}
}

/// The renderer an application keeps and lends back each frame, one handle since a fresh one is a
/// fresh view with its own target (see `GpuViews::record`).
fn scene() -> Rc<RefCell<NoPaint>> {
    Rc::new(RefCell::new(NoPaint))
}

/// A view draws one image over its node at the committed size, untinted: the GPU-free layout half.
#[test]
fn draws_one_image_at_committed_size() {
    let mut h = harness_kit::mono(UVec2::new(200, 120));
    let id = WidgetId::from_hash("view");
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let view = GpuView::new(&scene()).id(id);
            view.size((150.0, 90.0)).show(ui);
        });
    });
    let rect = Rect::new(0.0, 0.0, 150.0, 90.0);
    assert_eq!(h.layout_rect(id), Some(rect));
    let [image] = &*h.drawn(id) else {
        panic!("one image alone");
    };
    assert_eq!((image.by, image.rect), (id, rect));
    assert!(
        matches!(image.paint, DrawnPaint::Image { tint, .. } if tint == RgbaF32::WHITE),
        "{image:?}"
    );
}

/// A view is looked up by its node, so a second one in the node would take the first one's texture.
#[test]
#[should_panic(expected = "a node holds one GPU view")]
fn a_node_holds_one_gpu_view() {
    harness_kit::mono(UVec2::new(8, 8)).frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            ui.gpu_view(scene(), ViewContent::Changed);
            ui.gpu_view(scene(), ViewContent::Changed);
        });
    });
}

/// Default sizing fills the parent, as a viewport has no intrinsic size; a wrapper's
/// `default_size` replaces it.
#[test]
fn default_fills_parent() {
    let mut h = harness_kit::mono(UVec2::new(160, 100));
    let id = WidgetId::from_hash("view");
    h.frame(|ui| {
        GpuView::new(&scene()).id(id).show(ui);
    });
    let fills = Rect::new(0.0, 0.0, 160.0, 100.0);
    assert_eq!(h.layout_rect(id), Some(fills));

    h.frame(|ui| {
        GpuView::new(&scene()).id(id).default_size(50.0).show(ui);
    });
    let sized = Rect::new(0.0, 0.0, 50.0, 50.0);
    assert_eq!(h.layout_rect(id), Some(sized));
}

/// Senses nothing by default; a caller can opt in via `Configure::sense` and take clicks off the
/// `Response`.
#[test]
fn senses_click_when_opted_in() {
    let id = WidgetId::from_hash("gpu_view_hitbox");
    let scene = scene();
    let record = |ui: &mut palantir_core::Ui<()>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            GpuView::new(&scene)
                .id(id)
                .sense(Sense::CLICK)
                .size((100.0, 50.0))
                .show(ui)
                .on_click(ui, |_| ());
        });
    };
    let mut h = harness_kit::acting(UVec2::new(200, 100));
    h.frame(record);
    h.click(Vec2::new(50.0, 25.0));
    assert_eq!(h.frame_actions(record), [()]);
}
