//! IME text: commits typed in place among key presses, split between characters, and the preedit a
//! focused widget reads.

use std::convert::Infallible;

use glam::UVec2;
use palantir_core::{
    Configure, ImePreedit, InputEvent, Key, Modifiers, PointerButton, Span, Ui, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Panel, TextEdit};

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

fn record(ui: &mut Ui<Infallible>, buf: &mut String) {
    TextEdit::live(ui, field(), buf).show(ui);
}

fn next_field() -> WidgetId {
    WidgetId::from_hash("ime-next")
}

/// Two empty fields in a column, the first focused, settled.
#[derive(Debug)]
struct TwoFields {
    h: Harness,
    bufs: [String; 2],
}

impl TwoFields {
    fn new() -> Self {
        let mut fields = Self {
            h: Harness::new(SURFACE),
            bufs: Default::default(),
        };
        fields.frame();
        fields.h.ui_mut().set_focus(field());
        fields.frame();
        fields
    }

    fn frame(&mut self) {
        let Self { h, bufs } = self;
        h.frame(|ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                for (id, buf) in [field(), next_field()].into_iter().zip(&mut *bufs) {
                    TextEdit::live(ui, id, buf).show(ui);
                }
            });
        });
    }

    fn compose(&mut self, text: &str) {
        self.h
            .on_input(InputEvent::ImePreedit(ImePreedit { text, cursor: None }));
    }

    /// What the focused field composes.
    fn composing(&self) -> Option<&str> {
        let ui = self.h.ui();
        let preedit = ui.ime_preedit(ui.focused()?)?;
        Some(preedit.text)
    }
}

/// While IME is on, typing arrives as commits, so a commit, Backspace and commit in one frame apply
/// in that order: `a`, erased, then `b`.
#[test]
fn commits_and_keys_type_in_arrival_order() {
    let FocusedField { mut h, mut buf } = focused_field();
    h.insert_text("a");
    h.key(Key::Backspace);
    h.insert_text("b");
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, "b");
}

/// A composition that starts in the frame of a Tab belongs to the field Tab moves to.
#[test]
fn a_composition_behind_tab_goes_to_the_next_field() {
    let mut fields = TwoFields::new();
    fields.h.key(Key::Tab);
    fields.compose("n");
    fields.frame();
    assert_eq!(fields.h.ui().focused(), Some(next_field()));
    assert_eq!(fields.composing(), Some("n"));
}

/// A click or a Tab ends a composition, and the input method commits it just ahead of what ended
/// it: in one frame with it, the text stays in the field it was composed in, and the next
/// composition is the other field's.
#[test]
fn a_commit_ahead_of_a_move_stays_in_its_field() {
    for (name, key) in [("click", None), ("Tab", Some(Key::Tab))] {
        let mut fields = TwoFields::new();
        fields.compose("한");
        fields.frame();
        assert_eq!(fields.composing(), Some("한"), "{name}");

        fields.h.insert_text("한");
        match key {
            Some(key) => fields.h.key(key),
            None => fields.h.click(fields.h.center_of(next_field())),
        };
        fields.frame();
        assert_eq!(fields.h.ui().focused(), Some(next_field()), "{name}");
        assert_eq!(fields.bufs, ["한", ""], "{name}");
        assert_eq!(fields.composing(), None, "{name}");

        fields.compose("가");
        fields.frame();
        assert_eq!(fields.composing(), Some("가"), "{name}");
        fields.h.insert_text("가");
        fields.frame();
        assert_eq!(fields.bufs, ["한", "가"], "{name}");
    }
}

/// The focus is moving from what may move it, a click, a Tab or the app, until a frame has recorded
/// its holder; typed text, a composition and a move of the pointer leave it where it is.
#[test]
fn the_focus_moves_until_a_frame_records_its_holder() {
    type Step = fn(&mut TwoFields);
    let steps: [(&str, Step, bool); 7] = [
        (
            "typed text",
            |f| {
                f.h.insert_text("a");
            },
            false,
        ),
        ("a composition", |f| f.compose("n"), false),
        (
            "a pointer over the other field",
            |f| {
                f.h.hover(f.h.center_of(next_field()));
            },
            false,
        ),
        (
            "a press on the other field",
            |f| {
                f.h.press(f.h.center_of(next_field()), PointerButton::Left);
            },
            true,
        ),
        (
            "a click on its own field",
            |f| {
                f.h.click(f.h.center_of(field()));
            },
            true,
        ),
        (
            "Tab",
            |f| {
                f.h.key(Key::Tab);
            },
            true,
        ),
        ("the app", |f| f.h.ui_mut().set_focus(next_field()), true),
    ];
    for (name, step, moving) in steps {
        let mut fields = TwoFields::new();
        let is_moving = |fields: &TwoFields| fields.h.window().input().focus_is_moving();
        assert!(!is_moving(&fields), "{name}, before");
        step(&mut fields);
        assert_eq!(is_moving(&fields), moving, "{name}");
        // A press and its release take a frame each.
        fields.frame();
        fields.frame();
        assert!(!is_moving(&fields), "{name}, recorded");
    }
}

