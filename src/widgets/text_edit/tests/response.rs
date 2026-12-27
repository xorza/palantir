use crate::host::harness::test_internals::Passes;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::ui::edit_end::EditEnd;
use crate::widgets::text_edit::TextEditResponse;
use crate::widgets::text_edit::tests::*;

const EDITOR: &str = "response-editor";

/// Drives one frame and keeps each record pass's edges: `WindowFrames::record` re-records on
/// relayout, so a per-frame edge shows only in pass A.
fn frame(h: &mut Harness, buf: &mut String) -> Passes<TextEditResponse> {
    h.frame_passes(|ui| {
        Panel::hstack()
            .auto_id()
            .show(ui, |ui| {
                TextEdit::new(buf)
                    .id(WidgetId::from_hash(EDITOR))
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui)
            })
            .inner
    })
}

#[test]
fn reports_focus_gained_as_a_one_frame_edge() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::new();

    assert!(
        !frame(&mut h, &mut buf).a().focus_gained,
        "unfocused: no gain"
    );
    h.ui_mut().set_focus(id);
    assert!(
        frame(&mut h, &mut buf).a().focus_gained,
        "took focus this frame"
    );
    assert!(
        !frame(&mut h, &mut buf).a().focus_gained,
        "gain clears after one frame"
    );
}

#[test]
fn reports_changed_on_edit_but_not_submit() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::new();

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf); // settle focus
    h.key(Key::Char('x'));
    let s = frame(&mut h, &mut buf);
    assert_eq!(buf, "x");
    assert!(
        s.a().changed && s.a().ended.is_none(),
        "an edit is not a submit"
    );
}

#[test]
fn reports_submitted_on_single_line_enter() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::from("hi");

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf); // settle focus
    h.key(Key::Enter);
    let s = frame(&mut h, &mut buf);
    assert_eq!(
        s.a().ended,
        Some(EditEnd::Submitted),
        "single-line Enter submits"
    );
    assert!(!s.a().changed, "Enter inserts nothing in single-line");
    assert_eq!(buf, "hi", "buffer untouched by the submit");
}

/// `committed` fires once per finished edit; each step is one frame.
#[test]
fn committed_fires_once_per_finished_edit() {
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Type(char),
        Press(Key),
        Blur,
    }
    use Step::{Blur, Press, Type};
    let cases: [(&str, &[Step], &[bool]); 6] = [
        (
            "an edit commits on the blur",
            &[Type('x'), Blur, Type('y')],
            &[false, true, false],
        ),
        ("focus and blur with no edit commit", &[Blur], &[true]),
        ("Enter commits at once", &[Press(Key::Enter)], &[true]),
        (
            "a blur after Enter does not commit again",
            &[Press(Key::Enter), Blur],
            &[true, false],
        ),
        (
            "an edit after Enter commits again on the blur",
            &[Press(Key::Enter), Type('y'), Blur],
            &[true, false, true],
        ),
        (
            "Escape blurs and commits nothing",
            &[Type('x'), Press(Key::Escape), Blur],
            &[false, false, false],
        ),
    ];
    for (label, steps, want) in cases {
        let mut h = Harness::new(SMALL);
        let mut buf = String::new();
        h.ui_mut().set_focus(WidgetId::from_hash(EDITOR));
        assert!(
            !frame(&mut h, &mut buf).a().committed,
            "{label}: focus frame"
        );
        let got: Vec<bool> = steps
            .iter()
            .map(|step| {
                match *step {
                    Type(c) => {
                        h.key(Key::Char(c));
                    }
                    Press(key) => {
                        h.key(key);
                    }
                    Blur => h.ui_mut().clear_focus(),
                }
                frame(&mut h, &mut buf).a().committed
            })
            .collect();
        assert_eq!(got, want, "{label}");
    }
}

#[test]
fn reports_focus_lost_on_blur() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::new();

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf); // settle focus
    h.ui_mut().clear_focus();
    assert!(
        frame(&mut h, &mut buf).a().focus_lost,
        "lost focus this frame"
    );
}

#[test]
fn escape_reports_focus_lost_on_the_blur_frame() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::new();

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf);
    h.key(Key::Escape);
    let escaped = frame(&mut h, &mut buf);
    assert!(
        escaped.a().focus_lost,
        "Escape reports the focus edge immediately"
    );
    assert!(h.ui().focused().is_none());
    assert!(
        !frame(&mut h, &mut buf).a().focus_lost,
        "the edge is not repeated next frame",
    );
}

