//! The focused chip as a spin button.

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::drag_value::tests::support::{TYPED, deferred_frame};
use crate::widgets::drag_value::{DragValue, DragValueState};
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};

const SURFACE: UVec2 = UVec2::new(300, 100);

/// A scrub's press focuses the chip, yet focus alone opens no editor.
#[test]
fn a_scrub_focuses_the_chip_and_stays_a_scrub() {
    let id = WidgetId::from_hash("dv-spin-scrub");
    let mut h = Harness::mono(SURFACE);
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
    let mut h = Harness::mono(SURFACE);
    let mut value = 5.0_f64;
    let frame = |h: &mut Harness, value: &mut f64| {
        h.frame_value(|ui| {
            DragValue::new(&mut *value)
                .range(0.0..=5.15)
                .decimals(2)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(id)
                .show(ui)
                .committed
        })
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
    h.hold_modifiers(Modifiers::NONE);
    let record = |h: &mut Harness, count: &mut i64| {
        h.frame(|ui| {
            DragValue::new(&mut *count).id(int_id).size(40.0).show(ui);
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
    let record = |h: &mut Harness, fine: &mut f64| {
        h.frame(|ui| {
            DragValue::new(&mut *fine)
                .decimals(usize::MAX)
                .id(fine_id)
                .size(40.0)
                .show(ui);
        });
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
    let mut h = Harness::mono(SURFACE);
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('7'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    match h.state::<DragValueState>(id).unwrap() {
        DragValueState::Editing(draft) => assert_eq!(draft.buffer, "7"),
        state => panic!("the typed character opened no editor: {state:?}"),
    }
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 7.0);
    assert_eq!(h.ui().focused(), Some(id), "the chip keeps focus");
    h.key(Key::ArrowUp);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 7.01);
}

/// Backspace and Delete on a focused chip open its editor empty, the value held at 7 and nothing
/// committed; Escape shows the 7 again. The app around the chip sees neither, while an undo chord
/// is still the app's.
#[test]
fn erasing_on_the_focused_chip_opens_an_empty_editor() {
    use crate::primitives::input::shortcut::Shortcut;

    let id = WidgetId::from_hash("dv-spin-erase");
    for key in [Key::Backspace, Key::Delete] {
        let mut value = 7.0_f64;
        let mut h = Harness::mono(SURFACE);
        let mut frame = |h: &mut Harness| {
            let mut seen = (false, false, false);
            h.frame(|ui| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    seen.0 |= ui.key_pressed(key);
                    seen.1 |= ui.shortcut_pressed(Shortcut::ctrl('Z'));
                    seen.2 |= DragValue::new(&mut value).id(id).show(ui).committed;
                });
            });
            (seen, value)
        };
        frame(&mut h);
        h.ui_mut().set_focus(id);
        frame(&mut h);

        h.key(Shortcut::ctrl('Z'));
        assert_eq!(frame(&mut h), ((false, true, false), 7.0), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");

        h.key(key);
        assert_eq!(frame(&mut h), ((false, false, false), 7.0), "{key:?}");
        match h.state::<DragValueState>(id).unwrap() {
            DragValueState::Editing(draft) => assert_eq!(draft.buffer, "", "{key:?}"),
            state => panic!("{key:?} opened no editor: {state:?}"),
        }
        h.key(Key::Escape);
        assert_eq!(frame(&mut h), ((false, false, false), 7.0), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");
        assert_eq!(h.ui().focused(), Some(id), "{key:?}");
    }
}

/// An Enter held past the frame it opens the editor in does not submit it, and the next strike does.
#[test]
fn a_held_enter_opens_the_editor_and_leaves_it_open() {
    let id = WidgetId::from_hash("dv-spin-held");
    let mut h = Harness::mono(SURFACE);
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
/// arrow makes no step, though the app that reads them is recorded first.
#[test]
fn the_key_that_focuses_the_chip_does_not_edit_it() {
    let id = WidgetId::from_hash("dv-spin-app-key");
    for key in [Key::Char('5'), Key::Enter, Key::ArrowUp] {
        let mut value = 1.0_f64;
        let mut h = Harness::mono(SURFACE);
        let mut record = |ui: &mut Ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                if ui.key_pressed(key) {
                    ui.set_focus(id);
                }
                DragValue::new(&mut value).id(id).editable(true).show(ui);
            });
        };
        h.frame(&mut record);
        h.key(key);
        h.prime(2, &mut record);
        assert_eq!(h.ui().focused(), Some(id), "{key:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{key:?}");
        assert_eq!(value, 1.0, "{key:?}");
    }
}

/// A character typed on the frame after a commit starts a session of its own, all selected: 72 and
/// Enter, then 5 on the very next frame edits `5`, where the ended session's caret made it `725.0`.
#[test]
fn an_editor_reopened_on_the_next_frame_starts_afresh() {
    let id = WidgetId::from_hash("dv-spin-reopen");
    let mut h = Harness::mono(SURFACE);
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
    match h.state::<DragValueState>(id).unwrap() {
        DragValueState::Editing(draft) => assert_eq!(draft.buffer, "5"),
        state => panic!("the typed character opened no editor: {state:?}"),
    }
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
    let mut h = Harness::mono(SURFACE);
    let mut value = 5.0_f64;
    let frame = |h: &mut Harness, value: &mut f64, bounded: bool| {
        h.frame_value(|ui| {
            let mut chip = DragValue::new(&mut *value).step(2.5).speed(0.5);
            if bounded {
                chip = chip.range(0.0..=10.0);
            }
            chip.size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(id)
                .show(ui)
                .committed
        })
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
        let mut h = Harness::mono(SURFACE);
        let mut value = 0.5_f64;
        let mut frame = |h: &mut Harness| {
            let edges = h.frame_value(|ui| {
                let chip = DragValue::new(&mut value).step(step).id(id);
                chip.size(40.0).show(ui)
            });
            (value, edges.committed)
        };
        frame(&mut h);
        h.ui_mut().set_focus(id);
        frame(&mut h);
        h.hold_modifiers(mods);
        h.key(Key::ArrowUp);
        assert_eq!(frame(&mut h), (want, true), "{step} {mods:?}");
    }
}
