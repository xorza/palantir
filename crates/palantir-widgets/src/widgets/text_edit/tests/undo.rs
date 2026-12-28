use crate::widgets::text_edit::history::{
    EditKind, EditParts, History, HistoryStep, SelectionState,
};
use crate::widgets::text_edit::tests::*;

#[test]
fn undo_redo_round_trips_typed_chars() {
    let mut s = String::new();
    let mut state = EditState::default();
    for c in ['a', 'b', 'c'] {
        apply_key(&mut s, &mut state, press(Key::Char(c)));
    }
    assert_eq!(s, "abc");
    assert_eq!(state.caret.byte, 3);

    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "", "consecutive typing coalesces into one undo group");
    assert_eq!(state.caret.byte, 0);

    apply_key(&mut s, &mut state, ctrl_shift_press(Key::Char('z')));
    assert_eq!(s, "abc", "redo restores the coalesced edit");
    assert_eq!(state.caret.byte, 3);
}

/// Typing undoes a word at a time: "hi you" typed at once undoes to "hi " and then to "", as a
/// word after a space starts its own group; the space joins the word before it.
#[test]
fn a_typed_word_after_a_space_starts_its_own_group() {
    let mut s = String::new();
    let mut state = EditState::default();
    for c in "hi you".chars() {
        apply_key(&mut s, &mut state, press(Key::Char(c)));
    }
    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "hi ");
    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "");
}

/// A pause closes a group: "ab" typed 10 ms apart is one group, and a "c" 300 ms after the "b",
/// the pause that closes it, starts its own; 299 ms after, it joins.
#[test]
fn a_pause_closes_the_typing_group() {
    for (gap_ms, after_undo) in [(300, "ab"), (299, "")] {
        let mut keys = FieldKeys::new(Clipboard::memory());
        let mut s = String::new();
        let mut state = EditState::default();
        for (c, at_ms) in [('a', 0), ('b', 10), ('c', 10 + gap_ms)] {
            keys.now = Duration::from_millis(at_ms);
            keys.apply(&mut s, &mut state, press(Key::Char(c)));
        }
        keys.apply(&mut s, &mut state, ctrl_press(Key::Char('z')));
        assert_eq!(s, after_undo, "a gap of {gap_ms} ms");
    }
}

/// The stack holds 128 groups and drops the oldest past them: of 129 letters typed 300 ms apart,
/// each its own group, 128 undos and any after them leave the first.
#[test]
fn the_history_is_bounded_in_groups() {
    let mut keys = FieldKeys::new(Clipboard::memory());
    let mut s = String::new();
    let mut state = EditState::default();
    for at in 0..129 {
        keys.now = Duration::from_millis(300 * at);
        let letter = if at == 0 { 'a' } else { 'b' };
        keys.apply(&mut s, &mut state, press(Key::Char(letter)));
    }
    assert_eq!((s.len(), state.history.undo_len()), (129, 128));
    for _ in 0..129 {
        keys.apply(&mut s, &mut state, ctrl_press(Key::Char('z')));
    }
    assert_eq!(s, "a");
}

#[test]
fn arrow_breaks_typing_coalesce_into_two_undo_groups() {
    let mut s = String::new();
    let mut state = EditState::default();
    apply_key(&mut s, &mut state, press(Key::Char('a')));
    apply_key(&mut s, &mut state, press(Key::Char('b')));
    apply_key(&mut s, &mut state, press(Key::ArrowLeft));
    apply_key(&mut s, &mut state, press(Key::Char('x')));
    assert_eq!(s, "axb");

    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "ab", "first undo drops the post-arrow insert only");

    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "", "second undo drops the pre-arrow typing group");
}

#[test]
fn undo_restores_selection_after_delete() {
    let mut s = String::from("hello");
    let mut state = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..Default::default()
    };
    apply_key(&mut s, &mut state, press(Key::Backspace));
    assert_eq!(s, "ho");
    assert_eq!(state.caret.byte, 1);
    assert_eq!(state.selection, None);

    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "hello");
    assert_eq!(state.caret.byte, 4);
    assert_eq!(state.selection, Some(1));
}

#[test]
fn redo_stack_changes_only_on_real_edit() {
    let mut s = String::new();
    let mut state = EditState::default();
    apply_key(&mut s, &mut state, press(Key::Char('a')));
    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "");
    apply_key(&mut s, &mut state, press(Key::Char('b')));
    apply_key(&mut s, &mut state, ctrl_shift_press(Key::Char('z')));
    assert_eq!(s, "b", "redo after a new edit is a no-op");

    let mut s = String::from("a");
    let mut state = EditState {
        caret: TextPos::downstream(1),
        ..Default::default()
    };
    apply_key(&mut s, &mut state, press(Key::Backspace));
    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "a");
    assert_eq!(state.history.redo_len(), 1);

    let mut editor = Editor::new(
        &mut s,
        &mut state,
        EditRules {
            multiline: false,
            max_chars: Some(1),
        },
        Duration::ZERO,
    );
    apply_editor_key(&mut editor, press(Key::Char('x')));
    assert!(!editor.edited());
    assert_eq!(editor.text(), "a");
    assert_eq!(editor.redo_len(), 1);

    apply_key(&mut s, &mut state, ctrl_shift_press(Key::Char('z')));
    assert_eq!(s, "", "redo survives a rejected capped insertion");
}

