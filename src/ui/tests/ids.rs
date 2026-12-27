//! How a widget is named, and what happens when two ask for one name.

use std::cell::Cell;
use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::common::span::Span;
use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::scene::tree::node_id::NodeId;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::ui::tests::support::SURFACE;
use crate::ui::window_frames::WindowFrames;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, button::Button, panel::Panel};

/// The magenta outlines the encoder emitted for this frame's explicit-id collisions, in physical
/// pixels, selected by stroke width, the only 3 px stroke the encoder emits.
fn collision_outlines(frames: &WindowFrames<Infallible>) -> Vec<Rect> {
    use crate::damage::Damage;
    use crate::renderer::frontend::Frontend;
    use crate::renderer::render_plan::RenderPlan;

    // Share Ui's record store so mesh/polyline bytes pushed at record time are visible at compose.
    let mut frontend = Frontend::for_test();
    frontend.build_alone(
        frames.ui().frame_scene(),
        RenderPlan {
            clear: frames.ui().theme().window_bg,
            damage: Damage::Full,
        },
    );
    frontend
        .buffer()
        .quads
        .instance()
        .iter()
        .filter(|q| q.border_width > 2.5 && q.border_width < 3.5)
        .map(|q| q.header.rect)
        .collect()
}

/// What [`record_duplicate_ids`] recorded: the id both buttons claimed and the first node.
#[derive(Debug)]
struct DuplicateIds {
    id: WidgetId,
    first_node: NodeId,
}

/// Two buttons in one frame both claiming `"dup"`; the second is disambiguated.
fn record_duplicate_ids(h: &mut Harness) -> DuplicateIds {
    let button_node = Cell::new(NodeId(0));
    let duplicate_id = WidgetId::from_hash("dup");
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let a_node = Button::new().id(duplicate_id).show(ui).node(ui);
            Button::new().id(duplicate_id).show(ui);
            button_node.set(a_node);
        });
    });
    DuplicateIds {
        id: duplicate_id,
        first_node: button_node.get(),
    }
}

/// One `"dup"` in `Main` and one in `Popup`.
fn record_cross_layer_duplicate_ids(h: &mut Harness) {
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Button::new().id(WidgetId::from_hash("dup")).show(ui);
        });
        ui.layer(Layer::Popup).show(|ui| {
            Button::new().id(WidgetId::from_hash("dup")).show(ui);
        });
    });
}

/// Two `.id(WidgetId::from_hash("dup"))` calls in one frame: `SeenIds::resolve` disambiguates the
/// second and `Forest` pairs both nodes via `Forest.collisions` instead of panicking.
#[test]
fn duplicate_explicit_widget_id_disambiguates_and_flags() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    let duplicate_id = record_duplicate_ids(&mut h).id;
    // One collision pair is recorded and survives until the next `pre_record`.
    assert_eq!(
        h.shown().explicit_id_collision_count(),
        1,
        "expected exactly one explicit collision recorded",
    );
    assert_eq!(
        h.ui().input.arranged.cascade.hit_ids().collect::<Vec<_>>(),
        [duplicate_id, duplicate_id.with(1)],
        "hit rows must retain both resolved IDs rather than the duplicated raw ID",
    );
}

#[test]
fn duplicate_explicit_widget_ids_are_outlined() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    let button_node = record_duplicate_ids(&mut h).first_node;
    let button_rect = h.ui().input.arranged.layout[Plane::MAIN].rect[button_node.idx()];
    let outlines = collision_outlines(h.frames());
    assert_eq!(outlines.len(), 2, "expected 2 magenta collision outlines");
    let matched = outlines.iter().any(|rect| {
        (rect.min.x - button_rect.min.x).abs() < 1.0
            && (rect.min.y - button_rect.min.y).abs() < 1.0
            && (rect.size.w - button_rect.size.w).abs() < 1.0
            && (rect.size.h - button_rect.size.h).abs() < 1.0
    });
    assert!(
        matched,
        "no outline matched first button's arranged rect {button_rect:?}; outlines: {outlines:?}",
    );
}

