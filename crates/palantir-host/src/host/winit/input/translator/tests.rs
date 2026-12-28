use glam::Vec2;
use winit::dpi::PhysicalPosition;
use winit::event::{
    DeviceId, ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent,
};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

use crate::host::winit::input::may_move_focus;
use crate::host::winit::input::translator::Translator;
use crate::host::winit::input::wheel_steps::WheelSteps;
use palantir_core::{InputEvent, Key, PLATFORM, Platform, PointerButton, PointerKind, WheelDelta};

fn wheel(delta: MouseScrollDelta) -> WindowEvent {
    WindowEvent::MouseWheel {
        device_id: DeviceId::dummy(),
        delta,
        phase: TouchPhase::Moved,
    }
}

/// A touchpad's scroll of 7 pixels down.
fn swipe(phase: TouchPhase) -> WindowEvent {
    WindowEvent::MouseWheel {
        device_id: DeviceId::dummy(),
        delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -7.0)),
        phase,
    }
}

fn cursor_moved(x: f64, y: f64) -> WindowEvent {
    WindowEvent::CursorMoved {
        device_id: DeviceId::dummy(),
        position: PhysicalPosition::new(x, y),
    }
}

fn pinch(delta: f64) -> WindowEvent {
    WindowEvent::PinchGesture {
        device_id: DeviceId::dummy(),
        delta,
        phase: TouchPhase::Moved,
    }
}

const fn one_line() -> WheelSteps {
    WheelSteps::both(1.0)
}

fn hold_modifiers(translator: &mut Translator, modifiers: ModifiersState) {
    let changed = WindowEvent::ModifiersChanged(modifiers.into());
    translator.translate(&changed, 1.0, one_line, |_| {});
}

/// The one scroll `event` makes, at scale 1 and a line a notch.
fn scrolled(translator: &mut Translator, event: &WindowEvent) -> WheelDelta {
    let mut got = Vec::new();
    translator.translate(event, 1.0, one_line, |event| got.push(event));
    let [InputEvent::Scroll(delta)] = got.as_slice() else {
        panic!("{got:?}");
    };
    *delta
}

#[test]
fn wheel_deltas_are_logical_and_point_in_scroll_direction() {
    let lines = wheel(MouseScrollDelta::LineDelta(2.0, 1.0));
    let pixels = wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
        60.0, -120.0,
    )));
    let mut got = Vec::new();
    Translator::new(PLATFORM).translate(&lines, 1.0, one_line, |event| got.push(event));
    assert!(matches!(
        got.as_slice(),
        [InputEvent::Scroll(WheelDelta { notches, .. })] if *notches == Vec2::new(-2.0, -1.0)
    ));
    got.clear();

    Translator::new(PLATFORM).translate(&pixels, 2.0, one_line, |event| got.push(event));
    assert!(matches!(
        got.as_slice(),
        [InputEvent::Scroll(delta)] if *delta == WheelDelta::pixels(Vec2::new(-30.0, 60.0))
    ));
}

/// Shift turns a scroll sideways, of a wheel in lines and of a touchpad in pixels, on every system
/// alike, by the modifiers last reported, as the event carries none. The command key beside it
/// zooms, so nothing turns; the key that commands on another system leaves it turned.
#[test]
fn shift_turns_every_scroll_sideways() {
    let lines = wheel(MouseScrollDelta::LineDelta(-1.0, -3.0));
    let pixels = wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
        -2.0, -7.0,
    )));
    let turned = (Vec2::new(4.0, 0.0), Vec2::new(9.0, 0.0));
    let straight = (Vec2::new(1.0, 3.0), Vec2::new(2.0, 7.0));
    let shift = ModifiersState::SHIFT;
    let (cmd, ctrl) = (ModifiersState::SUPER, ModifiersState::CONTROL);
    for (platform, command, other) in [
        (Platform::Mac, cmd, ctrl),
        (Platform::Windows, ctrl, cmd),
        (Platform::Linux, ctrl, cmd),
    ] {
        let mut translator = Translator::new(platform);
        for (modifiers, (notches, travel)) in [
            (shift, turned),
            (shift | command, straight),
            (shift | other, turned),
            (ModifiersState::empty(), straight),
        ] {
            hold_modifiers(&mut translator, modifiers);
            let case = format!("{modifiers:?} on {platform:?}");
            let wheeled = scrolled(&mut translator, &lines);
            assert_eq!(wheeled, WheelDelta::notches(notches), "{case}");
            let swiped = scrolled(&mut translator, &pixels);
            assert_eq!(swiped, WheelDelta::pixels(travel), "{case}");
        }
    }
}