/// A commit longer than one press holds splits between characters (3 bytes each, four to a 14-byte
/// press) for a row of presses, and reaches a field whole, control characters dropped and held
/// modifiers ignored: Ctrl held while an input method commits `z` types `z`.
#[test]
fn a_commit_splits_between_characters_and_types_whole() {
    let FocusedField { mut h, mut buf } = focused_field();
    let text = "日本語の文章を入力する";
    h.hold_modifiers(Modifiers::CTRL);
    h.insert_text("日本語の文章を入力する\tz\n");
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(buf, format!("{text}z"));

    let mut h = Harness::acting::<String>(SURFACE);
    let rows = |ui: &mut Ui<String>| {
        Block::new().id(field()).focusable(true).size(10.0).show(ui);
        ui.on_keys(|press| press.text.as_str().to_owned());
    };
    h.frame(rows);
    h.ui_mut().set_focus(field());
    h.insert_text("日本語の文章を入力する\tz\n");
    // 11 three-byte characters and `z`: 4 + 4 + 3 characters, the third piece taking `z`.
    assert_eq!(h.acts(rows), ["日本語の", "文章を入", "力するz"]);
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
    let preedit = h.ui().ime_preedit(field()).expect("a live composition");
    assert_eq!(
        (preedit.text, preedit.cursor),
        ("かな", Some(Span::new(3, 3)))
    );
    assert_eq!(buf, "", "a preedit types nothing");

    // Without the control characters its commit drops, its cursor on the text it was on: `な`, from
    // byte 5 of the event's text and 3 of what is left, and nothing where nothing is.
    for (text, cursor, want) in [
        (
            "か\t\nな\r",
            Span::new(5, 3),
            Some(("かな", Span::new(3, 3))),
        ),
        ("か\tな", Span::new(3, 1), Some(("かな", Span::new(3, 0)))),
        ("\t", Span::new(1, 0), None),
    ] {
        h.on_input(InputEvent::ImePreedit(ImePreedit {
            text,
            cursor: Some(cursor),
        }));
        h.frame(|ui| record(ui, &mut buf));
        let shown = h.ui().ime_preedit(field()).map(|p| (p.text, p.cursor));
        assert_eq!(shown, want.map(|(text, at)| (text, Some(at))), "{text:?}");
    }

    h.insert_text("仮名");
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(h.ui().ime_preedit(field()), None, "a commit ends it");
    assert_eq!(buf, "仮名");

    h.on_input(InputEvent::ImePreedit(ImePreedit {
        text: "か",
        cursor: None,
    }));
    h.frame(|ui| record(ui, &mut buf));
    assert!(h.ui().ime_preedit(field()).is_some());
    h.ui_mut().clear_focus();
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        h.ui().ime_preedit(field()),
        None,
        "it is the focused widget's alone"
    );
    h.ui_mut().set_focus(field());
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        h.ui().ime_preedit(field()),
        None,
        "focus that left retired it"
    );
}

/// A commit behind a held key waits with it, keeping its text (the queue copied it, the host's
/// string being gone), and types after the key.
#[test]
fn a_held_commit_keeps_its_text() {
    let FocusedField { mut h, mut buf } = focused_field();
    h.insert_text("ab");
    // Two command keys: the second waits a frame, and so does everything after it.
    h.key(Key::ArrowLeft);
    h.key(Key::ArrowLeft);
    let owned = String::from("xy");
    h.insert_text(&owned);
    drop(owned);
    h.frame(|ui| record(ui, &mut buf));
    h.frame(|ui| record(ui, &mut buf));
    assert_eq!(
        buf, "xyab",
        "typed where the second ArrowLeft left the caret"
    );
}
