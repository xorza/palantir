use crate::clipboard::test_internals;
use crate::host::harness::test_internals::Passes;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::recorder::Recording;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::menu::Menu;
use crate::widgets::text_edit::tests::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The `row_idx`-th row, separators included, of the open edit menu of the field `id`.
fn menu_row(h: &Harness, id: WidgetId, row_idx: usize) -> WidgetId {
    let menu = h
        .node_of(Menu::menu_id(id))
        .expect("context menu body recorded");
    let tree = h.ui().tree(menu.plane.layer);
    let row = tree
        .children(menu.node)
        .nth(row_idx)
        .unwrap_or_else(|| panic!("menu has no row {row_idx}"));
    tree.records.widget_id()[row.id.idx()]
}

const CUT: usize = 0;
const PASTE: usize = 2;
const SELECT_ALL: usize = 4;

/// The default context menu wires Cut / Copy / Paste / Clear against the host buffer, end to end,
/// and auto-closes.
#[test]
fn context_menu_cut_copy_paste_clear() {
    fn editor_id() -> WidgetId {
        WidgetId::from_hash("ctx-ed")
    }

    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("ctx-ed"))
                .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    fn open_menu_and_record(h: &mut Harness, buf: &mut String) {
        h.command(|commands| Menu::open_at(commands, editor_id(), Vec2::new(20.0, 10.0)));
        h.frame(|ui| body(ui, buf));
    }

    fn click_menu_row(h: &mut Harness, buf: &mut String, row_idx: usize) {
        let row = menu_row(h, editor_id(), row_idx);
        h.click(row);
        h.frame(|ui| body(ui, buf));
    }

    // Select "ell" (caret=4, anchor=1).
    let mut h = Harness::mono(SMALL);
    h.set_clipboard_text("");
    let mut buf = String::from("hello");
    h.frame(|ui| body(ui, &mut buf));
    h.ui_mut()
        .with_state::<TextEditState, _>(editor_id(), |_, state| {
            state.edit.caret = TextPos::downstream(4);
            state.edit.selection = Some(1);
        });

    // Copy: clipboard holds "ell", buffer unchanged, menu closes.
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, 1); // row 1 == Copy
    assert_eq!(buf, "hello", "copy doesn't mutate the buffer");
    assert_eq!(h.clipboard_text().as_deref(), Some("ell"));
    assert!(
        !Menu::is_open(h.ui(), editor_id()),
        "item click auto-closes menu",
    );

    // Cut → buffer drops "ell", caret collapses to selection start.
    h.ui_mut()
        .with_state::<TextEditState, _>(editor_id(), |_, state| {
            state.edit.caret = TextPos::downstream(4);
            state.edit.selection = Some(1);
        });
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, 0); // row 0 == Cut
    assert_eq!(buf, "ho", "cut removes the selection");
    assert_eq!(h.clipboard_text().as_deref(), Some("ell"));
    let state = h.state::<TextEditState>(editor_id()).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 1);
    assert_eq!(state.edit.selection, None);

    // Paste at caret → "h" + "ell" + "o" = "hello".
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, 2); // row 2 == Paste
    assert_eq!(buf, "hello", "paste inserts clipboard at caret");
    let state = h.state::<TextEditState>(editor_id()).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 4, "caret advances past pasted text");

    // Clear: row 5 (3 is the separator, 4 Select All).
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, 5);
    assert_eq!(buf, "");
    let state = h.state::<TextEditState>(editor_id()).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 0);

    // Regression: a `\n`-bearing clipboard pasted via the menu is sanitized like Cmd+V.
    h.set_clipboard_text("foo\nbar");
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, 2); // Paste
    assert_eq!(
        buf, "foo bar",
        "menu Paste must sanitize newlines for single-line editor"
    );

    // Select All is menu-owned while the popup is open; the command stream executes it once and closes.
    open_menu_and_record(&mut h, &mut buf);
    h.hold_modifiers(Modifiers::CTRL);
    h.key(Key::Char('a'));
    h.frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(editor_id()).unwrap().clone();
    assert_eq!(state.edit.selection_range(), Some(0..buf.len()));
    assert!(
        !Menu::is_open(h.ui(), editor_id()),
        "Select All shortcut closes the menu",
    );
}

