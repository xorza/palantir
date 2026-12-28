use crate::widgets::text_edit::suite_internals;
use crate::widgets::text_edit::tests::*;
use palantir_core::{KeyText, PointerButton, Recording};

#[test]
fn multiline_enter_inserts_newline() {
    let mut h = Harness::new(UVec2::new(300, 160));
    let mut buf = String::from("abc");
    let edit_id = WidgetId::from_hash("ml-ed");
    h.ui_mut().set_focus(edit_id);
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, state| {
            state.edit.caret = TextPos::downstream(3);
        });
    h.frame(Field::MULTILINE.scene(&mut buf));
    h.key(Key::Enter);
    h.frame(Field::MULTILINE.scene(&mut buf));
    assert_eq!(buf, "abc\n");
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 4);

    h.key(Key::Char('d'));
    h.frame(Field::MULTILINE.scene(&mut buf));
    assert_eq!(buf, "abc\nd");
}

#[test]
fn single_line_enter_does_not_insert_newline() {
    let mut text = String::from("abc");
    let mut state = EditState {
        caret: TextPos::downstream(3),
        ..EditState::default()
    };
    apply_key(&mut text, &mut state, press(Key::Enter));
    assert_eq!(text, "abc", "single-line Enter is ignored");
    assert_eq!(state.caret.byte, 3);
}

/// A line separator is no control character, so a key's text can hold one.
#[test]
fn a_typed_line_separator_is_a_space_in_one_line() {
    let mut text = String::from("abc");
    let mut state = EditState {
        caret: TextPos::downstream(3),
        ..EditState::default()
    };
    let mut typed = press(Key::Other);
    typed.text = KeyText::new("d\u{2028}e");
    apply_key(&mut text, &mut state, typed);
    assert_eq!((text.as_str(), state.caret.byte), ("abcd e", 6));
}

/// A single-line field shows a value's line breaks as spaces, which is no edit of it.
#[test]
fn a_single_line_field_shows_a_value_on_one_line() {
    let id = WidgetId::from_hash("single-line");
    let mut h = Harness::acting(UVec2::new(300, 80));
    let mut text = String::from("first\r\nsecond\nthird");
    let given = h.frame_over(&mut text, |ui, text| {
        suite_internals::typed_rows(TextEdit::new(text.as_str()).id(id).show(ui), ui);
    });
    assert_eq!(given, []);
    assert_eq!(TextEdit::draft(h.ui(), id), Some("first second third"));
}

/// Paste in multi-line mode preserves clipboard newlines.
#[test]
fn multiline_paste_keeps_newlines() {
    let mut h = Harness::new(UVec2::new(300, 200));
    h.set_clipboard_text("line1\nline2\nline3");
    let mut buf = String::new();
    let edit_id = WidgetId::from_hash("ml-ed");
    h.ui_mut().set_focus(edit_id);
    h.frame(Field::MULTILINE.scene(&mut buf));
    h.hold_modifiers(Modifiers::CTRL);
    h.key(Key::Char('v'));
    h.frame(Field::MULTILINE.scene(&mut buf));
    assert_eq!(buf, "line1\nline2\nline3");
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert_eq!(state.edit.caret.byte, buf.len());
}

/// Shift+Down across hard breaks: anchor at start, caret to the next line at the same x.
#[test]
fn multiline_selection_crosses_newline() {
    let mut h = Harness::new(UVec2::new(300, 200));
    let mut buf = String::from("first\nsecond");
    let edit_id = WidgetId::from_hash("ml-ed");
    h.ui_mut().set_focus(edit_id);
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, state| {
            state.edit.caret = TextPos::downstream(3);
        });
    h.frame(Field::MULTILINE.scene(&mut buf));
    h.hold_modifiers(Modifiers::SHIFT);
    h.key(Key::ArrowDown);
    h.frame(Field::MULTILINE.scene(&mut buf));
    let state = h.state::<TextEditState>(edit_id).unwrap().clone();
    assert!(
        state.edit.selection.is_some(),
        "shift+down across newline establishes a selection",
    );
    // Anchor stays at 3; caret lands past the newline (byte 6).
    assert_eq!(state.edit.selection, Some(3));
    assert_eq!(
        state.edit.caret.byte, 8,
        "the x after `fir` lands after `se` on line 2, past the newline at byte 5",
    );
}

