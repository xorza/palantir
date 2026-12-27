//! What starts a frame off every widget: an event a row waits for, and a level the last record
//! read.

use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::input::tests::{claiming, in_each_layer};
use crate::primitives::color::RgbaF32;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::ui::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;

const SURFACE: UVec2 = UVec2::new(200, 200);
const AT: Vec2 = Vec2::new(50.0, 50.0);

fn empty<A: 'static>(ui: &mut Ui<A>) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |_| {});
}

/// Over a surface with no widget, each pointer event starts a frame exactly where the last record
/// has a row of its flag, and reaches that row whole; the flags are apart, scroll and pinch among
/// them.
#[test]
fn a_pointer_event_starts_a_frame_where_a_row_waits_for_it() {
    let button = PointerButton::Left;
    let wheel = WheelDelta {
        notches: Vec2::new(0.0, 1.0),
        lines: Vec2::new(0.0, 3.0),
        pages: Vec2::new(2.0, 0.0),
        pixels: Vec2::new(0.0, 7.0),
    };
    let factor = ZoomFactor::new(1.25).unwrap();
    let steps = [
        (
            PointerWake::MOVE,
            InputEvent::PointerMoved(AT),
            PointerEvent::Moved(AT),
        ),
        (
            PointerWake::BUTTONS,
            InputEvent::PointerPressed {
                button,
                kind: PointerKind::Mouse,
            },
            PointerEvent::Pressed { pos: AT, button },
        ),
        (
            PointerWake::BUTTONS,
            InputEvent::PointerReleased(button),
            PointerEvent::Released { pos: AT, button },
        ),
        (
            PointerWake::SCROLL,
            InputEvent::Scroll(wheel),
            PointerEvent::Scroll {
                pos: AT,
                delta: wheel,
            },
        ),
        (
            PointerWake::PINCH,
            InputEvent::Pinch(factor),
            PointerEvent::Pinch { pos: AT, factor },
        ),
    ];
    for wake in [
        PointerWake::NONE,
        PointerWake::MOVE,
        PointerWake::BUTTONS,
        PointerWake::SCROLL,
        PointerWake::PINCH,
        PointerWake::SCROLL | PointerWake::PINCH,
    ] {
        let rows = |ui: &mut Ui<PointerEvent>| {
            empty(ui);
            if !wake.is_empty() {
                ui.on_pointer(wake, |event| event);
            }
        };
        let mut h = Harness::acting(SURFACE);
        h.frame(rows);
        for (flag, input, heard) in steps {
            let waits = wake.contains(flag);
            assert_eq!(
                h.on_input(input).repaint_requested,
                waits,
                "{input:?} under {wake:?}"
            );
            assert_eq!(
                h.acts(rows),
                waits.then_some(heard).into_iter().collect::<Vec<_>>()
            );
        }
        h.frame(empty);
        assert!(!h.press(AT, button).repaint_requested, "no row anymore");
    }
}

/// Reading `Window::pointer_pos` in a record wakes a frame on each move; a record that stops
/// reading drops the wake.
#[test]
fn a_read_of_the_pointers_place_wakes_on_its_moves() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        empty(ui);
        ui.pointer_pos();
    });
    assert!(h.hover(AT).repaint_requested);
    h.frame(empty);
    assert!(!h.hover(AT + Vec2::X).repaint_requested);
}

#[test]
fn modifiers_read_keeps_alt_ctrl_visual_reactive_through_release() {
    fn visual(ui: &mut Ui<Infallible>, painted: &mut RgbaF32) {
        let modifiers = ui.modifiers();
        let color = if modifiers.contains(Modifiers::ALT) && modifiers.contains(Modifiers::CTRL) {
            RgbaF32::WHITE
        } else if modifiers.contains(Modifiers::ALT) {
            RgbaF32::srgb(1.0, 0.0, 0.0)
        } else if modifiers.contains(Modifiers::CTRL) {
            RgbaF32::srgb(0.0, 0.0, 1.0)
        } else {
            RgbaF32::BLACK
        };
        *painted = color;
        Block::new()
            .id(WidgetId::from_hash("modifier-visual"))
            .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
            .chrome(Chrome::new(color))
            .show(ui);
    }

    let surface = UVec2::new(200, 200);
    let mut h = Harness::mono(surface);
    let mut painted = RgbaF32::TRANSPARENT;
    h.frame(|ui| visual(ui, &mut painted));
    assert_eq!(painted, RgbaF32::BLACK);

    let states = [
        (Modifiers::ALT, RgbaF32::srgb(1.0, 0.0, 0.0)),
        (Modifiers::ALT | Modifiers::CTRL, RgbaF32::WHITE),
        (Modifiers::CTRL, RgbaF32::srgb(0.0, 0.0, 1.0)),
        (Modifiers::NONE, RgbaF32::BLACK),
    ];
    for (modifiers, expected) in states {
        let delta = h.on_input(InputEvent::ModifiersChanged(modifiers));
        assert!(
            delta.repaint_requested,
            "modifier-dependent paint must wake on every press and release",
        );
        h.frame(|ui| visual(ui, &mut painted));
        assert_eq!(painted, expected);
    }
}