/// Only the command modifier triggers clipboard shortcuts (Cmd on macOS, Ctrl elsewhere).
#[test]
fn clipboard_shortcuts_apply_keypresses() {
    fn primary(c: char) -> KeyPress {
        KeyPress::with(Key::Char(c), Modifiers::CTRL)
    }

    fn non_primary(c: char) -> KeyPress {
        KeyPress::with(Key::Char(c), Modifiers::ALT)
    }

    let keys = FieldKeys::new(Clipboard::memory());

    keys.clipboard.set_text("");
    let mut text = String::from("hello");
    let mut state = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };

    keys.apply(&mut text, &mut state, primary('c'));
    assert_eq!(text, "hello");
    assert_eq!(keys.clipboard.text().unwrap().as_deref(), Some("ell"));

    keys.apply(&mut text, &mut state, primary('x'));
    assert_eq!(text, "ho");
    assert_eq!(keys.clipboard.text().unwrap().as_deref(), Some("ell"));
    assert_eq!(state.caret.byte, 1);
    assert_eq!(state.selection, None);

    keys.apply(&mut text, &mut state, primary('v'));
    assert_eq!(text, "hello");
    assert_eq!(state.caret.byte, 4);

    // Non-primary modifier triggers nothing (raw Ctrl+C on macOS, Super+C elsewhere); reset and verify a no-op.
    keys.clipboard.set_text("CLIP");
    let mut text2 = String::from("hello");
    let mut state2 = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };
    keys.apply(&mut text2, &mut state2, non_primary('c'));
    assert_eq!(
        keys.clipboard.text().unwrap().as_deref(),
        Some("CLIP"),
        "non-primary must not copy"
    );
    keys.apply(&mut text2, &mut state2, non_primary('v'));
    // Option composes text on macOS, so `c` then `v` type characters; Alt alone types nothing elsewhere. Neither pastes "CLIP".
    let typed = if PLATFORM == Platform::Mac {
        "hcvo"
    } else {
        "hello"
    };
    assert_eq!(text2, typed, "non-primary must not paste");

    // A system clipboard that refuses the copy leaves it in process, so a cut still cuts.
    let refusing = test_internals::ScriptedState {
        reject_writes: true,
        ..test_internals::ScriptedState::default()
    };
    let refusing = FieldKeys::new(Clipboard::over_scripted(test_internals::Scripted(Rc::new(
        RefCell::new(refusing),
    ))));
    let mut cut_text = String::from("hello");
    let mut cut_state = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };
    refusing.apply(&mut cut_text, &mut cut_state, primary('x'));
    assert_eq!(cut_text, "ho");
    assert_eq!(refusing.clipboard.text().unwrap().as_deref(), Some("ell"));

    // A clipboard that cannot answer is not empty: a system clipboard refusing every read, with
    // nothing copied in process to answer for it.
    let unreadable = test_internals::ScriptedState {
        reject_reads: true,
        ..test_internals::ScriptedState::default()
    };
    let rejecting = FieldKeys::new(Clipboard::over_scripted(test_internals::Scripted(Rc::new(
        RefCell::new(unreadable),
    ))));
    let mut rejected_text = String::from("hello");
    let mut rejected_state = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };
    // The paste is dropped whole and the selection stays.
    rejecting.apply(&mut rejected_text, &mut rejected_state, primary('v'));
    assert_eq!(rejected_text, "hello");
    assert_eq!(rejected_state.caret.byte, 4);
    assert_eq!(rejected_state.selection, Some(1));
    assert_eq!(rejected_state.history.undo_len(), 0);
}

/// Multi-line clipboard content collapses every newline run into one space, for both menu Paste
/// and Cmd/Ctrl+V.
#[test]
fn paste_strips_newlines() {
    use crate::widgets::text_edit::unicode::sanitize_single_line;
    let cases: &[(&str, &str)] = &[
        ("ab\ncd", "ab cd"),
        ("ab\rcd", "ab cd"),
        ("ab\r\ncd", "ab cd"),
        ("ab\n\ncd", "ab cd"),
        ("\nab\n", " ab "),
        ("a\u{2029}b", "a b"),
        ("a\r\n\u{85}b\u{2028}", "a b "),
        ("no breaks", "no breaks"),
    ];
    for (input, expected) in cases {
        assert_eq!(
            sanitize_single_line(input),
            *expected,
            "sanitize({input:?})",
        );
    }

    let keys = FieldKeys::new(Clipboard::memory());
    keys.clipboard.set_text("first\r\nsecond\nthird");
    let mut text = String::new();
    let mut state = EditState::default();
    keys.apply(&mut text, &mut state, ctrl_press(Key::Char('v')));
    assert_eq!(text, "first second third");
    assert_eq!(state.caret.byte, text.len());
}

