//! The focused chip as a spin button.

use glam::{UVec2, Vec2};

use crate::internals::given::Given;
use crate::widgets::drag_value::DragValue;
use crate::widgets::drag_value::number_edit::DragValueState;
use crate::widgets::drag_value::tests::support::{Settings, TYPED, deferred_frame, live_frame};
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::field_state::TextEditState;
use palantir_core::parts::MAX_HELD;
use palantir_core::suite_internals::Moves;
use palantir_core::{
    Commands, Configure, InputEvent, Key, KeyText, Modifiers, PointerButton, WidgetId, Window,
};
use palantir_host::Harness;
use palantir_host::suite_internals::Taking;

const SURFACE: UVec2 = UVec2::new(300, 100);

/// A scrub's press focuses the chip, yet focus alone opens no editor.
#[test]
fn a_scrub_focuses_the_chip_and_stays_a_scrub() {
    let id = WidgetId::from_hash("dv-spin-scrub");
    let mut h = Harness::acting(SURFACE);
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.release(PointerButton::Left);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(h.ui().focused(), Some(id), "the press focused the chip");
    assert!(
        !matches!(
            h.state::<DragValueState>(id).unwrap(),
            DragValueState::Editing(_)
        ),
        "and opened no editor",
    );
    assert_eq!(canonical, 30.0, "20 px at speed 1");
}

/// A focused chip steps by its last decimal (0.01 at two decimals), ten with Shift or a page, one
/// commit each, held by the range: 5 → 5.01 → 5.11 → 5.10, then stops at 5.15; Page Down is 5.05,
/// Home 0 and End 5.15. An integer binding steps by one, exactly past 2^53; decimals past 15 step
/// at 15.
#[test]
fn the_arrows_step_a_focused_chip() {
    let id = WidgetId::from_hash("dv-spin-step");
    let mut h = Harness::acting(SURFACE);
    let mut value = 5.0_f64;
    let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64| {
        live_frame(h, id, value, |d| d.range(0.0..=5.15)).committed()
    };
    frame(&mut h, &mut value);
    h.ui_mut().set_focus(id);
    frame(&mut h, &mut value);
    for (mods, key, want) in [
        (Modifiers::NONE, Key::ArrowUp, 5.01),
        (Modifiers::SHIFT, Key::ArrowUp, 5.11),
        (Modifiers::NONE, Key::ArrowDown, 5.10),
        (Modifiers::SHIFT, Key::ArrowUp, 5.15),
        (Modifiers::NONE, Key::PageDown, 5.05),
        (Modifiers::NONE, Key::Home, 0.0),
        (Modifiers::NONE, Key::End, 5.15),
    ] {
        h.hold_modifiers(mods);
        h.key(key);
        assert!(frame(&mut h, &mut value), "{mods:?} {key:?} commits");
        assert_eq!(value, want, "{mods:?} {key:?}");
    }

    let int_id = WidgetId::from_hash("dv-spin-int");
    let mut count = 7_i64;
    let mut h = Harness::acting(SURFACE);
    let record = |h: &mut Harness<Edit<i64>>, count: &mut i64| {
        Given::live(h, count, |ui, &count| {
            let chip = DragValue::new(count).id(int_id).size(40.0);
            chip.show(ui).on_event(ui, |edit| edit);
        });
    };
    record(&mut h, &mut count);
    h.ui_mut().set_focus(int_id);
    record(&mut h, &mut count);
    h.key(Key::ArrowUp);
    record(&mut h, &mut count);
    assert_eq!(count, 8, "an integer steps by one");

    // Through `f64`, 2^53 + 1 read back as 2^53, and the step stored a lower value than shown.
    count = (1 << 53) + 1;
    record(&mut h, &mut count);
    h.key(Key::ArrowUp);
    record(&mut h, &mut count);
    assert_eq!(count, (1 << 53) + 2, "a step past 2^53 is exact");

    // Decimals past what an `f64` holds are coerced to 15, so the step is `1e-15`.
    let fine_id = WidgetId::from_hash("dv-spin-fine");
    let mut fine = 0.5_f64;
    let mut h = Harness::acting(SURFACE);
    let record = |h: &mut Harness<Edit<f64>>, fine: &mut f64| {
        live_frame(h, fine_id, fine, |d| d.decimals(usize::MAX));
    };
    record(&mut h, &mut fine);
    h.ui_mut().set_focus(fine_id);
    record(&mut h, &mut fine);
    h.key(Key::ArrowUp);
    record(&mut h, &mut fine);
    assert_eq!(
        fine, 0.500_000_000_000_001,
        "decimals(usize::MAX) steps at 15"
    );
}

