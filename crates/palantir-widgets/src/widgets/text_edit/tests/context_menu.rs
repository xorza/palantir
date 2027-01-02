use crate::tests_kit::harness_kit::Moves;
use crate::tests_kit::typed::Typed;
use crate::widgets::drag_value::DragValue;
use crate::widgets::edit::Edit;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::text_edit::edit_menu::EditMenu;
use crate::widgets::text_edit::tests::*;
use palantir_core::PointerButton;

/// The middle of `label` in the open edit menu of the field `id`.
fn menu_row<A: 'static>(h: &Harness<A>, id: WidgetId, label: &str) -> Vec2 {
    let mut rows = h.drawn(EditMenu::menu_id(id)).into_iter();
    let row = rows.find_map(|draw| Words::read(&draw).filter(|words| words.text == label));
    row.unwrap_or_else(|| panic!("no row {label}"))
        .rect
        .center()
}

/// The default context menu wires Cut / Copy / Paste / Clear against the host buffer, end to end,
/// and auto-closes.
#[test]
fn context_menu_cut_copy_paste_clear() {
    const EDITOR_ID: WidgetId = WidgetId::named("ctx-ed");

    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, WidgetId::from_hash("ctx-ed"), buf)
                .size((180.0, 40.0))
                .show(ui);
        });
    }

    fn open_menu_and_record(h: &mut Harness, buf: &mut String) {
        h.command(|commands| Menu::open_at(commands, EDITOR_ID, Vec2::new(20.0, 10.0)));
        h.prime(2, |ui| body(ui, buf));
    }

    fn click_menu_row(h: &mut Harness, buf: &mut String, label: &str) {
        let row = menu_row(h, EDITOR_ID, label);
        h.click(row);
        h.frame(|ui| body(ui, buf));
    }

    // Select "ell" (caret=4, anchor=1).
    let mut h = harness_kit::mono(UVec2::new(300, 300));
    h.set_clipboard_text("");
    let mut buf = String::from("hello");
    h.frame(|ui| body(ui, &mut buf));
    select(&mut h, EDITOR_ID, 1, 4);

    // Copy: clipboard holds "ell", buffer unchanged, menu closes.
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, "Copy");
    assert_eq!(buf, "hello", "copy doesn't mutate the buffer");
    assert_eq!(h.clipboard_text().as_deref(), Some("ell"));
    assert!(
        !Menu::is_open(h.window(), EDITOR_ID),
        "item click auto-closes menu",
    );

    // Cut → buffer drops "ell", caret collapses to selection start.
    select(&mut h, EDITOR_ID, 1, 4);
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, "Cut");
    assert_eq!(buf, "ho", "cut removes the selection");
    assert_eq!(h.clipboard_text().as_deref(), Some("ell"));
    let state = h.state::<TextEditState>(EDITOR_ID).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 1);
    assert_eq!(state.edit.selection, None);

    // Paste at caret → "h" + "ell" + "o" = "hello".
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, "Paste");
    assert_eq!(buf, "hello", "paste inserts clipboard at caret");
    let state = h.state::<TextEditState>(EDITOR_ID).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 4, "caret advances past pasted text");

    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, "Clear");
    assert_eq!(buf, "");
    let state = h.state::<TextEditState>(EDITOR_ID).unwrap().clone();
    assert_eq!(state.edit.caret.byte, 0);

    // Regression: a `\n`-bearing clipboard pasted via the menu is sanitized like Cmd+V.
    h.set_clipboard_text("foo\nbar");
    open_menu_and_record(&mut h, &mut buf);
    click_menu_row(&mut h, &mut buf, "Paste");
    assert_eq!(
        buf, "foo bar",
        "menu Paste must sanitize newlines for single-line editor"
    );

    // Select All is menu-owned while the popup is open; the command stream executes it once and closes.
    open_menu_and_record(&mut h, &mut buf);
    h.hold_modifiers(Modifiers::CTRL);
    h.key(Key::Char('a'));
    h.frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(EDITOR_ID).unwrap().clone();
    assert_eq!(state.edit.selection_range(), Some(0..buf.len()));
    assert!(
        !Menu::is_open(h.window(), EDITOR_ID),
        "Select All shortcut closes the menu",
    );
}