/// `ctrl+c` etc. must not also insert the character.
#[test]
fn clipboard_shortcut_does_not_insert_char() {
    let keys = FieldKeys::new(Clipboard::memory());
    keys.clipboard.set_text("");

    let mut text = String::from("ab");
    let mut state = EditState {
        caret: TextPos::downstream(2),
        ..EditState::default()
    };
    keys.apply(
        &mut text,
        &mut state,
        KeyPress::with(Key::Char('c'), Modifiers::CTRL),
    );
    assert_eq!(text, "ab", "primary+c without a selection is a no-op");
    assert_eq!(state.caret.byte, 2);
}

/// Right-click on the editor opens the menu (secondary click → `Menu::context`).
#[test]
fn secondary_click_opens_text_edit_menu() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            TextEdit::new(buf)
                .id(WidgetId::from_hash("ctx-ed-sec"))
                .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                .show(ui);
        });
    }

    let editor_id = WidgetId::from_hash("ctx-ed-sec");

    let mut h = Harness::mono(SMALL);
    let mut buf = String::from("hi");
    h.frame(|ui| body(ui, &mut buf));
    assert!(!Menu::is_open(h.ui(), editor_id));

    h.right_click(Vec2::new(40.0, 20.0));
    h.frame(|ui| body(ui, &mut buf));
    assert!(
        Menu::is_open(h.ui(), editor_id),
        "secondary click on TextEdit opens its default menu",
    );
}

#[test]
fn open_menu_exclusively_owns_edit_shortcuts() {
    for (key, b_after, copied) in [
        (Key::Char('a'), "menu", None),
        (Key::Char('x'), "", Some("menu")),
    ] {
        let a_id = WidgetId::from_hash("focused-editor");
        let b_id = WidgetId::from_hash("menu-editor");
        let mut h = Harness::mono(UVec2::new(400, 120));
        let mut a = String::from("focused");
        let mut b = String::from("menu");
        let body = |ui: &mut Ui, a: &mut String, b: &mut String| {
            Panel::vstack().auto_id().show(ui, |ui| {
                TextEdit::new(a)
                    .id(a_id)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui);
                TextEdit::new(b)
                    .id(b_id)
                    .size((Sizing::fixed(180.0), Sizing::fixed(40.0)))
                    .show(ui);
            });
        };
        h.frame(|ui| body(ui, &mut a, &mut b));
        h.ui_mut().set_focus(a_id);
        for (id, len) in [(a_id, a.len()), (b_id, b.len())] {
            h.ui_mut().with_state::<TextEditState, _>(id, |_, state| {
                state.edit.caret = TextPos::downstream(len);
                state.edit.selection = Some(0);
            });
        }
        h.command(|commands| Menu::open_at(commands, b_id, Vec2::new(200.0, 20.0)));
        h.frame(|ui| {
            body(ui, &mut a, &mut b);
        });

        h.hold_modifiers(Modifiers::CTRL);
        h.key(key);
        h.frame(|ui| {
            body(ui, &mut a, &mut b);
        });

        assert_eq!(
            a, "focused",
            "{key:?}: the focused editor must not see menu commands"
        );
        assert_eq!(b, b_after, "{key:?}");
        assert_eq!(h.clipboard_text().as_deref(), copied, "{key:?}");
        assert!(!Menu::is_open(h.ui(), b_id), "{key:?}");
    }
}

/// The widgets that hold an edit field.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
    Live,
    Buffered,
    Label,
    Drag,
}

/// What one pass reported of the edit, in the terms every [`Holder`] has.
#[derive(Clone, Debug, Default)]
struct Report {
    committed: bool,
    committed_text: Option<String>,
    focus_lost: bool,
}

/// A holder over `5`, beside another field a press can move the focus to.
#[derive(Debug)]
struct Fixture {
    h: Harness,
    holder: Holder,
    text: String,
    value: f64,
    disabled: bool,
    other: String,
}

impl Fixture {
    fn new(holder: Holder) -> Self {
        let mut h = Harness::mono(UVec2::new(400, 400));
        h.set_clipboard_text("9");
        let mut fixture = Self {
            h,
            holder,
            text: String::from("5"),
            value: 5.0,
            disabled: false,
            other: String::new(),
        };
        fixture.frame();
        fixture
    }

    fn id() -> WidgetId {
        WidgetId::from_hash("menu-session")
    }

