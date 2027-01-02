use glam::{UVec2, Vec2};

use palantir_core::internals::{Edge, PointerInput};
use palantir_core::parts::MAX_HELD;
use palantir_core::{
    Click, Configure, InputEvent, Key, Modifiers, PointerButton, PointerKind, Ui, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::Button;

const BUTTON: WidgetId = WidgetId::named("edged");

const ON_BUTTON: Vec2 = Vec2::new(10.0, 10.0);

/// A button that has the focus, under the pointer, and a row for Escape.
fn build(ui: &mut Ui<()>) {
    Button::unlabeled().id(BUTTON).size(40.0).show(ui);
    ui.on_key(Key::Escape, |_| ());
}

fn shown() -> Harness<()> {
    let mut h = Harness::acting(UVec2::new(100, 100));
    h.frame(build);
    h.hover(ON_BUTTON);
    h.ui_mut().focus(BUTTON);
    h.frame(build);
    h
}

const fn press(button: PointerButton) -> InputEvent<'static> {
    InputEvent::PointerPressed {
        button,
        kind: PointerKind::Mouse,
    }
}

/// The `count`th press or click of the button, at the window's corner, where its own space begins.
const fn nth(count: u8) -> Click {
    Click {
        count,
        at: ON_BUTTON,
        local: ON_BUTTON,
        mods: Modifiers::NONE,
    }
}

fn names(h: &Harness<()>) -> Vec<Result<Key, PointerInput>> {
    h.ui()
        .input()
        .edges
        .order()
        .map(|edge| match edge {
            Edge::Key(press) => Ok(press.key),
            Edge::Pointer(_, input) => Err(input),
            other => panic!("{other:?} is no key and no press"),
        })
        .collect()
}

/// A key and a press of one frame keep the order they came in, either way round.
#[test]
fn a_key_and_a_press_of_one_frame_keep_their_order() {
    let down = press(PointerButton::Right);
    let key = InputEvent::key_down(Key::Escape);
    let pressed = PointerInput::Press(PointerButton::Right, nth(1));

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
            PointerInput::Press(PointerButton::Left, nth(1)),
            PointerInput::Click(PointerButton::Left, nth(1)),
            PointerInput::Press(PointerButton::Left, nth(2)),
            PointerInput::Click(PointerButton::Left, nth(2)),
        ]
        .map(|input| Edge::Pointer(BUTTON, input))
    );
}