/// Vertical moves keep a goal column. In "abcdef", "ab", "abcdef" with the caret at 5, Down
/// lands on the short line's end, 9, and Down again on column 5 of the third, 15, not column 2;
/// Up and Up come back through 9 to 5. A horizontal move ends the run: Left from 9 to 8, then
/// Down lands on column 1, 11.
#[test]
fn vertical_moves_keep_a_goal_column() {
    let edit_id = WidgetId::from_hash("ml-ed");
    let mut h = Harness::new(UVec2::new(300, 200));
    let mut buf = "abcdef\nab\nabcdef".to_owned();
    h.ui_mut().set_focus(edit_id);
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, state| {
            state.edit.caret = TextPos::downstream(5);
        });
    h.frame(Field::MULTILINE.scene(&mut buf));
    h.frame(Field::MULTILINE.scene(&mut buf));
    for (key, after) in [
        (Key::ArrowDown, 9),
        (Key::ArrowDown, 15),
        (Key::ArrowUp, 9),
        (Key::ArrowUp, 5),
        (Key::ArrowDown, 9),
        (Key::ArrowLeft, 8),
        (Key::ArrowDown, 11),
    ] {
        h.key(key);
        h.frame(Field::MULTILINE.scene(&mut buf));
        let caret = h.state::<TextEditState>(edit_id).unwrap().edit.caret.byte;
        assert_eq!(caret, after, "{key:?}");
    }
}

/// Where `keys` take a caret at `from` in a [`Field::MULTILINE`] over `text`, one frame each.
fn carets_after(text: &str, from: TextPos, keys: &[Key]) -> Vec<TextPos> {
    let edit_id = WidgetId::from_hash("ml-ed");
    let mut h = Harness::new(UVec2::new(300, 200));
    let mut buf = text.to_owned();
    h.ui_mut().set_focus(edit_id);
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, state| {
            state.edit.caret = from;
        });
    h.frame(Field::MULTILINE.scene(&mut buf));
    h.frame(Field::MULTILINE.scene(&mut buf));
    keys.iter()
        .map(|&key| {
            h.key(key);
            h.frame(Field::MULTILINE.scene(&mut buf));
            h.state::<TextEditState>(edit_id).unwrap().edit.caret
        })
        .collect()
}

/// Soft-wrapped motions on three 15-letter words that each take a row of the 200 px field, whatever
/// the face: one word fits, two do not. Rows start at bytes 0, 16 and 32, a row ends before its
/// space, and every glyph is an `a`, so a column keeps its x from row to row.
#[test]
fn soft_wrapped_motions_move_by_visual_row() {
    let word = "a".repeat(15);
    let text = format!("{word} {word} {word}");
    let cases = [
        (Key::Home, 20, 16),
        (Key::End, 20, 31),
        (Key::ArrowUp, 20, 4),
        (Key::ArrowDown, 20, 36),
        // Off the first row goes to the start, and off the last to the end.
        (Key::ArrowUp, 4, 0),
        (Key::ArrowDown, 36, 47),
    ];
    for (key, before, after) in cases {
        let caret = carets_after(&text, TextPos::downstream(before), &[key])[0].byte;
        assert_eq!(caret, after, "{key:?} from {before}");
    }
}

/// Rows that break inside a word share the byte between them, and a motion keeps the caret on the
/// row it names: of 60 `a`s in one word, `n` to a row, End stops after the first row's last and
/// stays, Down goes a row a press, and Home from inside the second row stops at its start and
/// stays. A right-to-left word's rows start and end the same way, though they start on the right.
#[test]
fn motions_in_a_word_that_wraps_keep_to_their_row() {
    let text = "a".repeat(60);
    let from = |byte, keys: &[Key]| carets_after(&text, TextPos::downstream(byte), keys);
    let end = from(0, &[Key::End, Key::End]);
    let n = end[0].byte;
    assert!(0 < n && 2 * n < 60, "premise: three rows, {n} to a row");
    assert_eq!(end, [TextPos::upstream(n); 2]);
    assert_eq!(from(3, &[Key::End]), [TextPos::upstream(n)]);
    assert_eq!(
        from(0, &[Key::ArrowDown, Key::ArrowDown]),
        [TextPos::downstream(n), TextPos::downstream(2 * n)]
    );
    assert_eq!(
        from(n + 3, &[Key::Home, Key::Home]),
        [TextPos::downstream(n); 2]
    );
    assert_eq!(
        from(0, &[Key::End, Key::Home]),
        [TextPos::upstream(n), TextPos::downstream(0)]
    );

    let hebrew = "\u{5e9}".repeat(25);
    let from = |byte, keys: &[Key]| carets_after(&hebrew, TextPos::downstream(byte), keys);
    let n = from(0, &[Key::End])[0].byte;
    assert!(
        25 < n && n < 44,
        "premise: two rows, {n} bytes in the first"
    );
    assert_eq!(from(46, &[Key::Home]), [TextPos::downstream(n)]);
    assert_eq!(from(46, &[Key::End]), [TextPos::upstream(50)]);
}