/// Alt+Escape is not the bare Escape a row waits for (Alt, as Ctrl is the command key on macOS).
#[test]
fn a_chord_wakes_only_its_own_row() {
    let rows = |ui: &mut Ui<()>| ui.on_shortcut(Key::Escape, |_| ());
    let mut h = Harness::acting(SURFACE);
    h.frame(rows);
    assert!(!h.key_down(Key::Enter).repaint_requested);
    h.hold_modifiers(Modifiers::ALT);
    assert!(!h.key_down(Key::Escape).repaint_requested);
    h.hold_modifiers(Modifiers::NONE);
    assert!(h.key_down(Key::Escape).repaint_requested);
}

/// A row for each layer that hears a press.
fn press_rows(ui: &mut Ui<Layer>) {
    in_each_layer(ui, |ui, layer| {
        ui.on_pointer(PointerWake::BUTTONS, move |_| layer);
    });
}

/// The rows of the pointer are cut off by layer as the keyboard's are: an overlay's claim silences
/// those strictly below it while it is recorded, and a plain layer or one that is gone silences
/// none. A `Modal` claims its layer.
#[test]
fn a_claim_silences_the_pointer_rows_strictly_below_it() {
    type Scene = fn(&mut Ui<Layer>);

    let all = [Layer::Main, Layer::Popup, Layer::Modal, Layer::Tooltip];
    let popup = |ui: &mut Ui<Layer>| {
        ui.layer(Layer::Popup).show(|ui| {
            claiming(
                Block::new()
                    .id(WidgetId::from_hash("overlay"))
                    .size((Sizing::fixed(20.0), Sizing::fixed(20.0))),
            )
            .show(ui);
        });
    };
    let mut h = Harness::acting(SURFACE);
    let scenes: [(Scene, &[Layer]); 4] = [
        (popup, &all[1..]),
        (
            |ui| {
                Modal::new().show(ui, |_| {});
            },
            &all[2..],
        ),
        (|ui| ui.layer(Layer::Modal).show(empty), &all[..]),
        (empty, &all[..]),
    ];
    for (scene, heard) in scenes {
        let scene = |ui: &mut Ui<Layer>| {
            scene(ui);
            press_rows(ui);
        };
        h.frame(scene);
        h.press(AT, PointerButton::Left);
        assert_eq!(h.acts(scene), heard);
        h.release(PointerButton::Left);
        h.acts(scene);
    }
}

/// `peek_*` reads the same value as its watching twin without the wake.
#[test]
fn peeks_return_the_watched_value_without_asserting_the_watch() {
    let surface = UVec2::new(200, 200);
    let at = Vec2::new(50.0, 50.0);

    let mut watched = Harness::mono(surface);
    watched.frame(|ui| {
        empty(ui);
        let _ = ui.pointer_pos();
        let _ = ui.modifiers();
    });
    let mut peeked = Harness::mono(surface);
    peeked.frame(|ui| {
        empty(ui);
        let _ = ui.input().peek_pointer_pos();
        let _ = ui.input().peek_modifiers();
    });

    for ui in [&mut watched, &mut peeked] {
        ui.hover(at);
    }
    assert!(
        watched
            .on_input(InputEvent::PointerMoved(Vec2::new(60.0, 50.0)))
            .repaint_requested,
        "pointer_pos watches MOVE",
    );
    assert!(
        !peeked
            .on_input(InputEvent::PointerMoved(Vec2::new(60.0, 50.0)))
            .repaint_requested,
        "peek_pointer_pos must not",
    );

    let mods = Modifiers::SHIFT;
    assert!(
        watched
            .on_input(InputEvent::ModifiersChanged(mods))
            .repaint_requested,
        "modifiers watches MODIFIER",
    );
    assert!(
        !peeked
            .on_input(InputEvent::ModifiersChanged(mods))
            .repaint_requested,
        "peek_modifiers must not",
    );

    assert_eq!(
        peeked.ui().input().peek_pointer_pos(),
        Some(Vec2::new(60.0, 50.0))
    );
    assert_eq!(
        peeked.ui().input().peek_pointer_pos(),
        watched.ui().input().peek_pointer_pos()
    );
    assert!(
        peeked
            .ui()
            .input()
            .peek_modifiers()
            .contains(Modifiers::SHIFT)
    );
    assert_eq!(
        peeked.ui().input().peek_modifiers(),
        watched.ui().input().peek_modifiers()
    );
}