/// The outlines belong to no node, so a frame that paints them repaints whole, and the first
/// frame after the last one clears them; then a change repaints its own rect again.
#[test]
fn collision_outlines_repaint_whole_until_they_clear() {
    use crate::damage::Damage;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::paint::chrome::Chrome;

    let mut h = Harness::mono(UVec2::new(100, 100));
    let frame = |h: &mut Harness, duplicate: bool, red: f32| {
        let report = h.frame_recorded(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("moving"))
                    .size(10.0)
                    .chrome(Chrome::new(RgbaF32::srgb(red, 0.0, 0.0)))
                    .show(ui);
                Button::new().id(WidgetId::from_hash("dup")).show(ui);
                if duplicate {
                    Button::new().id(WidgetId::from_hash("dup")).show(ui);
                }
            });
        });
        report.plan.map(|plan| plan.damage)
    };
    frame(&mut h, false, 0.1);
    assert!(matches!(
        frame(&mut h, false, 0.2),
        Some(Damage::Partial(_))
    ));
    for red in [0.3, 0.4] {
        assert_eq!(frame(&mut h, true, red), Some(Damage::Full), "outlined");
    }
    assert_eq!(frame(&mut h, false, 0.5), Some(Damage::Full), "cleared");
    assert!(matches!(
        frame(&mut h, false, 0.6),
        Some(Damage::Partial(_))
    ));
}

/// Under a panned and zoomed panel the outline follows where the node paints: canvas translate
/// (30, 20), scale 0.5, 40 px blocks at (10, 10) and (60, 10) land at (35, 25) and (60, 25), 20 px
/// square.
#[test]
fn a_collision_under_a_transform_is_outlined_where_it_paints() {
    use crate::primitives::geometry::translate_scale::TranslateScale;
    use crate::primitives::layout::sizing::SizeSpec;

    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .transform(TranslateScale::new(Vec2::new(30.0, 20.0), 0.5))
            .show(ui, |ui| {
                for x in [10.0, 60.0] {
                    Block::new()
                        .id(WidgetId::from_hash("dup"))
                        .at((x, 10.0))
                        .size(40.0)
                        .show(ui);
                }
            });
    });
    let mut outlines = collision_outlines(h.frames());
    outlines.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    assert_eq!(
        outlines,
        [
            Rect::new(35.0, 25.0, 20.0, 20.0),
            Rect::new(60.0, 25.0, 20.0, 20.0)
        ],
    );
}

/// An explicit id is per-layer: `Main` and `Popup` keep their own and the pair records each
/// endpoint's layer.
#[test]
fn cross_layer_explicit_widget_id_collision_resolves_per_layer() {
    let mut h = Harness::mono(SURFACE);
    record_cross_layer_duplicate_ids(&mut h);
    assert_eq!(
        h.shown().explicit_id_collision_count(),
        1,
        "expected one collision pair across Main + Popup",
    );
    let pair = h.ui().forest.collisions[0];
    assert_eq!(
        pair.first.plane.layer,
        Layer::Main,
        "first occurrence should be in Main, got {:?}",
        pair.first.plane.layer,
    );
    assert_eq!(
        pair.second.plane.layer,
        Layer::Popup,
        "second occurrence should be in Popup, got {:?}",
        pair.second.plane.layer,
    );
}

#[test]
fn cross_layer_duplicate_widget_ids_are_outlined_per_layer() {
    let mut h = Harness::mono(SURFACE);
    record_cross_layer_duplicate_ids(&mut h);
    let pair = h.ui().forest.collisions[0];
    let main_rect = h.ui().input.arranged.layout[Plane::MAIN].rect[pair.first.node.idx()];
    let popup_rect =
        h.ui().input.arranged.layout[Plane::base(Layer::Popup)].rect[pair.second.node.idx()];
    let outlines = collision_outlines(h.frames());
    assert_eq!(
        outlines,
        [main_rect, popup_rect],
        "one outline per layer, each on its own copy's rect",
    );
}