/// Only the command modifier triggers clipboard shortcuts (Cmd on macOS, Ctrl elsewhere).
#[test]
fn clipboard_shortcuts_apply_keypresses() {
    fn primary(c: char) -> KeyPress {
        chord(Key::Char(c), Modifiers::CTRL)
    }

    fn non_primary(c: char) -> KeyPress {
        chord(Key::Char(c), Modifiers::ALT)
    }

    let mut keys = FieldKeys::new();

    keys.h.set_clipboard_text("");
    let mut text = String::from("hello");
    let mut state = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };

    keys.apply(&mut text, &mut state, primary('c'));
    assert_eq!(text, "hello");
    assert_eq!(keys.h.clipboard_text().as_deref(), Some("ell"));

    keys.apply(&mut text, &mut state, primary('x'));
    assert_eq!(text, "ho");
    assert_eq!(keys.h.clipboard_text().as_deref(), Some("ell"));
    assert_eq!(state.caret.byte, 1);
    assert_eq!(state.selection, None);

    keys.apply(&mut text, &mut state, primary('v'));
    assert_eq!(text, "hello");
    assert_eq!(state.caret.byte, 4);

    // Non-primary modifier triggers nothing (raw Ctrl+C on macOS, Super+C elsewhere); reset and verify a no-op.
    keys.h.set_clipboard_text("CLIP");
    let mut text2 = String::from("hello");
    let mut state2 = EditState {
        caret: TextPos::downstream(4),
        selection: Some(1),
        ..EditState::default()
    };
    keys.apply(&mut text2, &mut state2, non_primary('c'));
    assert_eq!(
        keys.h.clipboard_text().as_deref(),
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

    let mut keys = FieldKeys::new();
    keys.h.set_clipboard_text("first\r\nsecond\nthird");
    let mut text = String::new();
    let mut state = EditState::default();
    keys.apply(&mut text, &mut state, ctrl_press(Key::Char('v')));
    assert_eq!(text, "first second third");
    assert_eq!(state.caret.byte, text.len());
}

/// `ctrl+c` etc. must not also insert the character.
#[test]
fn clipboard_shortcut_does_not_insert_char() {
    let mut keys = FieldKeys::new();
    keys.h.set_clipboard_text("");

    let mut text = String::from("ab");
    let mut state = EditState {
        caret: TextPos::downstream(2),
        ..EditState::default()
    };
    keys.apply(
        &mut text,
        &mut state,
        chord(Key::Char('c'), Modifiers::CTRL),
    );
    assert_eq!(text, "ab", "primary+c without a selection is a no-op");
    assert_eq!(state.caret.byte, 2);
}

/// Right-click on the editor opens the menu (secondary click → `Menu::context`).
#[test]
fn secondary_click_opens_text_edit_menu() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, WidgetId::from_hash("ctx-ed-sec"), buf)
                .size((180.0, 40.0))
                .show(ui);
        });
    }

    let editor_id = WidgetId::from_hash("ctx-ed-sec");

    let mut h = harness_kit::mono(SMALL);
    let mut buf = String::from("hi");
    h.frame(|ui| body(ui, &mut buf));
    assert!(!Menu::is_open(h.window(), editor_id));

    h.right_click(Vec2::new(40.0, 20.0));
    h.frame(|ui| body(ui, &mut buf));
    assert!(
        Menu::is_open(h.window(), editor_id),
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
        let mut h = harness_kit::mono(UVec2::new(400, 120));
        let mut a = String::from("focused");
        let mut b = String::from("menu");
        let body = |ui: &mut Ui, a: &mut String, b: &mut String| {
            Panel::vstack().auto_id().show(ui, |ui| {
                field::live(ui, a_id, a).size((180.0, 40.0)).show(ui);
                field::live(ui, b_id, b).size((180.0, 40.0)).show(ui);
            });
        };
        h.frame(|ui| body(ui, &mut a, &mut b));
        h.focus(a_id);
        for (id, len) in [(a_id, a.len()), (b_id, b.len())] {
            select(&mut h, id, 0, len);
        }
        h.command(|commands| Menu::open_at(commands, b_id, Vec2::new(200.0, 20.0)));
        h.prime(2, |ui| {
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
        assert!(!Menu::is_open(h.window(), b_id), "{key:?}");
    }
}

/// The widgets that hold an edit field.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
    /// A field of an app that takes each edit.
    Live,
    /// A field of one that takes commits alone.
    Committed,
    Label,
    Drag,
}

/// The app's value as text, whatever the [`Holder`].
#[derive(Debug)]
struct Kept {
    holder: Holder,
    text: String,
}