/// A touchpad's scroll keeps the way Shift gave it as it began, through its end: Shift let go turns
/// none of it, and neither does Shift pressed on the way. The next one starts by its own Shift, and
/// one whose start was not told, or that the pointer left, goes by the present, as a wheel always
/// does.
#[test]
fn a_touchpad_scroll_keeps_the_shift_it_began_under() {
    use TouchPhase::{Cancelled, Ended, Moved, Started};
    let (none, shift) = (ModifiersState::empty(), ModifiersState::SHIFT);
    let down = WheelDelta::pixels(Vec2::new(0.0, 7.0));
    let across = WheelDelta::pixels(Vec2::new(7.0, 0.0));
    let mut translator = Translator::new(Platform::Mac);
    for (step, (modifiers, phase, want)) in [
        (shift, Started, across),
        (shift, Moved, across),
        (none, Moved, across),
        (none, Ended, across),
        (none, Started, down),
        (shift, Moved, down),
        (shift, Cancelled, down),
        (shift, Moved, across),
        (none, Moved, down),
        (shift, Started, across),
    ]
    .into_iter()
    .enumerate()
    {
        hold_modifiers(&mut translator, modifiers);
        let got = scrolled(&mut translator, &swipe(phase));
        assert_eq!(got, want, "step {step}");
    }

    hold_modifiers(&mut translator, none);
    let notch = wheel(MouseScrollDelta::LineDelta(0.0, -1.0));
    let wheeled = scrolled(&mut translator, &notch);
    assert_eq!(wheeled, WheelDelta::notches(Vec2::new(0.0, 1.0)));
    assert_eq!(scrolled(&mut translator, &swipe(Moved)), across);

    let left = WindowEvent::CursorLeft {
        device_id: DeviceId::dummy(),
    };
    translator.translate(&left, 1.0, one_line, |_| {});
    assert_eq!(scrolled(&mut translator, &swipe(Moved)), down);
}

/// A pinch delta is a displacement, so the factor is `1 + delta`; a delta that makes no zoom
/// factor, not finite or not above 0, emits nothing.
#[test]
fn pinch_translation_converts_and_drops_a_factor_no_zoom_can_be() {
    let half = pinch(0.5);
    let mut emitted = Vec::new();
    Translator::new(PLATFORM).translate(&half, 1.0, one_line, |event| emitted.push(event));
    assert!(
        matches!(emitted.as_slice(), [InputEvent::Pinch(factor)] if factor.get() == 1.5),
        "{emitted:?}"
    );

    for delta in [-1.0, -2.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let event = pinch(delta);
        let mut emitted = Vec::new();
        Translator::new(PLATFORM).translate(&event, 1.0, one_line, |event| emitted.push(event));
        assert!(emitted.is_empty(), "pinch delta {delta:?}: {emitted:?}");
    }
}

/// A physical position reaches the recorder in the layout's logical px, (300, 120) at 2.5 as
/// (120, 48), and a departure as one.
#[test]
fn a_move_is_divided_by_the_scale() {
    let moved = cursor_moved(300.0, 120.0);
    let left = WindowEvent::CursorLeft {
        device_id: DeviceId::dummy(),
    };
    let mut emitted = Vec::new();
    let mut translator = Translator::new(PLATFORM);
    translator.translate(&moved, 2.5, one_line, |event| emitted.push(event));
    translator.translate(&left, 2.5, one_line, |event| emitted.push(event));
    assert!(matches!(
        emitted.as_slice(),
        [InputEvent::PointerMoved(at), InputEvent::PointerLeft] if *at == Vec2::new(120.0, 48.0)
    ));
}

/// Each IME event as the crate's: preedit with ordered cursor, commit, disable as the empty preedit, enable as nothing.
#[test]
fn ime_events_translate_and_a_disable_ends_the_composition() {
    use winit::event::Ime;

    let rows = [
        (
            Ime::Preedit("かな".into(), Some((6, 3))),
            Some(
                "ImePreedit(ImePreedit { text: \"かな\", cursor: Some(Span { start: 3, len: 3 }) })",
            ),
        ),
        (
            Ime::Preedit("か".into(), None),
            Some("ImePreedit(ImePreedit { text: \"か\", cursor: None })"),
        ),
        (Ime::Commit("仮名".into()), Some("ImeCommit(\"仮名\")")),
        (
            Ime::Disabled,
            Some("ImePreedit(ImePreedit { text: \"\", cursor: None })"),
        ),
        (Ime::Enabled, None),
    ];
    for (ime, want) in rows {
        let event = WindowEvent::Ime(ime);
        let mut emitted = Vec::new();
        Translator::new(PLATFORM).translate(&event, 1.0, one_line, |event| {
            emitted.push(format!("{event:?}"));
        });
        assert_eq!(emitted, want.into_iter().collect::<Vec<_>>(), "{event:?}");
    }
}

