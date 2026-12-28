use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::input::frame_edges::{Edge, PointerAround, PointerStep, StepKind};
use crate::input::input_queue::MAX_HELD;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;

fn button() -> WidgetId {
    WidgetId::from_hash("edged")
}

const ON_BUTTON: Vec2 = Vec2::new(10.0, 10.0);

/// A button that has the focus, under the pointer, and a row for Escape.
fn build(ui: &mut Ui<()>) {
    Button::new().id(button()).size(40.0).show(ui);
    ui.on_key(Key::Escape, |_| ());
}

fn shown() -> Harness<()> {
    let mut h = Harness::acting(UVec2::new(100, 100));
    h.frame(build);
    h.hover(ON_BUTTON);
    h.ui_mut().set_focus(button());
    h.frame(build);
    h
}

const fn press(button: PointerButton) -> InputEvent<'static> {
    InputEvent::PointerPressed {
        button,
        kind: PointerKind::Mouse,
    }
}

const fn left(id: WidgetId, kind: StepKind) -> Edge {
    Edge::Pointer(PointerStep {
        id,
        button: PointerButton::Left,
        kind,
        around: PointerAround {
            at: ON_BUTTON,
            over: Some(id),
            mods: Modifiers::NONE,
        },
    })
}

fn names(h: &Harness<()>) -> Vec<Result<Key, StepKind>> {
    h.ui()
        .input()
        .edges
        .order()
        .map(|edge| match edge {
            Edge::Key(press) => Ok(press.key),
            Edge::Pointer(step) => Err(step.kind),
            other => panic!("{other:?} is no key and no press"),
        })
        .collect()
}

/// A key and a press of one frame keep the order they came in, either way round.
#[test]
fn a_key_and_a_press_of_one_frame_keep_their_order() {
    let down = press(PointerButton::Right);
    let key = InputEvent::key_down(Key::Escape);
    let pressed = StepKind::Pressed { count: 1 };

    let mut h = shown();
    h.on_input(key);
    h.on_input(down);
    assert_eq!(names(&h), [Ok(Key::Escape), Err(pressed)]);

    let mut h = shown();
    h.on_input(down);
    h.on_input(key);
    assert_eq!(names(&h), [Err(pressed), Ok(Key::Escape)]);
}

/// A full queue flushes into one frame, which holds each edge of the two clicks it held, in order,
/// where a response shows the last alone.
#[test]
fn a_flush_of_two_clicks_gives_both() {
    let down = press(PointerButton::Left);
    let release = InputEvent::PointerReleased(PointerButton::Left);
    let mut h = shown();
    for event in [down, release, down, release] {
        h.on_input(event);
    }
    // The first press applied, three wait; what fills the queue is a release of no button held.
    for _ in 0..MAX_HELD - 3 {
        h.on_input(InputEvent::PointerReleased(PointerButton::Middle));
    }
    assert_eq!(h.ui().input().held_input_room(), 0);
    h.on_input(InputEvent::PointerReleased(PointerButton::Middle));

    let edges: Vec<Edge> = h.ui().input().edges.order().collect();
    assert_eq!(
        edges,
        [
            left(button(), StepKind::Pressed { count: 1 }),
            left(button(), StepKind::Clicked { count: 1 }),
            left(button(), StepKind::Pressed { count: 2 }),
            left(button(), StepKind::Clicked { count: 2 }),
        ]
    );
}
