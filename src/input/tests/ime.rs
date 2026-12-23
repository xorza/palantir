//! IME text: commits typed in place among key presses, split between characters, and the preedit a
//! focused widget reads.

use crate::common::span::Span;
use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::watch::KeyboardWake;
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use glam::UVec2;

const SURFACE: UVec2 = UVec2::new(300, 80);

fn field() -> WidgetId {
    WidgetId::from_hash("ime-field")
}

/// A focused, empty field, settled: the harness and the field's bound text.
#[derive(Debug)]
struct FocusedField {
    h: Harness,
    buf: String,
}

fn focused_field() -> FocusedField {
    let mut h = Harness::new(SURFACE);
    let mut buf = String::new();
    h.frame(|ui| record(ui, &mut buf));
    h.ui_mut().set_focus(field());
    h.frame(|ui| record(ui, &mut buf));
    FocusedField { h, buf }
}

fn record(ui: &mut Ui, buf: &mut String) {
    TextEdit::new(buf).id(field()).show(ui);
}

/// While IME is on, typing arrives as commits, so a commit, Backspace and commit in one frame apply
/// in that order: `a`, erased, then `b`.
#[test]
fn commits_and_keys_type_in_arrival_order() {
    let FocusedField { mut h, mut buf } = focused_field();
    h.on_input(InputEvent::ImeCommit("a"));
    h.key(Key::Backspace);
    h.on_input(InputEvent::ImeCommit("b"));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, "b");
}

/// A composition that starts in the frame of a Tab belongs to the field Tab moves to.
#[test]
fn a_composition_behind_tab_goes_to_the_next_field() {
    let next = WidgetId::from_hash("ime-next");
    let mut bufs = [String::new(), String::new()];
    let mut h = Harness::new(SURFACE);
    let mut record = |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            for (id, buf) in [field(), next].into_iter().zip(&mut bufs) {
                TextEdit::new(buf).id(id).show(ui);
            }
        });
    };
    h.frame(&mut record);
    h.ui_mut().set_focus(field());
    h.frame(&mut record);
    h.key(Key::Tab);
    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "n",
        cursor: None,
    }));
    h.frame(&mut record);
    assert_eq!(h.ui().focus(), Some(next));
    assert_eq!(h.ui().ime_preedit().map(|preedit| preedit.text), Some("n"));
}

/// A commit longer than one press holds splits between characters (3 bytes each, four to a 14-byte
/// press) and arrives whole, control characters dropped and held modifiers ignored: Ctrl held while
/// an input method commits `z` types `z`.
#[test]
fn a_commit_splits_between_characters_and_types_whole() {
    let FocusedField { mut h, mut buf } = focused_field();
    let text = "日本語の文章を入力する";
    h.hold_modifiers(Modifiers::CTRL);
    h.on_input(InputEvent::ImeCommit("日本語の文章を入力する\tz\n"));
    let pieces = h.frame_value(|ui| {
        let pieces: Vec<String> = ui
            .keyboard_events(KeyboardWake::NONE)
            .iter()
            .map(|press| press.text.as_str().to_owned())
            .collect();
        record(ui, &mut buf);
        pieces
    });
    // 11 three-byte characters and `z`: 4 + 4 + 3 characters, the third piece taking `z`.
    assert_eq!(pieces, ["日本語の", "文章を入", "力するz"]);
    assert_eq!(buf, format!("{text}z"));
}

/// The preedit belongs to the focused widget: read as the last event left it, its cursor a byte
/// range, gone once committed or when focus is lost, and for good once focus settles elsewhere.
#[test]
fn the_preedit_is_a_level_for_the_focused_widget() {
    let FocusedField { mut h, mut buf } = focused_field();
    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "かな",
        cursor: Some(Span::new(3, 3)),
    }));
    h.frame(|ui| record(ui, &mut buf));
    let preedit = h.ui().ime_preedit().expect("a live composition");
    assert_eq!(
        (preedit.text, preedit.cursor),
        ("かな", Some(Span::new(3, 3)))
    );
    assert_eq!(buf, "", "a preedit types nothing");

    h.on_input(InputEvent::ImeCommit("仮名"));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(h.ui().ime_preedit(), None, "a commit ends it");
    assert_eq!(buf, "仮名");

    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "か",
        cursor: None,
    }));
    h.frame(|ui| record(ui, &mut buf));
    assert!(h.ui().ime_preedit().is_some());
    h.ui_mut().clear_focus();
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        h.ui().ime_preedit(),
        None,
        "it is the focused widget's alone"
    );
    h.ui_mut().set_focus(field());
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(h.ui().ime_preedit(), None, "focus that left retired it");
}

/// A commit behind a held key waits with it, keeping its text (the queue copied it, the host's
/// string being gone), and types after the key.
#[test]
fn a_held_commit_keeps_its_text() {
    let FocusedField { mut h, mut buf } = focused_field();
    h.on_input(InputEvent::ImeCommit("ab"));
    // Two command keys: the second waits a frame, and so does everything after it.
    h.key(Key::ArrowLeft);
    h.key(Key::ArrowLeft);
    let owned = String::from("xy");
    h.on_input(InputEvent::ImeCommit(&owned));
    drop(owned);
    h.frame(|ui| record(ui, &mut buf));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        buf, "xyab",
        "typed where the second ArrowLeft left the caret"
    );
}
