//! The gestures the harness synthesizes, and the routing each depends on.

use crate::host::harness::tests::support::{self, INSIDE, OUTSIDE, SURFACE};
use crate::host::harness::*;
use crate::input::capture::DRAG_THRESHOLD;
use crate::input::test_internals::Heard;
use crate::input::test_internals::listen;
use crate::internals::panic_probe;
use crate::primitives::input::interaction::drag::DragPhase;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;

#[test]
fn drag_to_latches_past_the_threshold_and_panics_under_it() {
    let mut harness = Harness::acting(SURFACE);
    harness.prime(2, support::heard);

    harness.press(INSIDE, PointerButton::Left);
    let latch = harness.drag_to(INSIDE + Vec2::new(DRAG_THRESHOLD + 1.0, 0.0));
    // The move helpers return `on_input`'s own `InputDelta`, so the repaint hint needs no raw door;
    // a latching drag is the "state the next frame has to show" case.
    assert!(
        latch.repaint_requested,
        "the latching move must report a repaint, same as on_input would",
    );
    let latched = [
        Heard::Press(PointerButton::Left, 1),
        Heard::Drag(
            PointerButton::Left,
            DragPhase::Started,
            Vec2::new(DRAG_THRESHOLD + 1.0, 0.0),
        ),
    ];
    assert_eq!(harness.acts(support::heard), latched);
    harness.release(PointerButton::Left);
    // The release's own frame, or the next move would wait for it.
    harness.frame(support::heard);

    // The value is the event's, not a stub: leaving the button crosses a hover boundary and repaints,
    // a second move over bare surface crosses nothing and doesn't.
    assert!(
        harness.hover(OUTSIDE).repaint_requested,
        "leaving the button is a hover crossing",
    );
    assert!(
        !harness.hover(OUTSIDE + Vec2::splat(1.0)).repaint_requested,
        "a second move over bare surface crosses nothing",
    );

    // Sub-threshold travel must panic, not quietly fail to latch.
    panic_probe::assert_panics_with("drag threshold; no drag would start", || {
        let mut harness = Harness::mono(SURFACE);
        harness.prime(2, support::button);
        harness.press(INSIDE, PointerButton::Left);
        harness.drag_to(INSIDE + Vec2::new(DRAG_THRESHOLD - 1.0, 0.0));
    });
    panic_probe::assert_panics_with("drag_to needs a press first", || {
        Harness::mono(SURFACE).drag_to(INSIDE);
    });

    // A raw press latches the same origin as `press` (it reads the pointer back out of
    // `Input`), so a press separated from its move still arms the threshold check.
    let mut split = Harness::acting(SURFACE);
    split.prime(2, support::heard);
    split.hover(INSIDE);
    assert!(
        split
            .on_input(InputEvent::PointerPressed {
                button: PointerButton::Left,
                kind: PointerKind::Mouse
            })
            .repaint_requested,
        "a press latching on the button is a repaint",
    );
    split.drag_to(INSIDE + Vec2::new(DRAG_THRESHOLD + 1.0, 0.0));
    assert_eq!(
        split.acts(support::heard),
        latched,
        "move-then-press arms drag_to exactly as press does",
    );

    // A press behind a move that waits goes down where that move ends: at `aside`, after a click at
    // INSIDE whose release holds the move back.
    let aside = INSIDE + Vec2::new(20.0, 0.0);
    let waiting = || {
        let mut harness = Harness::mono(SURFACE);
        harness.prime(2, support::button);
        harness.click(INSIDE);
        harness.press(aside, PointerButton::Left);
        assert!(harness.ui().input().has_held_input());
        harness
    };
    waiting().drag_to(INSIDE);
    panic_probe::assert_panics_with("drag threshold; no drag would start", || {
        waiting().drag_to(aside + Vec2::new(1.0, 0.0));
    });
    panic_probe::assert_panics_with("drag_to needs a press on the window", || {
        let mut harness = waiting();
        harness.release(PointerButton::Left);
        harness.on_input(InputEvent::PointerLeft);
        harness.on_input(InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse,
        });
        harness.drag_to(INSIDE);
    });

    // Without a pointer position there is no origin to measure from, so
    // the threshold check must refuse rather than invent one.
    panic_probe::assert_panics_with("drag_to needs a press on the window", || {
        let mut harness = Harness::mono(SURFACE);
        harness.prime(2, support::button);
        harness.on_input(InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse,
        });
        harness.drag_to(INSIDE);
    });
}

#[test]
fn modifiers_are_sticky_until_set_back() {
    // `ModifiersChanged` carries a snapshot that persists, so every later key inherits it until
    // something sets it back.
    let ctrl = Modifiers::CTRL;
    let mut harness = Harness::mono(SURFACE);
    harness.frame(|_| {});

    // The set under test is `Input`'s, not a harness copy: a copy desyncs once one modifier goes
    // through `on_input`, and `hold_modifiers` would then suppress the emit that clears it.
    harness.hold_modifiers(ctrl);
    harness.key(Key::Char('b'));
    assert_eq!(
        harness.ui().input().peek_modifiers(),
        ctrl,
        "the key does not consume the chord",
    );

    harness.hold_modifiers(Modifiers::NONE);
    harness.key(Key::Char('c'));
    assert_eq!(
        harness.ui().input().peek_modifiers(),
        Modifiers::NONE,
        "…and it stays cleared once set back",
    );

    // Mixing the raw door with the helper stays coherent: the raw event moves the real set, so the
    // helper still sees a change and emits the clearing event instead of leaving ctrl held.
    harness.on_input(InputEvent::ModifiersChanged(ctrl));
    harness.hold_modifiers(Modifiers::NONE);
    assert_eq!(
        harness.ui().input().peek_modifiers(),
        Modifiers::NONE,
        "hold_modifiers clears a set the raw door installed",
    );
}