/// A typed character opens the editor and replaces the value; Enter commits and keeps focus.
#[test]
fn typing_into_the_focused_chip_replaces_the_value() {
    let id = WidgetId::from_hash("dv-spin-type");
    let mut h = Harness::acting(SURFACE);
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('7'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(DragValue::is_editing(h.ui(), id));
    assert_eq!(TextEdit::draft(h.ui(), id), Some("7"));
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 7.0);
    assert_eq!(h.ui().focused(), Some(id), "the chip keeps focus");
    h.key(Key::ArrowUp);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 7.01);
}

/// A stall that fills the input queue lands all of it in one frame, a press among it on an editor
/// that a key of the same frame opened and no layout holds yet: at the chip's left edge the caret
/// goes before the 7.
#[test]
fn a_press_lands_in_an_editor_opened_in_its_frame() {
    let id = WidgetId::from_hash("dv-spin-press");
    let mut h = Harness::acting(SURFACE);
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    let edge = h.point_in(id, Vec2::new(2.0, 20.0));
    h.key(Key::Char('7'));
    h.key(Key::Char('8'));
    h.press(edge, PointerButton::Left);
    for _ in 0..MAX_HELD {
        h.key(Key::Other);
    }
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(TextEdit::draft(h.ui(), id), Some("78"));
    let state = h.state::<TextEditState>(id).unwrap();
    assert_eq!(state.edit.caret.byte, 0);
}

/// Backspace and Delete on a focused chip open its editor empty, the value held at 7 and nothing
/// committed; Escape shows the 7 again. The app around the chip sees neither, while an undo chord
/// is still the app's.
#[test]
fn erasing_on_the_focused_chip_opens_an_empty_editor() {
    use palantir_core::Shortcut;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Heard {
        Chip(Edit<f64>),
        Erase,
        Undo,
    }
    impl Moves<f64> for Heard {
        fn apply(&self, value: &mut f64) {
            if let Self::Chip(edit) = self {
                edit.apply(value);
            }
        }
    }

    let id = WidgetId::from_hash("dv-spin-erase");
    for key in [Key::Backspace, Key::Delete] {
        let mut value = 7.0_f64;
        let mut h = Harness::acting(SURFACE);
        let mut frame = |h: &mut Harness<Heard>| {
            let heard = h.frame_over(&mut value, |ui, &value| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    ui.on_key(key, |_| Heard::Erase);
                    ui.on_shortcut(Shortcut::ctrl('Z'), |_| Heard::Undo);
                    DragValue::new(value)
                        .id(id)
                        .show(ui)
                        .on_event(ui, Heard::Chip);
                });
            });
            (heard, value)
        };
        frame(&mut h);
        h.ui_mut().set_focus(id);
        frame(&mut h);

        h.key(Shortcut::ctrl('Z'));
        assert_eq!(frame(&mut h), (vec![Heard::Undo], 7.0), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");

        h.key(key);
        assert_eq!(frame(&mut h), (vec![], 7.0), "{key:?}");
        assert!(DragValue::is_editing(h.ui(), id), "{key:?}");
        assert_eq!(TextEdit::draft(h.ui(), id), Some(""), "{key:?}");
        h.key(Key::Escape);
        assert_eq!(frame(&mut h), (vec![], 7.0), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");
        assert_eq!(h.ui().focused(), Some(id), "{key:?}");
    }
}

/// An Enter held past the frame it opens the editor in does not submit it, and the next strike does.
#[test]
fn a_held_enter_opens_the_editor_and_leaves_it_open() {
    let id = WidgetId::from_hash("dv-spin-held");
    let mut h = Harness::acting(SURFACE);
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key_down(Key::Enter);
    for repeat in 0..4 {
        if repeat > 0 {
            h.on_input(InputEvent::KeyDown {
                key: Key::Enter,
                repeat: true,
                physical: Key::Enter,
                text: KeyText::EMPTY,
            });
        }
        deferred_frame(&mut h, id, &mut canonical, TYPED);
        assert!(DragValue::is_editing(h.ui(), id), "repeat {repeat}");
    }
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!DragValue::is_editing(h.ui(), id), "a second strike");
}

/// The key an app moves focus to a chip by is not the chip's: a digit and Enter open no editor and an
/// arrow makes no step, though the app's row for them is recorded first.
#[test]
fn the_key_that_focuses_the_chip_does_not_edit_it() {
    let id = WidgetId::from_hash("dv-spin-app-key");
    for key in [Key::Char('5'), Key::Enter, Key::ArrowUp] {
        let mut edits = Vec::new();
        let mut app = Taking::new(
            (),
            |(), edit: Option<Edit<f64>>, _: &Window, commands: &mut Commands<_>| match edit {
                Some(edit) => edits.push(edit),
                None => commands.focus(id),
            },
            |ui, ()| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    ui.on_key(key, |_| None);
                    DragValue::new(1.0_f64).id(id).show(ui).on_event(ui, Some);
                });
            },
        );
        let mut h = Harness::acting(SURFACE);
        h.frame_app(&mut app);
        h.key(key);
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        assert_eq!(h.ui().focused(), Some(id), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");
        assert_eq!(edits, [], "{key:?}");
    }
}

