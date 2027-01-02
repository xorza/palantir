use super::*;
use glam::{UVec2, Vec2};

use crate::tests_kit::harness_kit::{self, HarnessKit as _};
use crate::widgets::panel::Panel;
use palantir_core::{GpuFrameCtx, GpuInitCtx, Rect, RgbaF32, Sense, WidgetId};
use palantir_render::DrawnPaint;

/// Paints nothing; its params are a number, for a view to change.
struct Scene;

impl GpuPaint for Scene {
    type Params = u32;
    type Shared = ();
    type View = ();

    fn init(&mut self, _: &GpuInitCtx<'_>) {}

    fn paint(&mut self, (): &mut (), (): &mut (), _: &u32, _: &mut GpuFrameCtx<'_>) {}
}

/// A view draws one image over its node at the committed size, untinted: the GPU-free layout half.
#[test]
fn draws_one_image_at_committed_size() {
    let mut h = harness_kit::mono(UVec2::new(200, 120));
    let scene = h.assets().load_painter(Scene);
    let id = WidgetId::from_hash("view");
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let view = GpuView::new(&scene, 0).id(id);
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
    let mut h = harness_kit::mono(UVec2::new(8, 8));
    let scene = h.assets().load_painter(Scene);
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            ui.gpu_view(&scene, 0);
            ui.gpu_view(&scene, 1);
        });
    });
}

/// The windows of one host alone hear of an edit, so a painter of another is refused.
#[test]
#[should_panic(expected = "another host loaded this painter")]
fn a_painter_of_another_host_is_refused() {
    let scene = harness_kit::mono(UVec2::new(8, 8))
        .assets()
        .load_painter(Scene);
    harness_kit::mono(UVec2::new(8, 8)).frame(|ui| {
        GpuView::new(&scene, 0).show(ui);
    });
}

/// Default sizing fills the parent, as a viewport has no intrinsic size; a wrapper's
/// `default_size` replaces it.
#[test]
fn default_fills_parent() {
    let mut h = harness_kit::mono(UVec2::new(160, 100));
    let scene = h.assets().load_painter(Scene);
    let id = WidgetId::from_hash("view");
    h.frame(|ui| {
        GpuView::new(&scene, 0).id(id).show(ui);
    });
    let fills = Rect::new(0.0, 0.0, 160.0, 100.0);
    assert_eq!(h.layout_rect(id), Some(fills));

    h.frame(|ui| {
        GpuView::new(&scene, 0).id(id).default_size(50.0).show(ui);
    });
    let sized = Rect::new(0.0, 0.0, 50.0, 50.0);
    assert_eq!(h.layout_rect(id), Some(sized));
}

/// Senses nothing by default; a caller can opt in via `Configure::sense` and take clicks off the
/// `Response`.
#[test]
fn senses_click_when_opted_in() {
    let id = WidgetId::from_hash("gpu_view_hitbox");
    let mut h = harness_kit::acting(UVec2::new(200, 100));
    let scene = h.assets().load_painter(Scene);
    let record = |ui: &mut palantir_core::Ui<()>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            GpuView::new(&scene, 0)
                .id(id)
                .sense(Sense::CLICK)
                .size((100.0, 50.0))
                .show(ui)
                .on_click(ui, |_| ());
        });
    };
    h.frame(record);
    h.click(Vec2::new(50.0, 25.0));
    assert_eq!(h.frame_actions(record), [()]);
}