    fn other_id() -> WidgetId {
        WidgetId::from_hash("menu-session-other")
    }

    fn frame(&mut self) -> Passes<Report> {
        let Self {
            h,
            holder,
            text,
            value,
            disabled,
            other,
        } = self;
        let size = (Sizing::fixed(100.0), Sizing::fixed(40.0));
        h.frame_passes(|ui| {
            Panel::vstack()
                .auto_id()
                .show(ui, |ui| {
                    TextEdit::new(other)
                        .id(Self::other_id())
                        .size(size)
                        .show(ui);
                    match holder {
                        Holder::Live | Holder::Buffered => {
                            let edit = if *holder == Holder::Live {
                                TextEdit::new(text)
                            } else {
                                TextEdit::buffered(text.as_str())
                            };
                            let edited = edit
                                .id(Self::id())
                                .size(size)
                                .disabled(*disabled)
                                .select_all_on_focus(true)
                                .show(ui);
                            Report {
                                committed: edited.committed,
                                committed_text: edited.committed_text,
                                focus_lost: edited.focus_lost,
                            }
                        }
                        Holder::Label => {
                            let edited = EditableLabel::new(text.as_str())
                                .id(Self::id())
                                .size(size)
                                .disabled(*disabled)
                                .show(ui);
                            Report {
                                committed: edited.committed,
                                committed_text: edited.committed_text,
                                focus_lost: false,
                            }
                        }
                        Holder::Drag => {
                            let edited = DragValue::new(&mut *value)
                                .id(Self::id())
                                .size(size)
                                .disabled(*disabled)
                                .show(ui);
                            Report {
                                committed: edited.committed,
                                ..Report::default()
                            }
                        }
                    }
                })
                .inner
        })
    }

    /// Open the field's editor with its text selected, or focus the field that is always open.
    fn open(&mut self) {
        match self.holder {
            Holder::Live | Holder::Buffered => self.h.ui_mut().set_focus(Self::id()),
            Holder::Label => EditableLabel::start_editing(self.h.ui_mut(), Self::id()),
            Holder::Drag => DragValue::start_editing(self.h.ui_mut(), Self::id()),
        }
        self.frame();
        self.frame();
    }

    fn is_open(&self) -> bool {
        match self.holder {
            Holder::Live | Holder::Buffered => TextEdit::in_session(self.h.ui(), Self::id()),
            Holder::Label => EditableLabel::is_editing(self.h.ui(), Self::id()),
            Holder::Drag => DragValue::is_editing(self.h.ui(), Self::id()),
        }
    }

    /// Run frames, each of which must leave the session as it is.
    fn frames_in_session(&mut self, what: &str) {
        for _ in 0..2 {
            let passes = self.frame();
            assert_eq!(
                passes.count_where(|r| r.committed || r.focus_lost),
                0,
                "{:?}: {what}: {passes:?}",
                self.holder
            );
        }
        assert!(self.is_open(), "{:?}: {what}: still editing", self.holder);
    }

    fn right_click(&mut self) {
        self.h.right_click(Self::id());
        self.frames_in_session("the right click");
        assert!(
            Menu::is_open(self.h.ui(), Self::id()),
            "{:?}: the menu opened",
            self.holder
        );
    }

    /// Press the menu's `row`, run frames, release over it and run frames.
    fn pick(&mut self, row: usize) {
        let row = menu_row(&self.h, Self::id(), row);
        self.h.press(row, PointerButton::Left);
        self.frames_in_session("the press on a row");
        self.h.release(PointerButton::Left);
        self.frames_in_session("the release on a row");
    }

    /// The commits `frames` more frames report, and the text the last one hands over.
    fn commits(&mut self, frames: usize) -> (usize, Option<String>) {
        let mut count = 0;
        let mut text = None;
        for _ in 0..frames {
            let passes = self.frame();
            count += passes.count_where(|r| r.committed);
            if let Some(handed) = &passes.a().committed_text {
                text = Some(handed.clone());
            }
        }
        (count, text)
    }

    /// What the holder ended on: the bound text or number, or for a buffered one the text its
    /// commit handed over.
    fn assert_ended(&self, handed: Option<&str>, want: &str, label: &str) {
        let holder = self.holder;
        match holder {
            Holder::Live => assert_eq!(self.text, want, "{holder:?}: {label}"),
            Holder::Buffered | Holder::Label => {
                assert_eq!(handed, Some(want), "{holder:?}: {label}");
            }
            Holder::Drag => {
                assert_eq!(self.value, want.parse::<f64>().unwrap(), "{label}");
            }
        }
    }
}

