use std::fmt::Display;

use crate::host::harness::test_internals::{Moves, Taking};
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui;
use crate::ui::commands::Commands;
use crate::ui::edit_end::EditEnd;
use crate::ui::routes::OpenEdit;
use crate::ui::window::Window;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::text_edit::test_internals::Typed;
use crate::widgets::text_edit::test_internals::Typed::{Changed, Committed, Ended};
use crate::widgets::text_edit::tests::*;

const EDITOR: &str = "response-editor";

fn field(ui: &mut ui::Ui<Typed>, text: &str, disabled: bool) {
    TextEdit::new(text)
        .id(WidgetId::from_hash(EDITOR))
        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
        .disabled(disabled)
        .show(ui)
        .typed(ui);
}

/// One frame of an app that takes each change, with what the field gave it.
fn frame(h: &mut Harness<Typed>, text: &mut String) -> Vec<Typed> {
    h.frame_over(text, |ui, text| field(ui, text, false))
}

fn changed(text: &str) -> Typed {
    Changed(text.to_owned())
}

fn committed(text: &str) -> Typed {
    Committed(text.to_owned())
}

/// What a field gives for each step, one frame a step, from `"a"` with the caret at the start: each
/// edit once, also one that leaves the length; a commit for an edit that ends, or is let go of by
/// Enter, with the text left other than the last commit; and one end for each session, and for each
/// Enter, after which the session goes on.
#[test]
fn a_field_gives_each_edit_commit_and_end_once() {
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Type(char),
        Press(Key),
        SelectAll,
        Blur,
    }
    use Step::{Blur, Press, SelectAll, Type};
    /// A name, the steps, and what each gives.
    type Case<'a> = (&'a str, &'a [Step], &'a [&'a [Typed]]);
    let submitted = || Ended(EditEnd::Submitted);
    let blurred = || Ended(EditEnd::Blurred);
    let canceled = || Ended(EditEnd::Canceled);
    let cases: [Case<'_>; 8] = [
        (
            "an edit commits on the blur",
            &[Type('x'), Blur, Type('y')],
            &[&[changed("xa")], &[committed("xa"), blurred()], &[]],
        ),
        ("a blur with no edit", &[Blur], &[&[blurred()]]),
        (
            "Enter with no edit",
            &[Press(Key::Enter)],
            &[&[submitted()]],
        ),
        (
            "a blur after Enter does not commit again",
            &[Type('x'), Press(Key::Enter), Blur],
            &[
                &[changed("xa")],
                &[committed("xa"), submitted()],
                &[blurred()],
            ],
        ),
        (
            "an edit after Enter commits again on the blur",
            &[Press(Key::Enter), Type('y'), Blur],
            &[
                &[submitted()],
                &[changed("ya")],
                &[committed("ya"), blurred()],
            ],
        ),
        (
            "Escape blurs and commits nothing",
            &[Type('x'), Press(Key::Escape), Blur],
            &[&[changed("xa")], &[canceled()], &[]],
        ),
        (
            "an edit taken back commits nothing",
            &[Type('x'), Press(Key::Backspace), Blur],
            &[&[changed("xa")], &[changed("a")], &[blurred()]],
        ),
        (
            "an overwrite of one length",
            &[SelectAll, Type('b'), Blur],
            &[&[], &[changed("b")], &[committed("b"), blurred()]],
        ),
    ];
    let id = WidgetId::from_hash(EDITOR);
    for (label, steps, want) in cases {
        let mut h = Harness::acting(SMALL);
        let mut text = String::from("a");
        assert_eq!(frame(&mut h, &mut text), [], "{label}: idle");
        h.ui_mut().set_focus(id);
        assert_eq!(frame(&mut h, &mut text), [], "{label}: the focus");
        for (step, want) in steps.iter().zip(want) {
            match *step {
                Type(c) => {
                    h.key(Key::Char(c));
                }
                Press(key) => {
                    h.key(key);
                }
                SelectAll => {
                    h.key(Shortcut::ctrl('a'));
                }
                Blur => h.ui_mut().clear_focus(),
            }
            assert_eq!(frame(&mut h, &mut text), *want, "{label}: {step:?}");
        }
    }
}