#[test]
fn typed_text_arrives_as_one_press_per_char() {
    // `type_text` emits the `KeyDown { Key::Char }` a real window produces, which is the only path
    // a field inserts from; a newline is Enter, and a control character no key types refuses
    // the text (`driver::play::typed_key` holds the whole map).
    // Each harness has a row for every key, or the text would have no one to go to.
    let keys = |ui: &mut Ui<Key>| ui.on_keys(|press| press.key);
    let typing = || {
        let mut harness = Harness::acting(SURFACE);
        harness.frame(keys);
        harness
    };
    let mut harness = typing();
    harness.type_text("hi\n");
    assert_eq!(
        harness.acts(keys),
        [Key::Char('h'), Key::Char('i'), Key::Enter]
    );
    panic_probe::assert_panics_with("is a control character no key types", || {
        Harness::mono(SURFACE).type_text("\u{1b}");
    });

    // Text alone never waits. Behind Enter it does, 2 events a character: 512 fill the 1024 that
    // wait, and the 513th finds no room.
    typing().type_text(&"b".repeat(2000));
    let mut full = typing();
    full.type_text(&format!("\n{}", "b".repeat(512)));
    assert_eq!(full.ui().input().held_input_room(), 0);
    panic_probe::assert_panics_with("finds no room behind the input that waits", || {
        typing().type_text(&format!("\n{}", "b".repeat(513)));
    });
}

#[test]
fn scroll_routes_to_whatever_the_pointer_moved_over() {
    // Scroll carries no position; the target is the last hover.
    let scroller = WidgetId::from_hash("scroller");
    let build = |ui: &mut Ui<Heard>| {
        let panel = Panel::hstack()
            .id(scroller)
            .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
            .sense(Sense::SCROLL)
            .show(ui, |_| {});
        listen(panel.response, ui);
    };
    let wheel = WheelDelta::notches(Vec2::new(0.0, 3.0));
    let turned = [Heard::Scroll(ScrollDelta {
        wheel,
        zoom: ZoomFactor::ONE,
    })];

    let mut harness = Harness::acting(SURFACE);
    harness.prime(2, build);

    harness.scroll(INSIDE, WheelDelta::notches(wheel.notches));
    assert_eq!(harness.acts(build), turned);
    harness.scroll(OUTSIDE, WheelDelta::notches(wheel.notches));
    assert_eq!(harness.acts(build), [], "bare surface");

    // The raw event aims at wherever the pointer was left, still OUTSIDE; only a hover re-aims it.
    harness.on_input(InputEvent::Scroll(wheel));
    assert_eq!(harness.acts(build), []);
    harness.hover(INSIDE);
    harness.on_input(InputEvent::Scroll(wheel));
    assert_eq!(harness.acts(build), turned);

    // Pinch routes by the same last-position rule; `pinch` returns the zoom's own delta, not the
    // positioning move's.
    let zoomer = WidgetId::from_hash("zoomer");
    let zoom_build = |ui: &mut Ui<Heard>| {
        let panel = Panel::hstack()
            .id(zoomer)
            .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
            .sense(Sense::PINCH)
            .show(ui, |_| {});
        listen(panel.response, ui);
    };
    let mut pinched = Harness::acting(SURFACE);
    pinched.prime(2, zoom_build);
    assert!(
        pinched
            .pinch(INSIDE, ZoomFactor::new(1.5).unwrap())
            .repaint_requested,
        "a pinch that lands on a zoom target wakes the next frame",
    );
    assert_eq!(
        pinched.acts(zoom_build),
        [Heard::Scroll(ScrollDelta {
            wheel: WheelDelta::ZERO,
            zoom: ZoomFactor::new(1.5).unwrap(),
        })]
    );
}

/// A finger's press travels farther than a mouse's before it is a drag: the 12.57 px its longest
/// measured tap travels leaves a finger's a click and makes a mouse's a drag. `drag_to` holds each
/// press to its own threshold.
#[test]
fn a_finger_travels_farther_than_a_mouse_before_it_drags() {
    for (kind, drags) in [(PointerKind::Mouse, true), (PointerKind::Touch, false)] {
        let mut harness = Harness::acting(SURFACE);
        harness.prime(2, support::heard);
        harness.hover(INSIDE);
        let button = PointerButton::Left;
        harness.on_input(InputEvent::PointerPressed { button, kind });
        assert_eq!(harness.acts(support::heard), [Heard::Press(button, 1)]);
        let near = INSIDE + Vec2::new(12.57, 0.0);
        let dragged = |phase| Heard::Drag(button, phase, near - INSIDE);
        harness.hover(near);
        let started = drags.then_some(dragged(DragPhase::Started));
        assert_eq!(harness.acts(support::heard), started.as_slice(), "{kind:?}");
        harness.release(button);
        let ended = if drags {
            dragged(DragPhase::Stopped)
        } else {
            Heard::Click(button, 1)
        };
        assert_eq!(harness.acts(support::heard), [ended], "{kind:?}");
    }
    panic_probe::assert_panics_with("under the 18 px drag threshold", || {
        let mut harness = Harness::mono(SURFACE);
        harness.prime(2, support::button);
        harness.hover(INSIDE);
        harness.on_input(InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Touch,
        });
        harness.drag_to(INSIDE + Vec2::new(12.57, 0.0));
    });
}