const HOLDERS: [Holder; 4] = [Holder::Live, Holder::Buffered, Holder::Label, Holder::Drag];

/// A field's own edit menu is part of its session: Paste by mouse over the selected `5` leaves the
/// editor open with `9` and the focus on the field, no pass reports a commit or a lost focus, and
/// Enter then commits the 9 once.
#[test]
fn a_mouse_pick_keeps_the_session_of_every_field() {
    for holder in HOLDERS {
        let mut f = Fixture::new(holder);
        f.open();
        f.right_click();
        f.pick(PASTE);
        assert!(!Menu::is_open(f.h.ui(), Fixture::id()), "{holder:?}");
        assert_eq!(f.h.ui().focused(), Some(Fixture::id()), "{holder:?}");
        f.h.key(Key::Enter);
        let (commits, handed) = f.commits(2);
        assert_eq!(commits, 1, "{holder:?}: Enter commits once");
        f.assert_ended(handed.as_deref(), "9", "the pasted 9");
    }
}

/// A right click alone starts a session, as a browser focuses a field on it: Select All, then
/// Paste, then Enter in a buffered field nobody focused hands over `9`.
#[test]
fn a_right_click_starts_a_session_of_its_own() {
    let mut f = Fixture::new(Holder::Buffered);
    f.right_click();
    assert_eq!(
        f.h.ui().focused(),
        Some(Fixture::id()),
        "the click focused it"
    );
    f.pick(SELECT_ALL);
    f.right_click();
    f.pick(PASTE);
    f.h.key(Key::Enter);
    assert_eq!(f.commits(2), (1, Some(String::from("9"))));
}

/// A key takes the focus from the field into its menu, and the session holds; Escape closes the menu
/// and the field has its focus back.
#[test]
fn a_menu_that_takes_the_focus_keeps_the_session() {
    let mut f = Fixture::new(Holder::Drag);
    for _ in 0..2 {
        f.h.key(Key::Tab);
        f.frame();
    }
    assert_eq!(f.h.ui().focused(), Some(Fixture::id()), "premise: Tab");
    f.h.key(Key::Enter);
    f.frames_in_session("Enter opens the editor");
    f.right_click();
    f.h.key(Key::ArrowDown);
    f.frames_in_session("Down enters the menu");
    assert!(
        f.h.ui().is_focus_within(Menu::menu_id(Fixture::id())),
        "premise: the menu took the focus"
    );
    f.h.key(Key::Escape);
    f.frames_in_session("Escape in the menu");
    assert!(!Menu::is_open(f.h.ui(), Fixture::id()));
    assert_eq!(f.h.ui().focused(), Some(Fixture::id()));
}

/// A press on a row that is off, Cut with nothing selected, and an Escape that closes the menu keep
/// every field's session.
#[test]
fn a_press_on_a_disabled_row_keeps_the_session() {
    for holder in HOLDERS {
        let mut f = Fixture::new(holder);
        f.open();
        f.h.key(Key::End);
        f.frames_in_session("End drops the selection");
        f.right_click();
        f.pick(CUT);
        assert!(
            Menu::is_open(f.h.ui(), Fixture::id()),
            "{holder:?}: premise: the row is off"
        );
        f.h.key(Key::Escape);
        f.frames_in_session("Escape");
        assert!(!Menu::is_open(f.h.ui(), Fixture::id()), "{holder:?}");
        assert_eq!(f.h.ui().focused(), Some(Fixture::id()), "{holder:?}");
    }
}

/// A press on another field while the menu is open closes the menu alone, as the menu's catcher
/// lies over that field: the session goes on, with the typed 7 uncommitted. The next press there
/// ends it, committing the 7 once, and the other field keeps the focus.
#[test]
fn a_press_outside_the_menu_closes_the_menu_alone() {
    for holder in HOLDERS {
        let mut f = Fixture::new(holder);
        f.open();
        f.h.key(Key::Char('7'));
        f.frames_in_session("typing");
        f.right_click();
        let elsewhere = Vec2::new(50.0, 20.0);
        f.h.click(elsewhere);
        f.frames_in_session("the press that closes the menu");
        assert!(!Menu::is_open(f.h.ui(), Fixture::id()), "{holder:?}");
        assert_eq!(f.h.ui().focused(), Some(Fixture::id()), "{holder:?}");
        f.h.press(elsewhere, PointerButton::Left);
        let (commits, handed) = f.commits(2);
        f.h.release(PointerButton::Left);
        assert_eq!(f.commits(2).0, 0, "{holder:?}: the press alone commits");
        assert_eq!(commits, 1, "{holder:?}");
        f.assert_ended(handed.as_deref(), "7", "the typed 7");
        assert!(!f.is_open(), "{holder:?}: the session ended");
        assert_eq!(f.h.ui().focused(), Some(Fixture::other_id()), "{holder:?}");
    }
}