fn touch(id: u64, phase: TouchPhase, x: f64, y: f64) -> WindowEvent {
    WindowEvent::Touch(Touch {
        device_id: DeviceId::dummy(),
        phase,
        location: PhysicalPosition::new(x, y),
        force: None,
        id,
    })
}

fn mouse(state: ElementState, button: MouseButton) -> WindowEvent {
    WindowEvent::MouseInput {
        device_id: DeviceId::dummy(),
        state,
        button,
    }
}

fn feed<'e>(
    translator: &mut Translator,
    event: &'e WindowEvent,
    emitted: &mut Vec<InputEvent<'e>>,
) {
    emitted.clear();
    translator.translate(event, 2.0, one_line, |event| emitted.push(event));
}

/// A click and a tap may move the focus, either end of them; where the pointer or a finger goes may
/// not. A key's press, which winit lets no test make, is `tests/window`'s.
#[test]
fn a_click_and_a_tap_may_move_the_focus() {
    for (event, may) in [
        (mouse(ElementState::Pressed, MouseButton::Left), true),
        (mouse(ElementState::Released, MouseButton::Left), true),
        (touch(1, TouchPhase::Started, 1.0, 1.0), true),
        (touch(1, TouchPhase::Moved, 1.0, 1.0), false),
        (touch(1, TouchPhase::Ended, 1.0, 1.0), true),
        (cursor_moved(1.0, 1.0), false),
        (WindowEvent::Focused(true), false),
    ] {
        assert_eq!(may_move_focus(&event), may, "{event:?}");
    }
}

/// A tap is a click: one finger is the left button, pressed and released where it
/// touched, and leaves nothing hovered. While it is down, other fingers and the
/// mouse's position and left button change nothing.
#[test]
fn one_finger_drives_the_pointer_and_holds_it() {
    let down = touch(7, TouchPhase::Started, 200.0, 100.0);
    let ignored = [
        touch(8, TouchPhase::Started, 10.0, 10.0),
        touch(8, TouchPhase::Moved, 12.0, 10.0),
        touch(8, TouchPhase::Ended, 12.0, 10.0),
        touch(9, TouchPhase::Cancelled, 10.0, 10.0),
        cursor_moved(40.0, 40.0),
        WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        },
        mouse(ElementState::Pressed, MouseButton::Left),
        mouse(ElementState::Released, MouseButton::Left),
    ];
    let right = mouse(ElementState::Pressed, MouseButton::Right);
    let moved = touch(7, TouchPhase::Moved, 210.0, 100.0);
    let up = touch(7, TouchPhase::Ended, 210.0, 104.0);
    let mouse_back = cursor_moved(40.0, 40.0);
    let mut translator = Translator::new(PLATFORM);
    let mut emitted = Vec::new();

    // Physical (200, 100) at scale 2 is logical (100, 50).
    feed(&mut translator, &down, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [
            InputEvent::PointerMoved(p),
            InputEvent::PointerPressed { button: PointerButton::Left, kind: PointerKind::Touch },
        ] if *p == Vec2::new(100.0, 50.0)
    ));

    for event in &ignored {
        feed(&mut translator, event, &mut emitted);
        assert!(emitted.is_empty(), "{event:?} emitted {emitted:?}");
    }
    feed(&mut translator, &right, &mut emitted);
    assert!(
        matches!(
            emitted.as_slice(),
            [InputEvent::PointerPressed {
                button: PointerButton::Right,
                kind: PointerKind::Mouse
            }]
        ),
        "the right button is no part of the finger's press",
    );

    feed(&mut translator, &moved, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [InputEvent::PointerMoved(p)] if *p == Vec2::new(105.0, 50.0)
    ));
    feed(&mut translator, &up, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [
            InputEvent::PointerMoved(p),
            InputEvent::PointerReleased(PointerButton::Left),
            InputEvent::PointerLeft,
        ] if *p == Vec2::new(105.0, 52.0)
    ));

    feed(&mut translator, &mouse_back, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [InputEvent::PointerMoved(p)] if *p == Vec2::new(20.0, 20.0)
    ));
}

