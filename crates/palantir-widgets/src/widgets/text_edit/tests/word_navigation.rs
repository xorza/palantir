use crate::widgets::text_edit::tests::*;
use std::ops;

#[test]
fn word_boundary_helpers_step_word_then_skip_whitespace() {
    let cases: &[(&str, &str, usize, usize, usize)] = &[
        ("ascii_word_then_space", "hello world", 0, 5, 0),
        ("from_inside_word", "hello world", 2, 5, 0),
        ("at_word_end_skips_to_next", "hello world", 5, 11, 0),
        ("from_space_skips_to_next_word", "hello world", 6, 11, 0),
        ("end_of_text_is_terminal", "hello world", 11, 11, 6),
        ("leading_whitespace", "  hello", 0, 7, 0),
        ("punctuation_is_own_class", "hello, world", 5, 6, 0),
        ("from_after_punct", "hello, world", 6, 12, 5),
        ("empty_string", "", 0, 0, 0),
        // UAX #29 word boundaries, not a per-codepoint class test.
        ("number_keeps_its_decimal_point", "3.14 x", 0, 4, 0),
        ("apostrophe_stays_inside_the_word", "don't", 0, 5, 0),
        // From inside a word its marks are still its own.
        ("inside_past_an_apostrophe", "don't", 4, 5, 0),
        ("inside_before_a_decimal_point", "3.14 x", 1, 4, 0),
        ("a_line_break_is_whitespace", "ab\ncd", 3, 5, 0),
        ("underscore_joins_an_identifier", "foo_bar baz", 0, 7, 0),
        // Each mark is its own segment upstream; a caret crosses the whole arrow.
        ("punctuation_run_crosses_as_one", "-->", 0, 3, 0),
        // Han has no dictionary in UAX #29's default, so one character is
        // one word; the katakana run is one.
        ("cjk_splits_at_real_boundaries", "日本語テキスト", 0, 3, 0),
        (
            "cjk_backward_stops_at_the_katakana_run",
            "日本語テキスト",
            21,
            21,
            9,
        ),
    ];
    for (label, text, from, want_next, want_prev) in cases {
        assert_eq!(
            next_word_boundary(text, *from),
            *want_next,
            "{label}: next_word_boundary",
        );
        assert_eq!(
            prev_word_boundary(text, *from),
            *want_prev,
            "{label}: prev_word_boundary",
        );
    }
}

#[test]
fn word_range_at_picks_anchor_kind() {
    let cases: &[(&str, &str, usize, ops::Range<usize>)] = &[
        ("inside_word", "hello world", 3, 0..5),
        ("at_word_start", "hello world", 0, 0..5),
        ("at_word_end_is_the_space_after", "hello world", 5, 5..5),
        (
            "between_words_at_space_picks_word_after",
            "hello world",
            6,
            6..11,
        ),
        ("on_punctuation_selects_punct_run", "a,,b", 1, 1..3),
        ("on_whitespace_returns_empty", "  ", 1, 1..1),
        ("empty_text", "", 0, 0..0),
        ("end_of_buffer_holds_nothing", "hello world", 11, 11..11),
        ("number_selects_whole", "3.14 x", 1, 0..4),
        ("punctuation_run_selects_whole", "-->", 1, 0..3),
        ("cjk_selects_one_word", "日本語テキスト", 0, 0..3),
        ("cjk_selects_the_katakana_run", "日本語テキスト", 9, 9..21),
    ];
    for (label, text, byte, want) in cases {
        assert_eq!(word_range_at(text, *byte), want.clone(), "{label}");
    }
}

/// A triple-click's hard line in "one\ntwo\n\nthree": inside the second line, on its first byte
/// and on its last edge, all 4..7; the empty third line is 8..8; the last line runs to the end;
/// the first starts at 0.
#[test]
fn line_range_at_takes_the_hard_line() {
    let text = "one\ntwo\n\nthree";
    for (byte, want) in [
        (5, 4..7),
        (4, 4..7),
        (7, 4..7),
        (8, 8..8),
        (10, 9..14),
        (14, 9..14),
        (1, 0..3),
    ] {
        assert_eq!(line_range_at(text, byte), want, "at {byte}");
    }
    assert_eq!(line_range_at("", 0), 0..0);
    // Each break ends a line, `\r\n` as one: the byte between its two is on the line before it.
    for (text, byte, want) in [
        ("ab\r\ncd", 1, 0..2),
        ("ab\r\ncd", 2, 0..2),
        ("ab\r\ncd", 3, 0..2),
        ("ab\r\ncd", 4, 4..6),
        ("ab\rcd", 4, 3..5),
        ("ab\n\rcd", 3, 3..3),
        ("ab\u{2029}cd", 2, 0..2),
        ("ab\u{2029}cd", 6, 5..7),
    ] {
        assert_eq!(line_range_at(text, byte), want, "{text:?} at {byte}");
    }
}

/// A triple-click selects the hard line in a multi-line field and the whole buffer in a
/// single-line one.
#[test]
fn a_triple_click_selects_the_line_in_a_multi_line_field() {
    for (multiline, want) in [(true, (4, 7)), (false, (0, 13))] {
        let mut text = String::from("one\ntwo\nthree");
        let mut state = EditState::default();
        let mut editor = Editor::new(
            &mut text,
            &mut state,
            EditRules {
                multiline,
                max_chars: None,
            },
            Duration::ZERO,
        );
        editor.press(TextPos::downstream(5), 3, CaretMove::Collapse);
        assert_eq!(
            (state.selection, state.caret.byte),
            (Some(want.0), want.1),
            "multiline {multiline}"
        );
    }
}

#[test]
fn apply_key_word_navigation_cases() {
    // Single-line apply_key. label, buf, caret, key, want_caret, want_selection.
    #[expect(
        clippy::type_complexity,
        reason = "one table row, named by the comment above"
    )]
    let cases: &[(&str, &str, usize, KeyPress, usize, Option<usize>)] = &[
        (
            "right_jumps_to_word_end",
            "hello world",
            0,
            ctrl_press(Key::ArrowRight),
            5,
            None,
        ),
        (
            "right_from_word_end_skips_whitespace",
            "hello world",
            5,
            ctrl_press(Key::ArrowRight),
            11,
            None,
        ),
        (
            "left_jumps_to_word_start",
            "hello world",
            11,
            ctrl_press(Key::ArrowLeft),
            6,
            None,
        ),
        (
            "left_from_word_start_jumps_over_space",
            "hello world",
            6,
            ctrl_press(Key::ArrowLeft),
            0,
            None,
        ),
        (
            "shift_right_extends_selection",
            "hello world",
            0,
            ctrl_shift_press(Key::ArrowRight),
            5,
            Some(0),
        ),
        (
            "shift_left_extends_selection",
            "hello world",
            11,
            ctrl_shift_press(Key::ArrowLeft),
            6,
            Some(11),
        ),
    ];
    for (label, buf, caret, key, want_caret, want_selection) in cases {
        let mut s = String::from(*buf);
        let mut state = EditState {
            caret: TextPos::downstream(*caret),
            ..Default::default()
        };
        apply_key(&mut s, &mut state, *key);
        assert_eq!(state.caret.byte, *want_caret, "{label}: caret");
        assert_eq!(state.selection, *want_selection, "{label}: selection");
        assert_eq!(s, *buf, "{label}: buffer must not mutate");
    }
}