/// Every edge of one frame acts, in the order it came: a field typed into, submitted, typed into
/// again and left hands over both texts, and the app that takes them shows the last.
#[test]
fn the_edges_of_one_frame_act_in_order() {
    let mut h = Harness::acting(SMALL);
    let mut text = String::from("a");
    frame(&mut h, &mut text);
    h.ui_mut().set_focus(WidgetId::from_hash(EDITOR));
    frame(&mut h, &mut text);
    h.key(Key::Char('x'));
    h.key(Key::Enter);
    h.key(Key::Char('y'));
    h.key(Key::Escape);
    let mut got = Vec::new();
    for _ in 0..4 {
        got.extend(frame(&mut h, &mut text));
    }
    let want = [
        changed("xa"),
        committed("xa"),
        Ended(EditEnd::Submitted),
        changed("xya"),
        Ended(EditEnd::Canceled),
    ];
    assert_eq!(got, want);
    assert_eq!(h.ui().focused(), None);
}

/// Disabling a focused editor takes the focus out on the disabling frame, and what was typed for it
/// after that goes nowhere: the session drops with no event.
#[test]
fn disabling_a_focused_editor_drops_its_session() {
    let mut h = Harness::acting(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut text = String::new();
    frame(&mut h, &mut text);
    h.ui_mut().set_focus(id);
    h.key(Key::Char('x'));
    assert_eq!(frame(&mut h, &mut text), [changed("x")]);
    let got = h.frame_over(&mut text, |ui, text| field(ui, text, true));
    assert_eq!(got, []);
    assert!(h.ui().focused().is_none(), "the focus went out");
    h.key(Key::Char('y'));
    let got = h.frame_over(&mut text, |ui, text| field(ui, text, true));
    assert_eq!(got, []);
    assert_eq!(text, "x");
}

/// Every chord `TextEdit` binds as an editing action must classify as [`KeyClass::Edit`], or a focused editor
/// stops taking it and the app steals it mid-edit; pins the hand-kept `key_class::EDIT_CHORDS`.
#[test]
fn every_edit_action_chord_is_edit_class() {
    use crate::primitives::input::key_class::KeyClass;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::widgets::text_edit::edit_action::EditAction;

    let actions = [
        EditAction::Undo,
        EditAction::Redo,
        EditAction::SelectAll,
        EditAction::Cut,
        EditAction::Copy,
        EditAction::Paste,
        EditAction::Clear,
    ];
    let mut checked = 0;
    for action in actions {
        let Some(shortcut) = action.shortcut() else {
            continue;
        };
        // `Shortcut` matches on the physical key, so classify the press as the router sees it.
        let press = KeyPress {
            key: shortcut.key,
            mods: shortcut.mods.held(),
            repeat: false,
            physical: shortcut.key,
            text: KeyText::EMPTY,
            pointer: None,
        };
        assert_eq!(
            press.class(),
            KeyClass::Edit,
            "{action:?} binds {shortcut:?}, which a focused field must take",
        );
        checked += 1;
    }
    assert_eq!(checked, 6, "six of the seven actions carry a chord");
}

/// A focused field takes only the keys it acts on: arrows and Home/End move its caret, so an app
/// root misses them; Tab, Shift+Tab, page keys and Ctrl+Tab reach the root's own scope (which
/// must declare one and take `FOCUS`).
#[test]
fn a_focused_field_yields_the_keys_it_does_not_act_on() {
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

    let field = WidgetId::from_hash(EDITOR);
    let scene = |ui: &mut ui::Ui<()>, buf: &mut String, probe: Shortcut| {
        Panel::vstack()
            .id(WidgetId::from_hash("app-root"))
            .input_scope(KeyFilter::ACCELERATOR | KeyFilter::FOCUS)
            .show(ui, |ui| {
                ui.on_shortcut(probe, |_| ());
                TextEdit::live(ui, field, buf)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui);
            });
    };
    let shift = Modifiers::SHIFT;
    let ctrl = Modifiers::CTRL;
    for (key, mods, probe_mods, reaches_root) in [
        (Key::ArrowLeft, Modifiers::NONE, ShortcutMods::NONE, false),
        (Key::End, Modifiers::NONE, ShortcutMods::NONE, false),
        (Key::Tab, Modifiers::NONE, ShortcutMods::NONE, true),
        (Key::Tab, shift, ShortcutMods::SHIFT, true),
        (Key::PageDown, Modifiers::NONE, ShortcutMods::NONE, true),
        (Key::Tab, ctrl, ShortcutMods::CTRL, true),
    ] {
        let probe = Shortcut::new(probe_mods, key);
        let mut h = Harness::acting(SMALL);
        let mut buf = String::from("hello");
        h.frame(|ui| scene(ui, &mut buf, probe));
        h.ui_mut().set_focus(field);
        // Settles the scope path, which resolves against the previous frame's cascade.
        h.frame(|ui| scene(ui, &mut buf, probe));
        h.hold_modifiers(mods);
        h.key(key);
        let at_root = h.acts(|ui| scene(ui, &mut buf, probe));
        assert_eq!(
            at_root.len(),
            usize::from(reaches_root),
            "{key:?} under {mods:?}"
        );
        assert_eq!(
            h.ui().focused(),
            Some(field),
            "{key:?}: the field keeps focus"
        );
    }
}