#[test]
fn rejected_capped_insert_preserves_delete_coalescing() {
    let mut s = String::from("ab");
    let mut state = EditState {
        caret: TextPos::downstream(2),
        ..Default::default()
    };

    apply_editor_key(
        &mut Editor::new(
            &mut s,
            &mut state,
            EditRules {
                multiline: false,
                max_chars: Some(1),
            },
            Duration::ZERO,
        ),
        press(Key::Backspace),
    );
    assert_eq!(s, "a");
    assert_eq!(state.history.undo_len(), 1);

    apply_editor_key(
        &mut Editor::new(
            &mut s,
            &mut state,
            EditRules {
                multiline: false,
                max_chars: Some(1),
            },
            Duration::ZERO,
        ),
        press(Key::Char('x')),
    );
    assert_eq!(s, "a");
    assert_eq!(state.history.undo_len(), 1);
    assert_eq!(state.history.last_kind(), Some(EditKind::Delete));

    apply_editor_key(
        &mut Editor::new(
            &mut s,
            &mut state,
            EditRules {
                multiline: false,
                max_chars: Some(1),
            },
            Duration::ZERO,
        ),
        press(Key::Backspace),
    );
    assert_eq!(s, "");
    assert_eq!(state.history.undo_len(), 1);

    apply_key(&mut s, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(s, "ab", "both deletes remain one undo group");
}

#[test]
fn external_replacement_discards_unrelated_history() {
    let mut text = String::new();
    let mut state = EditState::default();
    for c in ['a', 'b', 'c'] {
        apply_key(&mut text, &mut state, press(Key::Char(c)));
    }
    assert_eq!(state.history.undo_len(), 1);

    text = String::from("host value");
    apply_key(&mut text, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(text, "host value", "undo must not cross a host replacement");
    assert_eq!(
        (state.history.undo_len(), state.history.redo_len()),
        (0, 0),
        "the replacement dropped the stale history"
    );

    apply_key(&mut text, &mut state, press(Key::Char('!')));
    assert_eq!(text, "hos!t value");
    apply_key(&mut text, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(text, "host value", "new edits start fresh history");
}

/// The history sees the buffer exactly: each local edit, undo and redo keep its copy equal by the
/// same splice, a host write of the same bytes is no replacement, and one changed byte, at an
/// equal length, is.
#[test]
fn the_history_sees_the_buffer_exactly() {
    let mut text = String::new();
    let mut state = EditState::default();
    for key in [
        press(Key::Char('a')),
        press(Key::Char('b')),
        press(Key::Backspace),
        ctrl_press(Key::Char('z')),
        ctrl_shift_press(Key::Char('z')),
    ] {
        apply_key(&mut text, &mut state, key);
        assert_eq!(state.seen, text, "after {key:?}");
    }
    assert_eq!(text, "a");

    // The same bytes written back by the host: the undo still reaches the redone delete.
    text = String::from("a");
    apply_key(&mut text, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(text, "ab", "a write of the same bytes keeps the history");

    // One byte changed at the same length is a replacement.
    apply_key(&mut text, &mut state, press(Key::Char('x')));
    assert_eq!(text, "abx");
    text = String::from("aby");
    apply_key(&mut text, &mut state, ctrl_press(Key::Char('z')));
    assert_eq!(text, "aby", "an equal-length replacement drops the history");
}

/// Redo is Ctrl+Shift+Z (Cmd+Shift+Z on macOS), and Ctrl+Y is no chord: the undone "a" stays
/// undone after it.
#[test]
fn redo_is_ctrl_shift_z_alone() {
    let keys = FieldKeys::new(Clipboard::memory());
    let mut s = String::new();
    let mut state = EditState::default();
    keys.apply(&mut s, &mut state, press(Key::Char('a')));
    keys.apply(&mut s, &mut state, ctrl_press(Key::Char('z')));
    keys.apply(&mut s, &mut state, ctrl_press(Key::Char('y')));
    assert_eq!(s, "", "Ctrl+Y redoes nothing");
    keys.apply(&mut s, &mut state, ctrl_shift_press(Key::Char('z')));
    assert_eq!(s, "a", "Ctrl+Shift+Z redoes");
}

/// The history holds 8 MiB of text and drops its oldest edits past them, the last one kept whatever
/// its size: of three inserts of 3 MiB two stay, a removal counts as an insertion does, and an undo
/// moves its bytes to the redo stack, which the next edit frees.
#[test]
fn the_history_is_bounded_in_bytes() {
    const MIB: usize = 1 << 20;
    let at = SelectionState {
        caret: 0,
        selection: None,
    };
    let text = "x".repeat(9 * MIB);
    let record = |history: &mut History, removed: usize, inserted: usize| {
        let parts = EditParts {
            start: 0,
            removed: &text[..removed * MIB],
            inserted: &text[..inserted * MIB],
            before: at,
            after: at,
        };
        history.record(parts, EditKind::Other, Duration::ZERO);
        history.undo_len()
    };
    let mut history = History::default();
    assert_eq!([(); 3].map(|()| record(&mut history, 0, 3)), [1, 2, 2]);
    assert_eq!(record(&mut history, 2, 0), 3, "3 + 3 + 2 fit");
    assert_eq!(record(&mut history, 1, 0), 3, "9 lose the oldest 3");

    let undone = history.take(HistoryStep::Undo).unwrap();
    history.stepped(HistoryStep::Undo, undone);
    assert_eq!((history.undo_len(), history.redo_len()), (2, 1));
    assert_eq!(
        record(&mut history, 0, 3),
        3,
        "3 + 2 + 3, the redone 1 freed"
    );

    assert_eq!(record(&mut history, 0, 9), 1, "the last edit alone");
    history.clear();
    assert_eq!([(); 3].map(|()| record(&mut history, 0, 3)), [1, 2, 2]);
}
