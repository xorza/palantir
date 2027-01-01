//! The epoch a GPU view paints at, and the target the renderer keeps for it.

use glam::UVec2;
use palantir_core::parts::{
    ClosedPaint, Damage, DamageRegion, ImageSource, RenderPlan, ShapeRecord, TextureLimit,
};
use palantir_core::suite_internals::NoopPaint;
use palantir_core::{Configure, HAlign, Layer, Rect, VAlign, WidgetId};
use palantir_host::Harness;
use palantir_render::parts::{FrameScene, Frontend};
use palantir_widgets::GpuView;
use std::cell::RefCell;
use std::num::NonZeroU32;
use std::rc::Rc;

/// The renderer an application keeps and lends back each frame, one handle since a fresh one is a
/// fresh view with its own target (see `GpuViews::record`).
fn scene() -> Rc<RefCell<NoopPaint>> {
    Rc::new(RefCell::new(NoopPaint))
}

/// `repaint(false)` keeps the epoch the view last painted at so the backend skips it; the default
/// re-stamps it every frame. The first frame paints either way (new target).
#[test]
fn repaint_false_holds_the_epoch_of_the_last_paint() {
    let paint = scene();
    for (repaint, want_second) in [(true, 2), (false, 1)] {
        let mut h = Harness::mono(UVec2::new(200, 120));
        let mut epochs = Vec::new();
        for _ in 0..2 {
            let node = h.frame_value(|ui| GpuView::new(&paint).repaint(repaint).show(ui).node(ui));
            let epoch = h
                .ui()
                .tree(Layer::Main)
                .shapes_of(node)
                .find_map(|shape| match shape {
                    ShapeRecord::Closed {
                        paint:
                            ClosedPaint::Image {
                                source: ImageSource::GpuView { epoch, .. },
                                ..
                            },
                        ..
                    } => Some(*epoch),
                    _ => None,
                })
                .expect("the view records its shape");
            epochs.push(epoch);
        }
        assert_eq!(epochs, [1, want_second], "repaint {repaint}");
    }
}

/// A device attach moves the `GpuView` ceiling in the next build, as a recovery onto a smaller GPU
/// asks: a 100 px view paints whole under 8192 and at 50 px under 50.
#[test]
fn an_attach_moves_the_view_ceiling_in_the_next_build() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| {
        GpuView::new(&scene())
            .id(WidgetId::from_hash("gpu_view_ceiling"))
            .size(100.0)
            .show(ui);
    });
    let plan = RenderPlan {
        clear: h.ui().theme().window_bg,
        damage: Damage::Full,
    };
    let mut frontend = Frontend::for_test();
    let target_size = |frontend: &mut Frontend| {
        frontend.build_alone(FrameScene::of(h.ui()), plan);
        frontend.buffer().frame_targets[0].full
    };
    assert_eq!(target_size(&mut frontend), UVec2::splat(100));
    frontend.attach_device(TextureLimit::from_device(NonZeroU32::new(50).unwrap()));
    assert_eq!(target_size(&mut frontend), UVec2::splat(50));
}

/// Retention keys on what the frame recorded, painting on what it damaged: a view culled from a
/// partial repaint keeps its target and `GpuPaint::init` doesn't re-run. One recorded frame
/// composed twice (a `Full` plan draws it, a distant `Partial` doesn't) must give the same live
/// roster, which the backend reads off the window's views.
#[test]
fn the_live_roster_lists_a_view_the_damage_plan_culls() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| {
        GpuView::new(&scene())
            .id(WidgetId::from_hash("gpu_view_retained"))
            .size(100.0)
            .align((HAlign::Right, VAlign::Bottom))
            .show(ui);
    });

    let mut frontend = Frontend::for_test();
    let plan = |damage| RenderPlan {
        clear: h.ui().theme().window_bg,
        damage,
    };

    let roster = |h: &Harness| {
        let mut live = Vec::new();
        h.frames().gpu_views().collect_live_targets(&mut live);
        live
    };
    frontend.build_alone(FrameScene::of(h.frames().ui()), plan(Damage::Full));
    assert_eq!(
        frontend.buffer().frame_targets.len(),
        1,
        "a full repaint paints the view",
    );
    let live = roster(&h);
    assert_eq!(
        live,
        [frontend.buffer().frame_targets[0].id],
        "the roster names the view's target",
    );

    // Damage confined to the corner opposite the bottom-right view.
    let elsewhere = DamageRegion::from(Rect::new(0.0, 0.0, 20.0, 20.0)).unmeasured();
    frontend.build_alone(
        FrameScene::of(h.frames().ui()),
        plan(Damage::Partial(elsewhere)),
    );
    assert!(
        frontend.buffer().frame_targets.is_empty(),
        "the view is outside the damage region, so nothing repaints it",
    );
    assert_eq!(
        roster(&h),
        live,
        "but it is still recorded, so its target must not be freed",
    );
}