/// An app that takes only commits: the field fills its draft from the current value while idle,
/// keeps it through an edit and the blur that ends it, hands it over when a commit changes it, and
/// takes the current value back on Escape. Each case starts at the current value `a`; `Value`
/// changes it before the frame. The first focus puts the caret at the start, so a typed key goes
/// before the value. The want is the text the frame commits.
#[test]
fn a_field_holds_its_draft_from_an_app_that_takes_commits() {
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Focus,
        Type(char),
        Press(Key),
        /// Backspace.
        Erase,
        SelectAll,
        Blur,
        Value(&'static str),
    }
    use Step::{Blur, Erase, Focus, Press, SelectAll, Type, Value};
    type Case = (
        &'static str,
        &'static [Step],
        &'static [Option<&'static str>],
    );
    let cases: [Case; 15] = [
        (
            "an edit commits on Enter",
            &[Focus, Type('x'), Press(Key::Enter)],
            &[None, None, Some("xa")],
        ),
        (
            "an edit survives the blur frame and commits on it",
            &[Focus, Type('x'), Blur],
            &[None, None, Some("xa")],
        ),
        (
            "a commit with no change hands nothing over",
            &[Focus, Press(Key::Enter), Blur],
            &[None, None, None],
        ),
        (
            "Escape drops the draft; the next session starts at the value",
            &[
                Focus,
                Type('x'),
                Press(Key::Escape),
                Focus,
                Type('y'),
                Press(Key::Enter),
            ],
            &[None, None, None, None, None, Some("ay")],
        ),
        (
            "an idle field takes a new value",
            &[Value("b"), Focus, Type('x'), Press(Key::Enter)],
            &[None, None, None, Some("xb")],
        ),
        (
            "a focused field keeps its draft over a new value",
            &[Focus, Type('x'), Value("z"), Press(Key::Enter)],
            &[None, None, None, Some("xa")],
        ),
        (
            "a focused field nothing was typed in takes a new value and commits nothing",
            &[Focus, Value("z"), Blur],
            &[None, None, None],
        ),
        (
            "an edit after a new value is of that one",
            &[Focus, Value("z"), Type('x'), Press(Key::Enter)],
            &[None, None, None, Some("xz")],
        ),
        (
            "an edit taken back leaves none, so the field takes a new value",
            &[Focus, Type('x'), Erase, Value("z"), Blur],
            &[None, None, None, None, None],
        ),
        (
            "a text selected whole is selected anew, and the first key replaces it",
            &[Focus, SelectAll, Value("zz"), Type('x'), Press(Key::Enter)],
            &[None, None, None, None, Some("x")],
        ),
        (
            "a line break in the value shows as a space and is no edit",
            &[Value("a\nb"), Focus, Press(Key::Enter)],
            &[None, None, None],
        ),
        (
            "an edit over a line break hands over the one line",
            &[Value("a\nb"), Focus, Type('x'), Press(Key::Enter)],
            &[None, None, None, Some("xa b")],
        ),
        (
            "an adopted edit follows the next value, and the edit after it is of that one",
            &[
                Focus,
                Type('x'),
                Press(Key::Enter),
                Value("xa"),
                Value("z"),
                Type('y'),
                Press(Key::Enter),
            ],
            &[None, None, Some("xa"), None, None, None, Some("zy")],
        ),
        (
            "a refused edit stands, for the next edit to go on from",
            &[
                Focus,
                Type('x'),
                Press(Key::Enter),
                Value("a"),
                Type('y'),
                Press(Key::Enter),
            ],
            &[None, None, Some("xa"), None, None, Some("xya")],
        ),
        (
            "an edit the caller answers with another text shows that text",
            &[Focus, Type('x'), Press(Key::Enter), Value("XA"), Blur],
            &[None, None, Some("xa"), None, None],
        ),
    ];
    let id = WidgetId::from_hash(EDITOR);
    for (label, steps, want) in cases {
        let mut h = Harness::acting(SMALL);
        let mut cur = "a";
        let frame = |h: &mut Harness<Typed>, cur: &str| {
            h.frame(|ui| field(ui, cur, false));
            h.take_actions()
        };
        assert_eq!(frame(&mut h, cur), [], "{label}: first frame");
        let got: Vec<Option<String>> = steps
            .iter()
            .map(|step| {
                match *step {
                    Focus => h.ui_mut().set_focus(id),
                    Type(c) => {
                        h.key(Key::Char(c));
                    }
                    Press(key) => {
                        h.key(key);
                    }
                    Erase => {
                        h.key(Key::Backspace);
                    }
                    SelectAll => {
                        h.hold_modifiers(Modifiers::CTRL);
                        h.key(Key::Char('a'));
                        h.hold_modifiers(Modifiers::NONE);
                    }
                    Blur => h.ui_mut().clear_focus(),
                    Value(value) => cur = value,
                }
                let given = frame(&mut h, cur);
                assert_eq!(
                    given.iter().any(|event| matches!(event, Changed(_))),
                    matches!(step, Type(_) | Erase),
                    "{label}: {step:?} edits only by typing"
                );
                given.into_iter().find_map(|event| match event {
                    Committed(text) => Some(text),
                    Changed(_) | Ended(_) => None,
                })
            })
            .collect();
        let want: Vec<Option<String>> = want.iter().map(|w| w.map(str::to_owned)).collect();
        assert_eq!(got, want, "{label}");
    }
}