/// A caret that changes row at one byte is scrolled to and starts its blink over, as any move. A
/// field that shows less than two rows sits on the second; a press past the end of the first, on
/// the strip of it still in view, takes the same byte's other side and brings the first back. Two
/// lines of 14 px text are 2 × 16.796875 px in the 20 px a field of 30 leaves inside its 5 px of
/// padding and border: 13.59375 scrolled.
#[test]
fn a_caret_that_changes_its_side_alone_is_followed() {
    let edit_id = WidgetId::from_hash("low-ed");
    let text = "a".repeat(60);
    let n = carets_after(&text, TextPos::downstream(0), &[Key::End])[0].byte;
    let mut h = Harness::new(UVec2::new(300, 200));
    let mut buf = text;
    let mut frame_at = |h: &mut Harness, secs| {
        h.set_time(Duration::from_secs(secs)).frame(|ui| {
            TextEdit::live(ui, edit_id, &mut buf)
                .multiline(true)
                .size((200.0, 30.0))
                .show(ui);
        });
        let TextEditState { edit, view, .. } = h.state::<TextEditState>(edit_id).unwrap();
        (
            edit.caret,
            view.scroll.offset().y,
            view.last_caret_change.as_secs(),
        )
    };
    h.ui_mut().set_focus(edit_id);
    frame_at(&mut h, 1);
    h.ui_mut()
        .with_state::<TextEditState, _>(edit_id, |_, state| {
            state.edit.caret = TextPos::downstream(n);
        });
    h.frames_mut().request_frame();
    let second = frame_at(&mut h, 2);
    assert_eq!(second, (TextPos::downstream(n), 13.59375, 2));
    h.press(
        h.point_in(edit_id, Vec2::new(190.0, 6.0)),
        PointerButton::Left,
    );
    assert_eq!(frame_at(&mut h, 3), (TextPos::upstream(n), 0.0, 3));
}

/// A field wraps for the width it takes in that same frame. 40 characters of 8 px are 320 px: one
/// line in a field 500 px wide, two in one of 260, the second line as high as the first.
#[test]
fn a_field_wraps_for_the_width_of_its_own_frame() {
    let id = WidgetId::from_hash("wraps");
    let height = |h: &mut Harness| {
        h.step(|ui| {
            TextEdit::live(ui, id, &mut "aaaa ".repeat(8))
                .multiline(true)
                .size((Sizing::FILL, Sizing::HUG))
                .show(ui);
        });
        h.rect(id).unwrap().size.h
    };
    let settled = |width: u32| {
        let mut h = Harness::mono(UVec2::new(width, 200));
        let first = height(&mut h);
        for _ in 0..3 {
            assert_eq!(height(&mut h), first, "{width} from the first frame");
        }
        first
    };
    let (one, two) = (settled(500), settled(260));
    let mut h = Harness::mono(UVec2::new(500, 200));
    height(&mut h);
    for (width, want) in [(260, two), (500, one)] {
        h.resize(UVec2::new(width, 200));
        assert_eq!(height(&mut h), want, "resized to {width}");
    }
    assert_eq!((one, two), (30.0, 49.0));
}

/// A field records again for another width, which its text may wrap in otherwise, and for another
/// height only where the text pans in the old one or the new. Two lines of 14 px text and the
/// field's 5 px of padding and border on each side take 43.59375, and with the caret at their end a
/// lower field scrolls by what it lacks. The frame after shows the same.
#[test]
fn a_field_records_again_for_a_height_only_where_its_text_pans() {
    let id = WidgetId::from_hash("grows");
    let shown = |h: &mut Harness, width: f32, height: f32| {
        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            TextEdit::live(ui, id, &mut String::from("one\ntwo"))
                .multiline(true)
                .size((width, height))
                .show(ui);
        });
        let scroll = h.state::<TextEditState>(id).unwrap().view.scroll.offset();
        (scroll.y, passes)
    };
    let mut h = Harness::new(UVec2::new(300, 200));
    h.ui_mut().set_focus(id);
    shown(&mut h, 200.0, 80.0);
    h.ui_mut().with_state::<TextEditState, _>(id, |_, state| {
        state.edit.caret = TextPos::downstream(7);
    });
    shown(&mut h, 200.0, 80.0);
    for (width, height, scroll, records) in [
        (200.0, 60.0, 0.0, 1),
        (200.0, 44.0, 0.0, 1),
        (200.0, 43.0, 0.59375, 2),
        (200.0, 30.0, 13.59375, 2),
        (200.0, 60.0, 0.0, 2),
        (201.0, 60.0, 0.0, 2),
        (201.0, 70.0, 0.0, 1),
    ] {
        let label = format!("{width} x {height}");
        assert_eq!(shown(&mut h, width, height), (scroll, records), "{label}");
        assert_eq!(shown(&mut h, width, height), (scroll, 1), "{label}: after");
    }
}
