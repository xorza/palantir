use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;

/// What turned over the panel of a name.
type Turned = (&'static str, ScrollDelta);

fn turned(name: &'static str, wheel: WheelDelta) -> Turned {
    let zoom = ZoomFactor::ONE;
    (name, ScrollDelta { wheel, zoom })
}

fn pinched(name: &'static str, factor: f32) -> Turned {
    let zoom = ZoomFactor::new(factor).unwrap();
    let wheel = WheelDelta::ZERO;
    (name, ScrollDelta { wheel, zoom })
}

/// A square of `size` that tells what turns over it, around `inner`.
fn panel(
    ui: &mut Ui<Turned>,
    name: &'static str,
    size: f32,
    sense: Sense,
    inner: impl FnOnce(&mut Ui<Turned>),
) {
    Panel::zstack()
        .id(WidgetId::from_hash(name))
        .size(size)
        .sense(sense)
        .show(ui, inner)
        .response
        .on_scroll(ui, move |scroll| (name, scroll.delta));
}

/// Two 100 px squares side by side.
fn two(ui: &mut Ui<Turned>) {
    Panel::hstack().auto_id().show(ui, |ui| {
        for name in ["a", "b"] {
            panel(ui, name, 100.0, Sense::SCROLL | Sense::PINCH, |_| {});
        }
    });
}

const ON_A: Vec2 = Vec2::new(50.0, 50.0);
const ON_B: Vec2 = Vec2::new(150.0, 50.0);

/// A turn belongs to the widget it came over, wherever the pointer goes in the frame since, off the
/// surface too.
#[test]
fn a_turn_stays_with_the_widget_it_came_over() {
    let (first, second) = (Vec2::new(2.0, 3.0), Vec2::new(4.0, 5.0));
    let a = turned("a", WheelDelta::pixels(first));
    for (moves, want) in [
        (InputEvent::PointerMoved(ON_B), vec![a]),
        (InputEvent::PointerLeft, vec![a]),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 100));
        h.frame(two);
        h.scroll(ON_A, WheelDelta::pixels(first));
        h.on_input(moves);
        assert_eq!(h.acts(two), want, "{moves:?}");
        h.on_input(InputEvent::PointerMoved(ON_B));
        h.on_input(InputEvent::Scroll(WheelDelta::notches(second)));
        assert_eq!(h.acts(two), [turned("b", WheelDelta::notches(second))]);
    }
}

#[test]
fn pinch_products_accumulate_independently_per_event_time_target() {
    let mut h = Harness::acting(UVec2::new(200, 100));
    h.frame(two);
    h.pinch(ON_A, ZoomFactor::new(1.1).unwrap());
    h.on_input(InputEvent::Pinch(ZoomFactor::new(1.05).unwrap()));
    h.pinch(ON_B, ZoomFactor::new(0.5).unwrap());
    // `combine` multiplies in f64 and rounds the product once, back to f32.
    let product = (f64::from(1.1f32) * f64::from(1.05f32)) as f32;
    assert_eq!(h.acts(two), [pinched("a", product), pinched("b", 0.5)]);
}

/// The innermost panel under the pointer takes the wheel, the one around it none.
#[test]
fn nested_scroll_panels_route_to_innermost_under_pointer() {
    let nested = |ui: &mut Ui<Turned>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            panel(ui, "outer", 200.0, Sense::SCROLL, |ui| {
                panel(ui, "inner", 100.0, Sense::SCROLL, |_| {});
            });
        });
    };
    let mut h = Harness::acting(UVec2::new(300, 300));
    h.frame(nested);
    let by = Vec2::new(0.0, 5.0);
    for (at, name) in [(ON_A, "inner"), (Vec2::new(150.0, 150.0), "outer")] {
        h.scroll(at, WheelDelta::pixels(by));
        assert_eq!(h.acts(nested), [turned(name, WheelDelta::pixels(by))]);
    }
}

/// A turn over nothing that scrolls, or off the surface, asks for no frame and reaches no widget
/// the pointer comes over later.
#[test]
fn a_turn_over_nothing_is_gone() {
    let lone = |ui: &mut Ui<Turned>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            panel(ui, "scroller", 100.0, Sense::SCROLL, |_| {});
        });
    };
    let by = Vec2::new(0.0, 12.0);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.frame(lone);
    let beside = h.scroll(Vec2::new(150.0, 150.0), WheelDelta::pixels(by));
    assert!(!beside.repaint_requested);
    h.hover(ON_A);
    assert_eq!(h.acts(lone), []);

    h.pointer_left();
    h.frame(lone);
    let off = h.on_input(InputEvent::Scroll(WheelDelta::pixels(by)));
    assert!(!off.repaint_requested);
    assert_eq!(h.acts(lone), []);
}

/// `Sense::SCROLL` and `Sense::PINCH` route apart: a widget of one gets none of the other.
#[test]
fn scroll_and_pinch_route_apart() {
    let by = Vec2::new(0.0, 9.0);
    let wheel = turned("lone", WheelDelta::pixels(by));
    for (sense, want) in [
        (Sense::SCROLL, wheel),
        (Sense::PINCH, pinched("lone", 1.5)),
        (
            Sense::SCROLL | Sense::PINCH,
            (
                "lone",
                ScrollDelta {
                    zoom: ZoomFactor::new(1.5).unwrap(),
                    ..wheel.1
                },
            ),
        ),
    ] {
        let lone = |ui: &mut Ui<Turned>| panel(ui, "lone", 200.0, sense, |_| {});
        let mut h = Harness::acting(UVec2::new(200, 200));
        h.frame(lone);
        h.scroll(ON_A, WheelDelta::pixels(by));
        h.on_input(InputEvent::Pinch(ZoomFactor::new(1.5).unwrap()));
        assert_eq!(h.acts(lone), [want], "{sense:?}");
    }
}