/// The key that clicks a button is not the field's the click focuses, whichever is recorded first:
/// Space types nothing, and Enter neither submits nor breaks the line.
#[test]
fn the_key_that_moved_focus_to_a_field_is_not_the_fields() {
    use crate::widgets::button::Button;

    let [button, field] = ["button", "field"].map(WidgetId::from_hash);
    for multiline in [false, true] {
        for field_first in [false, true] {
            for key in [Key::Char(' '), Key::Enter] {
                let label = format!("multiline {multiline}, field first {field_first}, {key:?}");
                let mut given = Vec::new();
                let mut app = Taking::new(
                    (),
                    |(), typed: Option<String>, _: &Window, commands: &mut Commands<_>| match typed
                    {
                        Some(text) => given.push(text),
                        None => commands.focus(field),
                    },
                    |ui, ()| {
                        Panel::vstack().auto_id().show(ui, |ui| {
                            for show_field in [field_first, !field_first] {
                                if show_field {
                                    let edit = TextEdit::new("x").id(field).multiline(multiline);
                                    edit.show(ui)
                                        .on_change(ui, |text| Some(text.to_owned()))
                                        .on_commit(ui, |text| Some(text.to_owned()));
                                } else {
                                    Button::new().id(button).show(ui).on_click(ui, |_| None);
                                }
                            }
                        });
                    },
                );
                let mut h = Harness::acting(UVec2::new(200, 200));
                h.frame_app(&mut app);
                h.ui_mut().set_focus(button);
                h.frame_app(&mut app);
                h.key(key);
                for _ in 0..3 {
                    h.frame_app(&mut app);
                }
                assert_eq!(h.ui().focused(), Some(field), "{label}");
                assert_eq!(TextEdit::draft(h.ui(), field), Some("x"), "{label}");
                assert_eq!(given, [""; 0], "{label}");
            }
        }
    }
}

