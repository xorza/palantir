//! What a wheel or a pinch adds up to in one frame, and the payloads refused at the door.

use glam::Vec2;

use crate::input::Input;
use crate::input::frame_edges::Edge;
use crate::input::listens::suite_internals::NoOne;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::zoom_factor::ZoomFactor;

fn id() -> WidgetId {
    WidgetId::from_hash("scroll")
}

/// The input of a pointer over `id`, which takes the wheel and the pinch.
fn over(id: WidgetId) -> Input {
    let mut state = Input::shown();
    state.pointer.pos = Some(Vec2::new(7.0, 11.0));
    aim(&mut state, id);
    state
}

fn aim(state: &mut Input, id: WidgetId) {
    state.pointer.targets.scroll = ScrollTargets::both(id);
    state.pointer.targets.pinch = Some(id);
}

/// What the frame turned over each widget, in order.
fn turned(state: &Input) -> Vec<(WidgetId, ScrollDelta)> {
    state
        .edges
        .order()
        .map(|edge| match edge {
            Edge::Scroll(step) => (step.id, step.delta),
            edge => panic!("{edge:?} is no turn"),
        })
        .collect()
}

const fn pinch(factor: f32) -> InputEvent<'static> {
    InputEvent::Pinch(ZoomFactor::new(factor).unwrap())
}

/// A frame's turns over one widget are one edge: each unit of the wheel adds up apart, and pinches
/// multiply, in f64 and rounded once, back to f32.
#[test]
fn a_frames_turns_are_one_edge() {
    let mut state = over(id());
    state.feed(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 40.0))));
    state.feed(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        5.0, -10.0,
    ))));
    let notched = WheelDelta {
        notches: Vec2::new(0.0, 2.0),
        lines: Vec2::new(0.0, 6.0),
        pages: Vec2::new(0.0, 1.0),
        ..WheelDelta::ZERO
    };
    state.feed(InputEvent::Scroll(notched));
    state.feed(pinch(1.1));
    state.feed(pinch(1.05));
    let product = (f64::from(1.1f32) * f64::from(1.05f32)) as f32;
    let want = ScrollDelta {
        wheel: WheelDelta {
            pixels: Vec2::new(5.0, 30.0),
            ..notched
        },
        zoom: ZoomFactor::new(product).unwrap(),
    };
    assert_eq!(turned(&state), [(id(), want)]);
}

/// The frame's end drops its edges and keeps their room and the modifiers held.
#[test]
fn a_frames_end_drops_its_edges_and_keeps_their_room() {
    let mut state = over(id());
    state.feed(InputEvent::ModifiersChanged(Modifiers::SHIFT));
    let fill = |state: &mut Input, name: &str| {
        for idx in 0..8 {
            aim(state, WidgetId::from_hash((name, idx)));
            state.feed(InputEvent::Scroll(WheelDelta::pixels(Vec2::ONE)));
        }
        assert_eq!(turned(state).len(), 8);
        state.edges.capacity()
    };
    let capacity = fill(&mut state, "first");
    let _ = state.settle(&NoOne);
    assert_eq!(turned(&state), []);
    assert_eq!(state.peek_modifiers(), Modifiers::SHIFT);
    assert_eq!(fill(&mut state, "next"), capacity);
}

/// Every invalid scalar payload is refused at the door and never reaches retained state: NaN passes
/// `pan_delta.x != 0.0` and `f32::clamp`, and the poisoned offset later trips
/// `TranslateScale::new`'s finite assert; a pinch's factor is a `ZoomFactor`, valid by
/// construction. A refused event mutates nothing and asks for no frame.
#[test]
fn an_invalid_payload_is_refused_and_mutates_nothing() {
    let mut state = over(id());
    state.feed(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 5.0))));
    state.feed(pinch(1.5));
    let good = turned(&state);
    state.asks_frame = false;

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in [Vec2::new(bad, 0.0), Vec2::new(0.0, bad)] {
            for event in [
                InputEvent::Scroll(WheelDelta::pixels(axis)),
                InputEvent::Scroll(WheelDelta::notches(axis)),
                InputEvent::PointerMoved(axis),
            ] {
                assert!(!state.feed(event).repaint_requested, "{event:?}");
                assert!(!state.asks_frame, "{event:?}");
            }
        }
    }
    assert_eq!(turned(&state), good);
    assert_eq!(state.pointer.pos, Some(Vec2::new(7.0, 11.0)));
    assert_eq!(state.pointer.targets.scroll, ScrollTargets::both(id()));
}