#[test]
fn layout_outputs_stay_isolated_per_layer_across_cache_hits() {
    let mut h = Harness::new(SURFACE);
    let main_id = WidgetId::from_hash("layer-output-main");
    let popup_id = WidgetId::from_hash("layer-output-popup");

    let mut record = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("layer-output-main-root"))
            .show(ui, |ui| {
                Button::new()
                    .id(main_id)
                    .label("main layer")
                    .size((40.0, 20.0))
                    .show(ui);
            });
        ui.layer(Layer::Popup).at(Vec2::new(80.0, 60.0)).show(|ui| {
            Button::new()
                .id(popup_id)
                .label("popup layer")
                .size((70.0, 30.0))
                .show(ui);
        });
    };
    let node_for = |h: &Harness, layer: Layer, id: WidgetId| {
        let at = h.node_of(id).expect("recorded");
        assert_eq!(at.plane.layer, layer);
        at.node
    };

    h.frame(&mut record);
    let main_node = node_for(&h, Layer::Main, main_id);
    let popup_node = node_for(&h, Layer::Popup, popup_id);
    let cold_main = h.ui().input.arranged.layout[Plane::MAIN].rect[main_node.idx()];
    let cold_popup = h.ui().input.arranged.layout[Plane::base(Layer::Popup)].rect[popup_node.idx()];
    assert_eq!(cold_main, Rect::new(0.0, 0.0, 40.0, 20.0));
    assert_eq!(cold_popup, Rect::new(80.0, 60.0, 70.0, 30.0));

    let main_span = h.ui().input.arranged.layout[Plane::MAIN].text_spans[main_node.idx()];
    let popup_span =
        h.ui().input.arranged.layout[Plane::base(Layer::Popup)].text_spans[popup_node.idx()];
    assert_eq!(main_span, Span::new(0, 1));
    assert_eq!(popup_span, Span::new(0, 1));
    assert_eq!(
        h.ui().input.arranged.layout[Plane::MAIN].text_shapes.len(),
        1
    );
    assert_eq!(
        h.ui().input.arranged.layout[Plane::base(Layer::Popup)]
            .text_shapes
            .len(),
        1
    );
    let cold_main_key =
        h.ui().input.arranged.layout[Plane::MAIN].text_shapes[main_span.start as usize].key;
    let cold_popup_key = h.ui().input.arranged.layout[Plane::base(Layer::Popup)].text_shapes
        [popup_span.start as usize]
        .key;
    assert_ne!(cold_main_key, cold_popup_key);

    h.frames_mut().layout_mut().forget_last_run();
    h.frame(&mut record);
    assert!(
        !h.frames().layout().cache_hits().is_empty(),
        "warm frame must exercise measure-cache restoration",
    );
    let main_node = node_for(&h, Layer::Main, main_id);
    let popup_node = node_for(&h, Layer::Popup, popup_id);
    assert_eq!(
        h.ui().input.arranged.layout[Plane::MAIN].rect[main_node.idx()],
        cold_main
    );
    assert_eq!(
        h.ui().input.arranged.layout[Plane::base(Layer::Popup)].rect[popup_node.idx()],
        cold_popup
    );
    assert_eq!(
        h.ui().input.arranged.layout[Plane::MAIN].text_shapes[main_span.start as usize].key,
        cold_main_key,
    );
    assert_eq!(
        h.ui().input.arranged.layout[Plane::base(Layer::Popup)].text_shapes
            [popup_span.start as usize]
            .key,
        cold_popup_key,
    );
}

/// The encoder-direct overlay path leaves `Layer::Debug` empty.
#[test]
fn collisions_do_not_record_into_debug_layer() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    assert!(
        !h.ui().settings().debug_overlay.frame_stats,
        "test relies on frame_stats off — Debug should otherwise stay empty",
    );
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Button::new().id(WidgetId::from_hash("dup")).show(ui);
            Button::new().id(WidgetId::from_hash("dup")).show(ui);
        });
    });
    assert_eq!(h.shown().explicit_id_collision_count(), 1);
    assert_eq!(
        h.ui().forest.trees[Plane::base(Layer::Debug)].records.len(),
        0,
        "encoder-direct overlay path must not record nodes into Layer::Debug",
    );
}

