//! A key's three states, whatever the modifiers, beside the exact chord.

use glam::UVec2;

use crate::host::harness::Harness;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::Ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyEdge {
    Down,
    Up,
}

/// Whether `key` went down, is held, and came up in the frame, whose record has its rows for the
/// next.
fn states(h: &mut Harness<KeyEdge>, key: Key) -> [bool; 3] {
    let mut held = false;
    let edges = h.acts(|ui| {
        ui.on_key(key, |_| KeyEdge::Down);
        ui.on_key_release(key, |()| KeyEdge::Up);
        held = ui.key_held(key);
    });
    [
        edges.contains(&KeyEdge::Down),
        held,
        edges.contains(&KeyEdge::Up),
    ]
}

fn harness() -> Harness<KeyEdge> {
    Harness::acting(UVec2::new(64, 48))
}

/// Ctrl+Esc reads as Esc pressed and held, and not as the bare chord; the next frame reads it
/// held alone; its release reads released alone, once.
#[test]
fn a_key_reads_pressed_held_and_released_whatever_the_modifiers() {
    let mut chords = Harness::acting::<&'static str>(UVec2::new(64, 48));
    let rows = |ui: &mut Ui<&'static str>| {
        ui.on_key(Key::Escape, |_| "key");
        ui.on_shortcut(Key::Escape, |_| "bare chord");
        ui.on_shortcut(Shortcut::ctrl('a'), |_| "another chord");
    };
    chords.frame(rows);
    chords.hold_modifiers(Modifiers::CTRL);
    chords.key_down(Key::Escape);
    assert_eq!(chords.acts(rows), ["key"]);

    let mut h = harness();
    states(&mut h, Key::Escape);
    h.hold_modifiers(Modifiers::CTRL);
    h.key_down(Key::Escape);
    assert_eq!(states(&mut h, Key::Escape), [true, true, false]);
    assert_eq!(states(&mut h, Key::Escape), [false, true, false]);
    h.hold_modifiers(Modifiers::NONE);
    assert_eq!(
        states(&mut h, Key::Escape),
        [false, true, false],
        "through a modifier change"
    );
    h.key_up(Key::Escape);
    assert_eq!(states(&mut h, Key::Escape), [false, false, true]);
    assert_eq!(states(&mut h, Key::Escape), [false, false, false]);
}

/// A tap whose press and release share a frame reads pressed and released, not held; a repeat
/// holds nothing more, so one release ends the hold; two physical keys of one logical key, as
/// both Enter keys are, hold until both come up; a second press of one physical key is a lost
/// release and holds nothing more; a release of a key never down reads nothing.
#[test]
fn a_hold_counts_each_press_once() {
    let mut h = harness();
    let space = Key::Char(' ');
    states(&mut h, space);
    h.key(space);
    assert_eq!(states(&mut h, space), [true, false, true], "a tap");

    h.key_down(space);
    h.on_input(InputEvent::KeyDown {
        key: space,
        repeat: true,
        physical: Key::Other,
        text: KeyText::of_key(space),
    });
    states(&mut h, space);
    h.key_up(space);
    assert_eq!(states(&mut h, space), [false, false, true], "a repeat");

    states(&mut h, Key::Enter);
    h.key_down(Key::Enter);
    h.on_input(InputEvent::KeyDown {
        key: Key::Enter,
        repeat: false,
        physical: Key::Enter,
        text: KeyText::EMPTY,
    });
    states(&mut h, Key::Enter);
    h.key_up(Key::Enter);
    assert_eq!(
        states(&mut h, Key::Enter),
        [false, true, true],
        "one Enter still down"
    );
    h.key_up(Key::Enter);
    assert_eq!(states(&mut h, Key::Enter), [false, false, true]);

    states(&mut h, Key::F2);
    h.key_down(Key::F2);
    h.key_down(Key::F2);
    states(&mut h, Key::F2);
    h.key_up(Key::F2);
    assert_eq!(
        states(&mut h, Key::F2),
        [false, false, true],
        "a lost release"
    );

    states(&mut h, Key::Tab);
    h.key_up(Key::Tab);
    assert_eq!(
        states(&mut h, Key::Tab),
        [false, false, false],
        "never down"
    );
}

/// Shift turns a letter's press into its capital, and the key still reads as the letter, as a
/// chord's letter does.
#[test]
fn a_letter_reads_whatever_shift_does_to_it() {
    let mut h = harness();
    let w = Key::Char('w');
    states(&mut h, w);
    h.hold_modifiers(Modifiers::SHIFT);
    h.key_down(Key::Char('W'));
    assert_eq!(states(&mut h, w), [true, true, false]);
    h.hold_modifiers(Modifiers::NONE);
    h.key_up(Key::Char('W'));
    assert_eq!(states(&mut h, w), [false, false, true]);

    // Shift let go before the letter: its release comes as the small one.
    h.key_down(Key::Char('W'));
    states(&mut h, w);
    h.key_up(w);
    assert_eq!(states(&mut h, w), [false, false, true]);
    assert_eq!(states(&mut h, w), [false, false, false]);
}

#[test]
fn focus_loss_releases_every_held_key() {
    let mut h = harness();
    let keys = [Key::Char('w'), Key::ArrowUp];
    let both = |h: &mut Harness<KeyEdge>| {
        let mut held = [false; 2];
        let edges = h.acts(|ui| {
            for key in keys {
                ui.on_key_release(key, |()| KeyEdge::Up);
            }
            held = keys.map(|key| ui.key_held(key));
        });
        (held, edges.len())
    };
    both(&mut h);
    h.key_down(Key::Char('w'));
    h.key_down(Key::ArrowUp);
    assert_eq!(both(&mut h), ([true; 2], 0));
    h.on_input(InputEvent::SurfaceFocusLost);
    assert_eq!(both(&mut h), ([false; 2], 2));
}

/// A reader of a key wakes a frame on its press and its release, with nothing focused; another
/// key's release wakes nothing.
#[test]
fn a_read_key_wakes_on_its_press_and_release() {
    let mut h = harness();
    let space = Key::Char(' ');
    states(&mut h, space);
    assert!(h.key_down(space).repaint_requested, "the press");
    states(&mut h, space);
    assert!(h.key_up(space).repaint_requested, "the release");
    states(&mut h, space);
    h.key_down(Key::Char('q'));
    states(&mut h, space);
    assert!(
        !h.key_up(Key::Char('q')).repaint_requested,
        "a key no one reads"
    );
}

/// A release no one watches wakes no frame, so a later frame that runs for another reason reads
/// none: Q goes down and up, or the surface loses the keyboard, while nothing reads Q.
#[test]
fn an_unwatched_release_is_forgotten() {
    let q = Key::Char('q');
    for end in [InputEvent::KeyUp { key: q }, InputEvent::SurfaceFocusLost] {
        let mut h = harness();
        h.frame(|_| {});
        assert!(!h.key_down(q).repaint_requested, "{end:?}: the press");
        assert!(!h.on_input(end).repaint_requested, "{end:?}");
        assert_eq!(states(&mut h, q), [false, false, false], "{end:?}");
    }
}
