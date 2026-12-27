use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};

fn build_two_gesture_targets(ui: &mut Ui) {
    Panel::hstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            for name in ["a", "b"] {
                Panel::zstack()
                    .id(WidgetId::from_hash(name))
                    .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                    .sense(Sense::SCROLL | Sense::PINCH)
                    .show(ui, |_| {});
            }
        });
}

fn route_across_two_targets(second_delta: bool) -> [ScrollDelta; 2] {
    let surface = UVec2::new(200, 100);
    let mut h = Harness::mono(surface);
    h.frame(build_two_gesture_targets);

    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(2.0, 3.0));
    h.hover(Vec2::new(150.0, 50.0));
    if second_delta {
        h.on_input(InputEvent::Scroll(WheelDelta::notches(Vec2::new(4.0, 5.0))));
    }

    h.frame_value(|ui| {
        build_two_gesture_targets(ui);
        [
            ui.response_for(WidgetId::from_hash("a")).scroll,
            ui.response_for(WidgetId::from_hash("b")).scroll,
        ]
    })
}

#[test]
fn scroll_deltas_stay_with_their_event_time_targets() {
    let without_second = route_across_two_targets(false);
    assert_eq!(
        without_second,
        [
            ScrollDelta {
                wheel: WheelDelta::pixels(Vec2::new(2.0, 3.0)),
                ..ScrollDelta::default()
            },
            ScrollDelta::default(),
        ],
        "moving to B must not reassign A's earlier delta",
    );

    let with_second = route_across_two_targets(true);
    assert_eq!(
        with_second,
        [
            ScrollDelta {
                wheel: WheelDelta::pixels(Vec2::new(2.0, 3.0)),
                ..ScrollDelta::default()
            },
            ScrollDelta {
                wheel: WheelDelta::notches(Vec2::new(4.0, 5.0)),
                ..ScrollDelta::default()
            },
        ],
        "each target must receive only the deltas that arrived over it",
    );
}

#[test]
fn pointer_leave_after_scroll_keeps_the_pending_target_delta() {
    let surface = UVec2::new(200, 100);
    let mut h = Harness::mono(surface);
    h.frame(build_two_gesture_targets);
    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(7.0, 11.0));
    h.pointer_left();

    let mut observed = ScrollDelta::default();
    h.step(|ui| {
        build_two_gesture_targets(ui);
        observed = ui.response_for(WidgetId::from_hash("a")).scroll;
    });
    assert_eq!(
        observed,
        ScrollDelta {
            wheel: WheelDelta::pixels(Vec2::new(7.0, 11.0)),
            ..ScrollDelta::default()
        },
    );
}

#[test]
fn pinch_products_accumulate_independently_per_event_time_target() {
    let surface = UVec2::new(200, 100);
    let mut h = Harness::mono(surface);
    h.frame(build_two_gesture_targets);
    h.pinch(Vec2::new(50.0, 50.0), ZoomFactor::new(1.1).unwrap());
    h.on_input(InputEvent::Pinch(ZoomFactor::new(1.05).unwrap()));
    h.pinch(Vec2::new(150.0, 50.0), ZoomFactor::new(0.5).unwrap());

    let [a, b] = h.frame_value(|ui| {
        build_two_gesture_targets(ui);
        [
            ui.response_for(WidgetId::from_hash("a")).scroll.zoom.get(),
            ui.response_for(WidgetId::from_hash("b")).scroll.zoom.get(),
        ]
    });
    // `combine` multiplies in f64 and rounds the product once, back to f32.
    assert_eq!(
        a,
        (f64::from(1.1f32) * f64::from(1.05f32)) as f32,
        "A product"
    );
    assert_eq!(b, 0.5, "B product");
}

#[test]
fn nested_scroll_panels_route_to_innermost_under_pointer() {
    let surface = UVec2::new(300, 300);
    let mut h = Harness::mono(surface);
    let build = |ui: &mut Ui| {
        Panel::zstack()
            .id(WidgetId::from_hash("outer"))
            .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
            .sense(Sense::SCROLL)
            .show(ui, |ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("inner"))
                    .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                    .sense(Sense::SCROLL)
                    .show(ui, |_| {});
            });
    };
    h.frame(build);
    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(0.0, 5.0));
    let inner_id = WidgetId::from_hash("inner");
    let outer_id = WidgetId::from_hash("outer");
    let [inner_d, outer_d] = h.frame_value(|ui| {
        build(ui);
        [
            ui.input().scroll_delta_for(inner_id).wheel.pixels,
            ui.input().scroll_delta_for(outer_id).wheel.pixels,
        ]
    });
    assert_eq!(inner_d, Vec2::new(0.0, 5.0));
    assert_eq!(outer_d, Vec2::ZERO);
}