/// A same-length overwrite must still report `changed`: the signal comes from the mutation
/// choke points, not a length delta.
#[test]
fn reports_changed_on_same_length_overwrite() {
    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::from("a");

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf); // settle focus
    h.hold_modifiers(Modifiers::CTRL);
    h.key(Key::Char('a'));
    h.hold_modifiers(Modifiers::NONE);
    let _ = frame(&mut h, &mut buf);
    h.key(Key::Char('b'));
    let passes = frame(&mut h, &mut buf);
    assert_eq!(buf, "b", "overwrite replaced the selection");
    assert!(passes.a().changed, "same-length overwrite reports changed");
}

/// Disabling a focused editor kicks focus out on the disable frame and drops that frame's keystrokes.
#[test]
fn disabling_a_focused_editor_blurs_and_drops_input() {
    fn disabled_frame(h: &mut Harness, buf: &mut String) -> Passes<TextEditResponse> {
        h.frame_passes(|ui| {
            Panel::hstack()
                .auto_id()
                .show(ui, |ui| {
                    TextEdit::new(buf)
                        .id(WidgetId::from_hash(EDITOR))
                        .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                        .disabled(true)
                        .show(ui)
                })
                .inner
        })
    }

    let mut h = Harness::new(SMALL);
    let id = WidgetId::from_hash(EDITOR);
    let mut buf = String::new();

    h.ui_mut().set_focus(id);
    let _ = frame(&mut h, &mut buf); // settle focus on the enabled editor
    h.key(Key::Char('x'));
    let passes = disabled_frame(&mut h, &mut buf);
    assert_eq!(buf, "", "typing into a disabled editor is dropped");
    assert!(!passes.a().changed, "no change reported");
    assert!(passes.a().focus_lost, "disable frame reports focus_lost");
    assert!(!passes.a().committed, "a blur by disabling commits nothing");
    assert!(h.ui().focused().is_none(), "focus was kicked out");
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
    let scene = |ui: &mut Ui, buf: &mut String, probe: Shortcut| {
        Panel::vstack()
            .id(WidgetId::from_hash("app-root"))
            .input_scope(KeyFilter::ACCELERATOR | KeyFilter::FOCUS)
            .show(ui, |ui| {
                let at_root = ui.shortcut_pressed(probe);
                TextEdit::new(buf)
                    .id(field)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui);
                at_root
            })
            .inner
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
        let mut h = Harness::new(SMALL);
        let mut buf = String::from("hello");
        h.frame(|ui| {
            scene(ui, &mut buf, probe);
        });
        h.ui_mut().set_focus(field);
        // Settles the scope path, which resolves against the previous frame's cascade.
        h.frame(|ui| {
            scene(ui, &mut buf, probe);
        });
        h.hold_modifiers(mods);
        h.key(key);
        let at_root = h.frame_value(|ui| scene(ui, &mut buf, probe));
        assert_eq!(at_root, reaches_root, "{key:?} under {mods:?}");
        assert_eq!(
            h.ui().focused(),
            Some(field),
            "{key:?}: the field keeps focus"
        );
    }
}

/// A buffered field fills its draft from the current value while idle, keeps it through an edit
/// and the blur that ends it, hands it over when a commit changes it, and takes the current value
/// back on Escape. Each case starts at the current value `a`; `Value` changes it before the
/// frame. The first focus puts the caret at the start, so a typed key goes before the value. The
/// want is the frame's `committed_text`, from pass A.
#[test]
fn a_buffered_field_hands_over_a_changed_draft_on_commit() {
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
        let mut h = Harness::new(SMALL);
        let mut cur = "a";
        let frame = |h: &mut Harness, cur: &str| {
            h.frame_passes(|ui| {
                TextEdit::buffered(cur)
                    .id(id)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui)
            })
            .a()
            .clone()
        };
        let first = frame(&mut h, cur).committed_text;
        assert_eq!(first, None, "{label}: first frame");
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
                let edited = frame(&mut h, cur);
                assert_eq!(
                    edited.changed,
                    matches!(step, Type(_) | Erase),
                    "{label}: {step:?} edits only by typing"
                );
                edited.committed_text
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
                let mut text = String::from("x");
                let mut commits = 0;
                let mut h = Harness::mono(UVec2::new(200, 200));
                let mut record = |ui: &mut Ui| {
                    Panel::vstack().auto_id().show(ui, |ui| {
                        for show_field in [field_first, !field_first] {
                            if show_field {
                                let edit = TextEdit::new(&mut text).id(field);
                                let response = edit.multiline(multiline).show(ui);
                                commits += u32::from(response.committed);
                            } else if Button::new().id(button).show(ui).clicked() {
                                ui.set_focus(field);
                            }
                        }
                    });
                };
                h.frame(&mut record);
                h.ui_mut().set_focus(button);
                h.frame(&mut record);
                h.key(key);
                h.prime(3, &mut record);
                assert_eq!(h.ui().focused(), Some(field), "{label}");
                assert_eq!((text.as_str(), commits), ("x", 0), "{label}");
            }
        }
    }
}