/// A canceled touch leaves, and its press ends as a gesture cut off, not as a release.
#[test]
fn a_canceled_touch_cuts_its_press() {
    let down = touch(1, TouchPhase::Started, 6.0, 4.0);
    let cancel = touch(1, TouchPhase::Cancelled, 6.0, 4.0);
    let next = touch(2, TouchPhase::Started, 8.0, 8.0);
    let mut translator = Translator::new(PLATFORM);
    let mut emitted = Vec::new();

    feed(&mut translator, &down, &mut emitted);
    feed(&mut translator, &cancel, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [
            InputEvent::PointerLeft,
            InputEvent::PointerCanceled(PointerButton::Left),
        ]
    ));
    feed(&mut translator, &next, &mut emitted);
    assert_pressed_at(&emitted, Vec2::splat(4.0));
}

/// A lost end does not leave touch dead: a start from the held finger cancels
/// the old press and starts a new one, and focus loss forgets the finger, as the
/// recorder drops its press.
#[test]
fn a_lost_touch_end_does_not_hold_the_pointer() {
    let blur = WindowEvent::Focused(false);
    let down = touch(3, TouchPhase::Started, 20.0, 20.0);
    let restart = touch(3, TouchPhase::Started, 30.0, 30.0);
    let late_up = touch(3, TouchPhase::Ended, 30.0, 30.0);
    let other = touch(4, TouchPhase::Started, 50.0, 50.0);
    let mut translator = Translator::new(PLATFORM);
    let mut emitted = Vec::new();

    feed(&mut translator, &blur, &mut emitted);
    assert!(matches!(emitted.as_slice(), [InputEvent::SurfaceFocusLost]));

    feed(&mut translator, &down, &mut emitted);
    feed(&mut translator, &restart, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [
            InputEvent::PointerLeft,
            InputEvent::PointerCanceled(PointerButton::Left),
            InputEvent::PointerMoved(p),
            InputEvent::PointerPressed { button: PointerButton::Left, kind: PointerKind::Touch },
        ] if *p == Vec2::new(15.0, 15.0)
    ));

    feed(&mut translator, &blur, &mut emitted);
    assert!(matches!(
        emitted.as_slice(),
        [InputEvent::SurfaceFocusLost, InputEvent::PointerLeft]
    ));
    feed(&mut translator, &late_up, &mut emitted);
    assert!(
        emitted.is_empty(),
        "the forgotten finger emitted {emitted:?}"
    );
    feed(&mut translator, &other, &mut emitted);
    assert_pressed_at(&emitted, Vec2::splat(25.0));
}

/// A new finger's start: a move to `at`, then the press.
fn assert_pressed_at(emitted: &[InputEvent<'_>], at: Vec2) {
    assert!(
        matches!(
            emitted,
            [
                InputEvent::PointerMoved(p),
                InputEvent::PointerPressed { button: PointerButton::Left, kind: PointerKind::Touch },
            ] if *p == at
        ),
        "{emitted:?}"
    );
}

/// A release names the logical key its press reported, by the physical key both came from:
/// `a` pressed, Shift in between, and its release is still `a`. A key this surface never saw go
/// down releases nothing; a second press of a held key ends the first with its lost release; and
/// focus loss forgets every held key, so a release after it says nothing.
#[test]
fn a_release_names_its_press_by_the_physical_key() {
    let a = PhysicalKey::Code(KeyCode::KeyA);
    let b = PhysicalKey::Code(KeyCode::KeyB);
    let mut translator = Translator::new(PLATFORM);
    let mut emitted = Vec::new();

    assert!(translator.hold(a, Key::Char('a')).is_none());
    assert!(matches!(
        translator.release(a),
        Some(InputEvent::KeyUp {
            key: Key::Char('a')
        })
    ));
    assert!(translator.release(a).is_none(), "released once");
    assert!(translator.release(b).is_none(), "never pressed here");

    assert!(translator.hold(a, Key::Char('a')).is_none());
    let lost = translator.hold(a, Key::Char('A'));
    assert!(
        matches!(
            lost,
            Some(InputEvent::KeyUp {
                key: Key::Char('a')
            })
        ),
        "{lost:?}"
    );
    assert!(matches!(
        translator.release(a),
        Some(InputEvent::KeyUp {
            key: Key::Char('A')
        })
    ));

    assert!(translator.hold(b, Key::Char('b')).is_none());
    feed(&mut translator, &WindowEvent::Focused(false), &mut emitted);
    assert!(translator.release(b).is_none(), "focus loss released it");
}