/// A field disabled under its open menu closes it and commits nothing, and the menu stays closed
/// once the field is enabled again.
#[test]
fn a_field_disabled_under_its_menu_closes_it_for_good() {
    for holder in HOLDERS {
        let mut f = Fixture::new(holder);
        f.open();
        f.right_click();
        f.disabled = true;
        assert_eq!(f.commits(2).0, 0, "{holder:?}");
        assert!(
            !Menu::is_open(f.h.ui(), Fixture::id()),
            "{holder:?}: closed"
        );
        assert_eq!(f.h.ui().focused(), None, "{holder:?}");
        f.disabled = false;
        assert_eq!(f.commits(2).0, 0, "{holder:?}");
        assert!(
            f.h.node_of(Menu::menu_id(Fixture::id())).is_none(),
            "{holder:?}: no menu comes back"
        );
    }
}

/// A commit the app asks for hands over what every field holds once, the 7 typed in that frame with
/// it, and leaves the edit going with its focus and caret, also under the field's own menu; the
/// blur after it commits nothing more, and with no field in a session nobody answers.
#[test]
fn an_asked_commit_leaves_the_edit_going() {
    for holder in HOLDERS {
        for menu in [false, true] {
            let label = format!("{holder:?}, menu {menu}");
            let mut f = Fixture::new(holder);
            assert!(!TextEdit::request_commit(f.h.ui_mut()), "{label}: idle");
            let owes = |f: &Fixture| TextEdit::open_field(f.h.ui());
            assert_eq!(owes(&f), None, "{label}: idle");
            f.open();
            f.h.key(Key::Char('3'));
            f.frame();
            f.h.key(Key::Char('7'));
            if menu {
                f.frame();
                f.right_click();
            }
            assert!(TextEdit::request_commit(f.h.ui_mut()), "{label}");
            let (commits, handed) = f.commits(3);
            assert_eq!(commits, 1, "{label}");
            f.assert_ended(handed.as_deref(), "37", &label);
            assert!(f.is_open(), "{label}: still editing");
            assert_eq!(f.h.ui().focused(), Some(Fixture::id()), "{label}");
            assert_eq!(Menu::is_open(f.h.ui(), Fixture::id()), menu, "{label}");
            let edit = &f.h.state::<TextEditState>(Fixture::id()).unwrap().edit;
            assert_eq!((edit.caret.byte, edit.selection), (2, None), "{label}");

            assert_eq!(owes(&f), Some(Fixture::id()), "{label}");
            TextEdit::blur(f.h.ui_mut(), Fixture::id());
            assert_eq!(
                owes(&f),
                Some(Fixture::id()),
                "{label}: until it records the blur"
            );
            assert_eq!(f.commits(2).0, 0, "{label}: the blur owes nothing");
            assert!(!f.is_open(), "{label}: closed");
            assert_eq!(owes(&f), None, "{label}: closed");
            assert!(!TextEdit::request_commit(f.h.ui_mut()), "{label}: over");
        }
    }
}

/// The edit goes on from the commit the app asked for: Escape comes back to it, and a draft that is
/// no number commits nothing and stays open on the value the edit began from.
#[test]
fn a_number_edit_goes_on_from_the_asked_commit() {
    for (typed, value, commits) in [("7", 7.0, 1), ("abc", 5.0, 0)] {
        let mut f = Fixture::new(Holder::Drag);
        f.open();
        f.h.type_text(typed);
        f.frame();
        assert!(TextEdit::request_commit(f.h.ui_mut()), "{typed}");
        assert_eq!((f.commits(2).0, f.value), (commits, value), "{typed}");
        assert!(f.is_open(), "{typed}");
        f.h.type_text("8");
        f.frame();
        f.h.key(Key::Escape);
        assert_eq!((f.commits(2).0, f.value), (0, value), "{typed}: Escape");
        assert!(!f.is_open(), "{typed}");
    }
}