impl Moves<Kept> for Typed {
    fn apply(&self, kept: &mut Kept) {
        match (self, kept.holder) {
            (Self::Changed(text), Holder::Live | Holder::Drag)
            | (Self::Committed(text), Holder::Committed | Holder::Label) => {
                kept.text.clone_from(text);
            }
            _ => {}
        }
    }
}

/// A holder over `5`, beside another field a press can move the focus to.
#[derive(Debug)]
struct Fixture {
    h: Harness<Typed>,
    kept: Kept,
    disabled: bool,
}

impl Fixture {
    fn new(holder: Holder) -> Self {
        let mut h = harness_kit::acting(UVec2::new(400, 400));
        h.set_clipboard_text("9");
        let text = String::from("5");
        let mut fixture = Self {
            h,
            kept: Kept { holder, text },
            disabled: false,
        };
        fixture.frame();
        fixture
    }

    const ID: WidgetId = WidgetId::named("menu-session");

    const OTHER_ID: WidgetId = WidgetId::named("menu-session-other");

    fn frame(&mut self) -> Vec<Typed> {
        let Self { h, kept, disabled } = self;
        let disabled = *disabled;
        let size = (Sizing::fixed(100.0), Sizing::fixed(40.0));
        h.frame_moving(kept, |ui, kept| {
            Panel::vstack()
                .auto_id()
                .show(ui, |ui: &mut palantir_core::Ui<Typed>| {
                    TextEdit::new("").id(Self::OTHER_ID).size(size).show(ui);
                    let text = kept.text.as_str();
                    match kept.holder {
                        Holder::Live | Holder::Committed => {
                            let field = TextEdit::new(text)
                                .id(Self::ID)
                                .size(size)
                                .disabled(disabled)
                                .select_all_on_focus(true);
                            Typed::rows(field.show(ui), ui);
                        }
                        Holder::Label => {
                            let label = EditableLabel::new(text)
                                .id(Self::ID)
                                .size(size)
                                .disabled(disabled);
                            Typed::rows(label.show(ui), ui);
                        }
                        Holder::Drag => {
                            DragValue::new(text.parse::<f64>().unwrap())
                                .id(Self::ID)
                                .size(size)
                                .disabled(disabled)
                                .show(ui)
                                .on_event(ui, |edit| match edit {
                                    Edit::Changed(value) => Typed::Changed(value.to_string()),
                                    Edit::Committed(value) => Typed::Committed(value.to_string()),
                                });
                        }
                    }
                });
        })
    }

    /// Open the field's editor with its text selected, or focus the field that is always open.
    fn open(&mut self) {
        match self.kept.holder {
            Holder::Live | Holder::Committed => self.h.focus(Self::ID),
            Holder::Label => {
                self.h
                    .command(|commands| EditableLabel::start_editing(commands, Self::ID));
            }
            Holder::Drag => {
                self.h
                    .command(|commands| DragValue::start_editing(commands, Self::ID));
            }
        }
        self.frame();
        self.frame();
    }

    fn is_open(&self) -> bool {
        match self.kept.holder {
            Holder::Live | Holder::Committed => TextEdit::is_editing(self.h.window(), Self::ID),
            Holder::Label => EditableLabel::is_editing(self.h.window(), Self::ID),
            Holder::Drag => DragValue::is_editing(self.h.window(), Self::ID),
        }
    }

    /// Run frames, each of which must leave the session as it is.
    fn frames_in_session(&mut self, what: &str) {
        for _ in 0..2 {
            let given = self.frame();
            assert!(
                given.iter().all(|event| matches!(event, Typed::Changed(_))),
                "{:?}: {what}: {given:?}",
                self.kept.holder
            );
        }
        assert!(
            self.is_open(),
            "{:?}: {what}: still editing",
            self.kept.holder
        );
    }

    fn right_click(&mut self) {
        self.h.right_click(Self::ID);
        self.frames_in_session("the right click");
        assert!(
            Menu::is_open(self.h.window(), Self::ID),
            "{:?}: the menu opened",
            self.kept.holder
        );
    }

    /// Press the menu's `row`, run frames, release over it and run frames.
    fn pick(&mut self, row: &str) {
        let row = menu_row(&self.h, Self::ID, row);
        self.h.press(row, PointerButton::Left);
        self.frames_in_session("the press on a row");
        self.h.release(PointerButton::Left);
        self.frames_in_session("the release on a row");
    }