/// A character typed on the frame after a commit starts a session of its own, all selected: 72 and
/// Enter, then 5 on the very next frame edits `5`, where the ended session's caret made it `725.0`.
#[test]
fn an_editor_reopened_on_the_next_frame_starts_afresh() {
    let id = WidgetId::from_hash("dv-spin-reopen");
    let mut h = Harness::acting(SURFACE);
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    for key in [Key::Char('7'), Key::Char('2'), Key::Enter] {
        h.key(key);
        deferred_frame(&mut h, id, &mut canonical, TYPED);
    }
    assert_eq!(canonical, 72.0);
    h.key(Key::Char('5'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(DragValue::is_editing(h.ui(), id));
    assert_eq!(TextEdit::draft(h.ui(), id), Some("5"));
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 5.0);
}

/// A step is a snap and the arrow unit, as a slider's is: over `0..=10` by 2.5, Up from 5 is 7.5,
/// a typed 6 lands on 5, and a scrub of 6 px at speed 0.5 from there is 8, which lands on 7.5.
/// Unbounded, Home and End ask for nothing and commit nothing, and the grid runs from zero: Up
/// from 1 is 3.5, which lands on 2.5.
#[test]
fn a_step_snaps_every_write_and_unbounded_ends_do_nothing() {
    let id = WidgetId::from_hash("dv-spin-stepped");
    let mut h = Harness::acting(SURFACE);
    let mut value = 5.0_f64;
    let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64, bounded: bool| {
        let set: Settings = if bounded {
            |d| d.step(2.5).speed(0.5).range(0.0..=10.0)
        } else {
            |d| d.step(2.5).speed(0.5)
        };
        live_frame(h, id, value, set).committed()
    };
    frame(&mut h, &mut value, true);
    h.ui_mut().set_focus(id);
    frame(&mut h, &mut value, true);
    h.key(Key::ArrowUp);
    assert!(frame(&mut h, &mut value, true));
    assert_eq!(value, 7.5);
    h.key(Key::Char('6'));
    frame(&mut h, &mut value, true);
    h.key(Key::Enter);
    frame(&mut h, &mut value, true);
    assert_eq!(value, 5.0, "a typed 6 lands on the nearest grid value");
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    frame(&mut h, &mut value, true);
    h.drag_to(Vec2::new(56.0, 20.0));
    frame(&mut h, &mut value, true);
    h.release(PointerButton::Left);
    frame(&mut h, &mut value, true);
    assert_eq!(value, 7.5, "a scrub lands on the grid");

    value = 1.0;
    frame(&mut h, &mut value, false);
    h.ui_mut().set_focus(id);
    frame(&mut h, &mut value, false);
    for key in [Key::Home, Key::End] {
        h.key(key);
        assert!(!frame(&mut h, &mut value, false), "{key:?} commits nothing");
        assert_eq!(value, 1.0, "{key:?}");
    }
    h.key(Key::ArrowUp);
    assert!(frame(&mut h, &mut value, false));
    assert_eq!(value, 2.5);
}

/// An arrow moves by the step where the decimals show less: from 0.5 at two decimals by 0.001 to
/// 0.501, by 0.005 to 0.505, and ten of those with Shift to 0.55.
#[test]
fn an_arrow_moves_by_a_step_finer_than_the_decimals() {
    let id = WidgetId::from_hash("dv-spin-finer");
    for (step, mods, want) in [
        (0.001, Modifiers::NONE, 0.501),
        (0.005, Modifiers::NONE, 0.505),
        (0.005, Modifiers::SHIFT, 0.55),
    ] {
        let mut h = Harness::acting(SURFACE);
        let mut value = 0.5_f64;
        let mut frame = |h: &mut Harness<Edit<f64>>| {
            let given = Given::live(h, &mut value, |ui, &value| {
                let chip = DragValue::new(value).step(step).id(id);
                chip.size(40.0).show(ui).on_event(ui, |edit| edit);
            });
            (value, given.committed())
        };
        frame(&mut h);
        h.ui_mut().set_focus(id);
        frame(&mut h);
        h.hold_modifiers(mods);
        h.key(Key::ArrowUp);
        assert_eq!(frame(&mut h), (want, true), "{step} {mods:?}");
    }
}