#[test]
fn scroll_delta_zero_for_non_target() {
    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let scroller = WidgetId::from_hash("scroller");
    let other = WidgetId::from_hash("other");
    let build = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            for id in [scroller, other] {
                Panel::zstack()
                    .id(id)
                    .size((Sizing::fixed(100.0), Sizing::fixed(200.0)))
                    .sense(Sense::SCROLL)
                    .show(ui, |_| {});
            }
        });
    };
    h.frame(build);
    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(0.0, 9.0));
    let [target, bystander] = h.frame_value(|ui| {
        build(ui);
        [
            ui.input().scroll_delta_for(scroller).wheel.pixels,
            ui.input().scroll_delta_for(other).wheel.pixels,
        ]
    });
    assert_eq!(target, Vec2::new(0.0, 9.0), "the widget under the pointer");
    assert_eq!(bystander, Vec2::ZERO, "a recorded widget beside it");
}

#[test]
fn pointer_left_clears_scroll_target() {
    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let build = |ui: &mut Ui| {
        Panel::zstack()
            .id(WidgetId::from_hash("scroller"))
            .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
            .sense(Sense::SCROLL)
            .show(ui, |_| {});
    };
    h.frame(build);
    h.hover(Vec2::new(50.0, 50.0));
    h.pointer_left();
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 5.0))));
    let id = WidgetId::from_hash("scroller");
    let d = h.frame_value(|ui| {
        build(ui);
        ui.input().scroll_delta_for(id).wheel.pixels
    });
    assert_eq!(
        d,
        Vec2::ZERO,
        "PointerLeft drops scroll target so the delta is unclaimed",
    );
}

#[test]
fn scroll_over_inert_area_is_not_delivered_to_a_later_target() {
    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let id = WidgetId::from_hash("scroller");
    let build = |ui: &mut Ui| {
        Panel::zstack()
            .id(id)
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .sense(Sense::SCROLL)
            .show(ui, |_| {});
    };
    h.frame(build);

    let scroll = h.scroll_pixels(Vec2::new(150.0, 150.0), Vec2::new(0.0, 12.0));
    assert!(
        !scroll.repaint_requested,
        "scroll with no current target must be discarded",
    );
    h.hover(Vec2::new(50.0, 50.0));

    let delivered = h.frame_value(|ui| {
        build(ui);
        ui.input().scroll_delta_for(id).wheel.pixels
    });
    assert_eq!(
        delivered,
        Vec2::ZERO,
        "a later scroll target must not receive an earlier inert-area event",
    );
}

/// A `Sense::SCROLL`-only widget gets `scroll_delta` for wheel/pinch-pan but a `1.0` `zoom_factor` for pinch: the routing bits are independent. `response_for` runs inside the record closure, as `post_record` clears the target-delta rows.
#[test]
fn sense_scroll_routes_scroll_but_not_pinch() {
    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let id = WidgetId::from_hash("scroll_only");
    let build = |ui: &mut Ui| {
        Panel::zstack()
            .id(id)
            .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
            .sense(Sense::SCROLL)
            .show(ui, |_| {});
    };
    h.frame(build);
    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(0.0, 9.0));
    h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()));
    let scroll = h.frame_value(|ui| {
        build(ui);
        ui.response_for(id).scroll
    });
    assert_eq!(
        scroll.wheel.pixels,
        Vec2::new(0.0, 9.0),
        "Sense::SCROLL must receive wheel/touchpad scroll deltas",
    );
    assert_eq!(
        scroll.zoom,
        ZoomFactor::ONE,
        "Sense::SCROLL alone (no PINCH) must NOT receive pinch",
    );
}

/// A `Sense::PINCH`-only widget gets `zoom_factor` for pinch but `Vec2::ZERO` `scroll_delta` for wheel.
#[test]
fn sense_pinch_routes_pinch_but_not_scroll() {
    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let id = WidgetId::from_hash("pinch_only");
    let build = |ui: &mut Ui| {
        Panel::zstack()
            .id(id)
            .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
            .sense(Sense::PINCH)
            .show(ui, |_| {});
    };
    h.frame(build);
    h.scroll_pixels(Vec2::new(50.0, 50.0), Vec2::new(0.0, 9.0));
    h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()));
    let scroll = h.frame_value(|ui| {
        build(ui);
        ui.response_for(id).scroll
    });
    assert_eq!(
        scroll.wheel.pixels,
        Vec2::ZERO,
        "Sense::PINCH alone (no SCROLL) must NOT receive wheel/touchpad \
         scroll deltas",
    );
    assert_eq!(
        scroll.zoom.get(),
        1.5,
        "Sense::PINCH must receive pinch zoom factor",
    );
}