/// A save chord over an open field, label or number saves what was typed: the commit comes ahead of
/// it. A zoom chord, which leaves the edit, gives itself alone. The edit goes on past both, and a
/// letter behind a paste lands behind it.
#[test]
fn a_chord_takes_what_was_typed_and_the_edit_goes_on() {
    /// What the app was told, in its words.
    #[derive(Debug, PartialEq)]
    struct Told(String);

    impl Moves<String> for Told {
        fn apply(&self, text: &mut String) {
            if let Some(changed) = self.0.strip_prefix("change ") {
                changed.clone_into(text);
            }
        }
    }

    fn told(what: &str, value: impl Display) -> Told {
        Told(format!("{what} {value}"))
    }

    type Show = fn(&mut ui::Ui<Told>, WidgetId, &str);
    type Open = fn(&mut Harness<Told>, WidgetId);

    let shows: [(&str, Show, Open); 3] = [
        (
            "field",
            |ui, id, text| {
                let field = TextEdit::new(text)
                    .id(id)
                    .select_all_on_focus(true)
                    .show(ui);
                field
                    .on_change(ui, |text| told("change", text))
                    .on_commit(ui, |text| told("commit", text));
            },
            |h, id| h.command(|commands| commands.focus(id)),
        ),
        (
            "label",
            |ui, id, text| {
                let label = EditableLabel::new(text).id(id).show(ui);
                label
                    .on_change(ui, |text| told("change", text))
                    .on_commit(ui, |text| told("commit", text));
            },
            |h, id| h.command(|commands| EditableLabel::start_editing(commands, id)),
        ),
        (
            "number",
            |ui, id, text| {
                let number = DragValue::new(text.parse::<i64>().unwrap()).id(id).show(ui);
                number
                    .on_change(ui, |number| told("change", number))
                    .on_commit(ui, |number| told("commit", number));
            },
            |h, id| h.command(|commands| DragValue::start_editing(commands, id)),
        ),
    ];
    let id = WidgetId::from_hash(EDITOR);
    for (label, show, open) in shows {
        let mut h = Harness::acting::<Told>(SMALL);
        h.set_clipboard_text("12");
        let mut text = "5".to_owned();
        let mut frame = |h: &mut Harness<Told>| {
            let given = h.frame_over(&mut text, |ui, text| {
                Panel::vstack().auto_id().show(ui, |ui| show(ui, id, text));
                let save = Shortcut::ctrl('S');
                ui.on_shortcut(save, |_| Told("save".to_owned()));
                let zoom = Shortcut::ctrl('P');
                ui.on_shortcut_with(zoom, OpenEdit::Keep, |_| Told("zoom".to_owned()));
            });
            given.into_iter().map(|told| told.0).collect::<Vec<_>>()
        };
        frame(&mut h);
        open(&mut h, id);
        frame(&mut h);

        h.key(Key::Char('7'));
        h.key(Shortcut::ctrl('P'));
        assert_eq!(frame(&mut h), ["change 7", "zoom"], "{label}");
        h.key(Shortcut::ctrl('S'));
        assert_eq!(frame(&mut h), ["commit 7", "save"], "{label}");
        h.key(Shortcut::ctrl('S'));
        assert_eq!(frame(&mut h), ["save"], "{label}: nothing typed since");

        assert!(TextEdit::in_session(h.ui(), id), "{label}: still open");
        h.key(Shortcut::ctrl('V'));
        h.key(Key::Char('3'));
        let given = [frame(&mut h), frame(&mut h)].concat();
        assert_eq!(TextEdit::draft(h.ui(), id), Some("7123"), "{label}");
        assert_eq!(given.last().unwrap(), "change 7123", "{label}");
    }
}