    /// What the next frames commit.
    fn commits(&mut self) -> Vec<String> {
        let mut commits = Vec::new();
        for _ in 0..3 {
            for event in self.frame() {
                if let Typed::Committed(text) = event {
                    commits.push(text);
                }
            }
        }
        commits
    }
}

const HOLDERS: [Holder; 4] = [Holder::Live, Holder::Committed, Holder::Label, Holder::Drag];

/// A field's own edit menu is part of its session: Paste by mouse over the selected `5` leaves the
/// editor open with `9` and the focus on the field, nothing commits or ends, and
/// Enter then commits the 9 once.
#[test]
fn a_mouse_pick_keeps_the_session_of_every_field() {
    for holder in HOLDERS {
        let mut f = Fixture::new(holder);
        f.open();
        f.right_click();
        f.pick("Paste");
        assert!(!Menu::is_open(f.h.window(), Fixture::ID), "{holder:?}");
        assert_eq!(f.h.window().focused(), Some(Fixture::ID), "{holder:?}");
        f.h.key(Key::Enter);
        assert_eq!(f.commits(), ["9"], "{holder:?}: Enter commits once");
        assert_eq!(f.kept.text, "9", "{holder:?}");
    }
}

/// A right click alone starts a session, as a browser focuses a field on it: Select All, then
/// Paste, then Enter in a field nobody focused commits `9`.
#[test]
fn a_right_click_starts_a_session_of_its_own() {
    let mut f = Fixture::new(Holder::Committed);
    f.right_click();
    assert_eq!(
        f.h.window().focused(),
        Some(Fixture::ID),
        "the click focused it"
    );
    f.pick("Select All");
    f.right_click();
    f.pick("Paste");
    f.h.key(Key::Enter);
    assert_eq!(f.commits(), ["9"]);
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
    assert_eq!(f.h.window().focused(), Some(Fixture::ID), "premise: Tab");
    f.h.key(Key::Enter);
    f.frames_in_session("Enter opens the editor");
    f.right_click();
    f.h.key(Key::ArrowDown);
    f.frames_in_session("Down enters the menu");
    assert!(
        f.h.window().is_focus_within(EditMenu::menu_id(Fixture::ID)),
        "premise: the menu took the focus"
    );
    f.h.key(Key::Escape);
    f.frames_in_session("Escape in the menu");
    assert!(!Menu::is_open(f.h.window(), Fixture::ID));
    assert_eq!(f.h.window().focused(), Some(Fixture::ID));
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
        f.pick("Cut");
        assert!(
            Menu::is_open(f.h.window(), Fixture::ID),
            "{holder:?}: premise: the row is off"
        );
        f.h.key(Key::Escape);
        f.frames_in_session("Escape");
        assert!(!Menu::is_open(f.h.window(), Fixture::ID), "{holder:?}");
        assert_eq!(f.h.window().focused(), Some(Fixture::ID), "{holder:?}");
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
        assert!(!Menu::is_open(f.h.window(), Fixture::ID), "{holder:?}");
        assert_eq!(f.h.window().focused(), Some(Fixture::ID), "{holder:?}");
        f.h.press(elsewhere, PointerButton::Left);
        assert_eq!(f.commits(), ["7"], "{holder:?}");
        f.h.release(PointerButton::Left);
        assert_eq!(f.commits(), [""; 0], "{holder:?}: the press alone commits");
        assert_eq!(f.kept.text, "7", "{holder:?}");
        assert!(!f.is_open(), "{holder:?}: the session ended");
        assert_eq!(
            f.h.window().focused(),
            Some(Fixture::OTHER_ID),
            "{holder:?}"
        );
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
        assert_eq!(f.commits(), [""; 0], "{holder:?}");
        assert!(
            !Menu::is_open(f.h.window(), Fixture::ID),
            "{holder:?}: closed"
        );
        assert_eq!(f.h.window().focused(), None, "{holder:?}");
        f.disabled = false;
        assert_eq!(f.commits(), [""; 0], "{holder:?}");
        assert!(
            f.h.layout_rect(EditMenu::menu_id(Fixture::ID)).is_none(),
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
            f.h.command(UiCommands::commit_edit);
            assert_eq!(f.commits(), [""; 0], "{label}: idle");
            f.open();
            f.h.key(Key::Char('3'));
            f.h.key(Key::Char('7'));
            f.frame();
            if menu {
                f.right_click();
            }
            f.h.command(UiCommands::commit_edit);
            assert_eq!(f.commits(), ["37"], "{label}");
            assert_eq!(f.kept.text, "37", "{label}");
            assert!(f.is_open(), "{label}: still editing");
            assert_eq!(f.h.window().focused(), Some(Fixture::ID), "{label}");
            assert_eq!(Menu::is_open(f.h.window(), Fixture::ID), menu, "{label}");
            let edit = &f.h.state::<TextEditState>(Fixture::ID).unwrap().edit;
            assert_eq!((edit.caret.byte, edit.selection), (2, None), "{label}");

            if menu {
                f.h.key(Key::Escape);
                f.frames_in_session("Escape");
            }
            f.h.command(UiCommands::clear_focus);
            assert_eq!(f.commits(), [""; 0], "{label}: the blur owes nothing");
            assert!(!f.is_open(), "{label}: closed");
            f.h.command(UiCommands::commit_edit);
            assert_eq!(f.commits(), [""; 0], "{label}: over");
        }
    }
}