/// Auto ids (call-site hash) disambiguate silently when one site fires more than once per frame.
#[test]
fn auto_id_collisions_disambiguate() {
    fn chip(ui: &mut Ui) {
        Block::new().auto_id().show(ui);
    }
    let mut h = Harness::mono(UVec2::new(100, 100));
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            chip(ui);
            chip(ui);
            chip(ui);
        });
    });
    // Synthetic viewport root + 1 panel + 3 chips = 5 distinct ids, no panic.
    assert_eq!(h.ui().forest.trees[Plane::MAIN].records.len(), 5);
}

/// Siblings salted `(0, 1)` and `1` are two widgets: each keeps the id its salt derives, and no
/// collision is reported.
#[test]
fn salts_that_differ_in_a_leading_zero_do_not_collide() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    let parent = WidgetId::from_hash("parent");
    h.frame(|ui| {
        Panel::hstack().id(parent).show(ui, |ui| {
            Block::new().id_salt((0u32, 1u32)).show(ui);
            Block::new().id_salt(1u32).show(ui);
        });
    });
    assert_eq!(h.shown().explicit_id_collision_count(), 0);
    for id in [WidgetId::from_hash((0u32, 1u32)), WidgetId::from_hash(1u32)] {
        assert!(h.layout_rect(parent.with(id)).is_some(), "{id:?} recorded");
    }
}

#[test]
fn state_map_persists_and_evicts_with_recorded_ids() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    let id_a = WidgetId::from_hash("a");
    let id_b = WidgetId::from_hash("b");

    h.frame(|ui| {
        Block::new().id(WidgetId::from_hash("a")).show(ui);
        Block::new().id(WidgetId::from_hash("b")).show(ui);
        ui.with_state::<u32, _>(id_a, |_, s| *s = 11);
        ui.with_state::<u32, _>(id_b, |_, s| *s = 22);
    });
    let a = h.frame_value(|ui| {
        Block::new().id(WidgetId::from_hash("a")).show(ui);
        // Reading state during recording touches the row while its widget is still seen.
        ui.with_state::<u32, _>(id_a, |_, n| *n)
    });
    assert_eq!(a, 11);
    let b = h.frame_value(|ui| {
        Block::new().id(WidgetId::from_hash("b")).show(ui);
        ui.with_state::<u32, _>(id_b, |_, n| *n)
    });
    assert_eq!(
        b, 0,
        "B was unrecorded last frame; its row should have been swept",
    );
}

/// Two siblings of one call site, or of one salt, that both resolve before either records
/// (`.state(ui)` on each, then show) get distinct ids in either record order, instead of the second
/// hitting the duplicate-record panic. The salted pair is reported.
#[test]
fn two_widgets_resolved_before_recording_get_distinct_ids() {
    use crate::widget_core::widget::Widget;

    for salted in [false, true] {
        for reversed in [false, true] {
            let label = format!("salted {salted}, reversed {reversed}");
            let mut h = Harness::mono(SURFACE);
            let ids = h.frame_value(|ui| {
                let make = || {
                    let widget = Widget::leaf().auto_id();
                    if salted {
                        widget.id_salt("twin")
                    } else {
                        widget
                    }
                };
                let mut twins = [make(), make()];
                let ids = twins.each_mut().map(|twin| twin.resolve(ui));
                if reversed {
                    twins.reverse();
                }
                for twin in twins {
                    twin.record(ui, None, |_| {});
                }
                ids
            });
            assert_eq!(ids[1], ids[0].with(1), "{label}: positional");
            for id in ids {
                assert!(h.layout_rect(id).is_some(), "{label}: {id:?} recorded");
            }
            assert_eq!(
                h.ui().forest.collisions.len(),
                usize::from(salted),
                "{label}: collisions"
            );
        }
    }
}