/// The edit goes on from the commit the app asked for: Escape comes back to it, and a draft that is
/// no number commits nothing and stays open on the value the edit began from.
#[test]
fn a_number_edit_goes_on_from_the_asked_commit() {
    for (typed, value) in [("7", "7"), ("abc", "5")] {
        let mut f = Fixture::new(Holder::Drag);
        f.open();
        f.h.type_text(typed);
        f.frame();
        f.h.command(UiCommands::commit_edit);
        let commits: &[&str] = if typed == value { &[value] } else { &[] };
        assert_eq!(f.commits(), commits, "{typed}");
        assert_eq!(f.kept.text, value, "{typed}");
        assert!(f.is_open(), "{typed}");
        f.h.type_text("8");
        f.frame();
        f.h.key(Key::Escape);
        assert_eq!(f.commits(), [""; 0], "{typed}: Escape");
        assert_eq!(f.kept.text, value, "{typed}: Escape");
        assert!(!f.is_open(), "{typed}");
    }
}

/// A field shows one menu: the app's where the app puts one on it, else its own, by a right click
/// and by a call, which then moves it. The focus that leaves through the app's menu ends the
/// session, as through any other widget, and through the field's own it does not.
#[test]
fn an_apps_menu_on_a_field_replaces_the_fields_own() {
    const FIELD: WidgetId = WidgetId::named("menu-field");
    let at = Vec2::new(60.0, 10.0);
    for app in [false, true] {
        for call in [false, true] {
            let case = format!("app's {app}, by a call {call}");
            let mut h = harness_kit::mono(UVec2::new(300, 300));
            let mut record = |ui: &mut Ui| {
                let field = TextEdit::new("hello").id(FIELD).show(ui);
                if app {
                    Menu::context(&field).show(ui, |ui| {
                        MenuItem::new("row").show(ui);
                    });
                }
            };
            let shown = |h: &Harness| {
                [EditMenu::menu_id(FIELD), Menu::menu_id(FIELD)]
                    .map(|menu| h.layout_rect(menu).map(|rect| rect.min))
            };
            h.frame(&mut record);
            for (to, call) in [(at, call), (at + Vec2::new(20.0, 5.0), true)] {
                if call {
                    h.command(|commands| Menu::open_at(commands, FIELD, to));
                } else {
                    h.right_click(to);
                }
                // The field's own, opened by a call, waits a frame for an app's.
                h.prime(2, &mut record);
                let want = if app {
                    [None, Some(to)]
                } else {
                    [Some(to), None]
                };
                assert_eq!(shown(&h), want, "{case}");
            }
            assert!(Menu::is_open(h.window(), FIELD), "{case}");

            h.command(|commands| commands.focus(FIELD));
            h.prime(2, &mut record);
            h.key(Key::ArrowDown);
            h.frame(&mut record);
            let menu = if app {
                Menu::menu_id(FIELD)
            } else {
                EditMenu::menu_id(FIELD)
            };
            assert!(h.window().is_focus_within(menu), "{case}");
            let held = h.state::<TextEditState>(FIELD).unwrap().in_session();
            assert_eq!(held, !app, "{case}");

            h.command(|commands| Menu::close(commands, FIELD));
            h.frame(&mut record);
            assert_eq!(shown(&h), [None; 2], "{case}");
            assert!(!Menu::is_open(h.window(), FIELD), "{case}");
        }
    }
}
