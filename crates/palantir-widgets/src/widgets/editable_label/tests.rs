use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::tests_kit::taking::Taking;
use crate::tests_kit::typed::Typed;
use crate::tests_kit::typed::Typed::{Changed, Committed, Ended};
use crate::theme::Theme;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;
use palantir_core::{
    Align, Chrome, ColorScheme, Commands, Configure, EditEnd, HAlign, InputEvent, Key, KeyText,
    PointerButton, Response, Sizing, SlotDefaults, Spacing, TextShaper, WidgetId,
};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

fn record(ui: &mut Ui<Typed>, id: WidgetId, editable: bool) -> Response<TextEvent> {
    let label = EditableLabel::new("Alpha").id(id).editable(editable);
    Typed::rows(label.show(ui), ui)
}

/// One frame of the label, with what it gave its app, which keeps "Alpha" whatever is committed.
fn frame(h: &mut Harness<Typed>, id: WidgetId, editable: bool) -> Vec<Typed> {
    h.frame(|ui| {
        record(ui, id, editable);
    });
    h.take_actions()
}

fn start_editing<A: 'static>(h: &mut Harness<A>, id: WidgetId) {
    h.command(|commands| EditableLabel::start_editing(commands, id));
}

fn changed(text: &str) -> Typed {
    Changed(text.to_owned())
}

fn committed(text: &str) -> Typed {
    Committed(text.to_owned())
}

/// A harness whose display does not snap, so rects compare exactly.
fn harness<A: 'static>() -> Harness<A> {
    let surface = UVec2::new(300, 100);
    let builder = Harness::builder(surface).actions();
    let h = builder.shaper(TextShaper::mono()).pixel_snap(false).build();
    harness_kit::dressed(h, harness_kit::theme())
}

fn held(key: Key) -> InputEvent<'static> {
    InputEvent::KeyDown {
        key,
        repeat: true,
        physical: key,
        text: KeyText::EMPTY,
    }
}

fn open(h: &mut Harness<Typed>, id: WidgetId) {
    let hit = h.rect(id).expect("label arranged").center();
    h.double_click(hit);
    for _ in 0..2 {
        assert_eq!(frame(h, id, true), []);
    }
    assert!(EditableLabel::is_editing(h.window(), id), "premise: open");
}

/// The label holds its rect across the swap to its editor and back, for the default theme, with
/// its padding and border, for a flat one, for one with a margin, for a padding the caller sets,
/// and for a font size the caller sets, which reaches the editor too; in the flat one the text sits
/// on the label's leading edge, where the editor draws it. An empty label is as high as one with
/// text: the stock line, 19.203125 px, floors both at its 20 px block, inside the padding.
#[test]
fn the_label_and_its_editor_take_one_rect() {
    let flat = {
        let mut theme = Theme::stock(ColorScheme::Dark).widgets.text_edit;
        theme.defaults = SlotDefaults {
            padding: Spacing::ZERO,
            margin: Spacing::ZERO,
            ..theme.defaults
        };
        for look in theme.looks.each_mut() {
            look.chrome = Chrome::NONE;
        }
        theme
    };
    let set_in = {
        let mut theme = flat.clone();
        theme.defaults.margin = Spacing::all(4.0);
        theme
    };
    let mut heights = Vec::new();
    for (name, style, padding, font_size, margin) in [
        ("default", None, None, None, None),
        ("flat", Some(&flat), None, None, None),
        (
            "padded",
            None,
            Some(Spacing::new(9.0, 3.0, 5.0, 7.0)),
            None,
            None,
        ),
        ("large", None, None, Some(30.0), None),
        ("placed", None, None, None, Some(Vec2::new(11.0, 13.0))),
        ("set in", Some(&set_in), None, None, None),
    ] {
        for text in ["Ab", ""] {
            let name = format!("{name} {text:?}");
            let id = WidgetId::from_hash(("label-rect", name.as_str()));
            let mut h = harness::<Infallible>();
            let show = |ui: &mut Ui<Infallible>| {
                let mut label = EditableLabel::new(text).id(id).style(style);
                if let Some(padding) = padding {
                    label = label.padding(padding);
                }
                if let Some(px) = font_size {
                    label = label.font_size(px);
                }
                if let Some(margin) = margin {
                    label = label.margin((margin.x, margin.y));
                }
                label.show(ui);
            };
            h.frame(show);
            let idle = h.rect(id).expect("label arranged");
            heights.push(idle.size.h);
            let themed = style.map_or(0.0, |style| style.defaults.margin.left());
            assert_eq!(
                idle.min,
                margin.unwrap_or_else(|| Vec2::splat(themed)),
                "{name}: inside its margin"
            );
            if style.is_some() {
                let text = h.rect(id.with("label")).expect("text arranged");
                assert_eq!(text.min.x, idle.min.x, "{name}: text on the leading edge");
            }
            let hit = idle.center();
            for _ in 0..2 {
                h.click(hit);
                h.frame(show);
            }
            let is_open = |h: &Harness| EditableLabel::is_editing(h.window(), id);
            assert!(is_open(&h), "{name}: the editor opened");
            assert_eq!(h.rect(id), Some(idle), "{name}: the editor's rect");
            // The first Escape drops the selection the editor opened with, the second the edit.
            for _ in 0..2 {
                h.key(Key::Escape);
                h.frame(show);
            }
            assert!(!is_open(&h), "{name}: Escape closed the editor");
            assert_eq!(h.rect(id), Some(idle), "{name}: the label's rect again");
        }
    }
    for [text, empty] in heights.as_chunks::<2>().0 {
        assert_eq!(empty, text, "an empty label is as high as one with text");
    }
    assert_eq!(heights[2], 20.0, "the flat label is its one line's block");
    assert!(heights[6] > heights[0], "the font size reached the label");
}

/// The glyphs hold their place across the swap to the editor, under every alignment, and lie where
/// it says. The stock theme's 200 px label keeps 200 − 2 × 9 = 182 px from x = 9 for its text, less
/// the 1.5 px caret's 3 px reserve, all after left- and right-aligned glyphs and half on each side
/// of centered ones.
#[test]
fn the_glyphs_hold_their_place_under_every_alignment() {
    let id = WidgetId::from_hash("label-align");
    let glyphs = |h: &Harness| {
        let drawn = h.drawn(id).into_iter();
        let mut texts = drawn.filter(|drawn| matches!(drawn.paint, DrawnPaint::Text { .. }));
        texts.next().expect("the glyphs").rect
    };
    let mut starts = Vec::new();
    for align in [
        Align::LEFT,
        Align::CENTER,
        Align::RIGHT,
        Align::TOP_RIGHT,
        Align::BOTTOM_LEFT,
        HAlign::Center.into(),
    ] {
        let mut h = Harness::new(UVec2::new(300, 100));
        let show = |ui: &mut Ui<Infallible>| {
            Panel::hstack().auto_id().show(ui, |ui| {
                EditableLabel::new("Alpha")
                    .id(id)
                    .text_align(align)
                    .size((200.0, 60.0))
                    .show(ui);
            });
        };
        h.prime(2, show);
        let label = glyphs(&h);
        start_editing(&mut h, id);
        h.prime(2, show);
        assert!(EditableLabel::is_editing(h.window(), id), "premise");
        assert_eq!(glyphs(&h), label, "{align:?}");
        starts.push((label.min.x, label.size.w));
    }
    let w = starts[0].1;
    let want = [9.0, 9.0 + (182.0 - w) / 2.0, 9.0 + 182.0 - 3.0 - w];
    assert_eq!(starts[..3], want.map(|x| (x, w)));
}

/// A text the label cannot show whole takes no more room than its editor: 43 characters in a row
/// of 120 px stay in the row, cut with an ellipsis, and two lines stand as one, whether the text is
/// borrowed or interned.
#[test]
fn a_long_or_broken_text_keeps_the_label_in_its_editors_rect() {
    let long = "a name of forty-three characters, all of it";
    assert_eq!(long.chars().count(), 43);
    for (text, interned) in [
        (long, false),
        ("a\nb", false),
        ("a\nb", true),
        ("a b", false),
    ] {
        let id = WidgetId::from_hash("label-long");
        let mut h = harness();
        let show = |ui: &mut Ui<Infallible>| {
            Panel::hstack()
                .auto_id()
                .size((120.0, 40.0))
                .show(ui, |ui| {
                    let label = if interned {
                        let text = ui.intern(text);
                        EditableLabel::new(text)
                    } else {
                        EditableLabel::new(text)
                    };
                    label.id(id).width(Sizing::FILL).show(ui);
                });
        };
        h.frame(show);
        let label = h.rect(id).expect("label arranged").size;
        assert_eq!(label.w, 120.0, "{text:?}");
        start_editing(&mut h, id);
        h.prime(2, show);
        assert!(EditableLabel::is_editing(h.window(), id), "premise");
        assert_eq!(h.rect(id).map(|rect| rect.size), Some(label), "{text:?}");
    }
}

/// The editor opens with the whole text selected, so the first key replaces it; Enter commits
/// the edit once and closes the editor.
#[test]
fn a_double_click_opens_the_editor_and_enter_commits() {
    let id = WidgetId::from_hash("label-commit");
    let mut h = harness();
    assert_eq!(frame(&mut h, id, true), []);
    open(&mut h, id);
    h.type_text("XY");
    let typed = ["X", "XY"].map(|text| Changed(text.to_owned()));
    assert_eq!(frame(&mut h, id, true), typed);
    assert!(EditableLabel::is_editing(h.window(), id));
    h.key(Key::Enter);
    let want = [committed("XY"), Ended(EditEnd::Submitted)];
    assert_eq!(frame(&mut h, id, true), want);
    assert!(!EditableLabel::is_editing(h.window(), id));
    assert_eq!(frame(&mut h, id, true), []);
    assert_eq!(
        h.window().focused(),
        Some(id),
        "Enter leaves the focus there"
    );
}

/// An Enter held past its commit is one strike: it commits once and does not open the editor again.
#[test]
fn a_held_enter_commits_once_and_reopens_nothing() {
    let id = WidgetId::from_hash("label-held-enter");
    let mut h = harness();
    frame(&mut h, id, true);
    open(&mut h, id);
    h.key(Key::Char('X'));
    frame(&mut h, id, true);
    h.key_down(Key::Enter);
    let mut given = Vec::new();
    for repeat in 0..4 {
        if repeat > 0 {
            h.on_input(held(Key::Enter));
        }
        given.extend(frame(&mut h, id, true));
        assert!(
            !EditableLabel::is_editing(h.window(), id),
            "repeat {repeat}"
        );
    }
    assert_eq!(given, [committed("X"), Ended(EditEnd::Submitted)]);
}

/// A double click and the text typed right behind it, all before one frame: the keys wait for the
/// click to open the editor, so they replace its text.
#[test]
fn text_typed_right_behind_the_double_click_reaches_the_editor() {
    let id = WidgetId::from_hash("label-typed-at-once");
    let mut h = harness();
    frame(&mut h, id, true);
    h.double_click(id);
    h.type_text("new");
    h.key(Key::Enter);
    let mut given = Vec::new();
    for _ in 0..8 {
        given.extend(frame(&mut h, id, true));
    }
    let want = [committed("new"), Ended(EditEnd::Submitted)];
    assert_eq!(given[given.len() - 2..], want);
}

/// Enter and Escape leave the focus on the label, whose keys open the editor again, and on no
/// label that takes none; an edit another widget's focus ends leaves it there.
#[test]
fn an_ended_edit_leaves_the_focus_on_the_label() {
    let id = WidgetId::from_hash("label-focus");
    let elsewhere = WidgetId::from_hash("label-focus-elsewhere");
    for (keys, focusable, want) in [
        (&[Key::Enter][..], true, Some(id)),
        (&[Key::Escape, Key::Escape], true, Some(id)),
        (&[Key::Enter], false, None),
        (&[], true, Some(elsewhere)),
    ] {
        let label = format!("{keys:?}, focusable {focusable}");
        let mut h = harness();
        let show = |ui: &mut Ui<Infallible>| {
            Panel::vstack().auto_id().show(ui, |ui| {
                Panel::vstack()
                    .id(elsewhere)
                    .focusable(true)
                    .size(10.0)
                    .show(ui, |_| {});
                EditableLabel::new("Alpha")
                    .id(id)
                    .focusable(focusable)
                    .show(ui);
            });
        };
        h.frame(show);
        start_editing(&mut h, id);
        h.frame(show);
        for key in keys {
            h.key(*key);
            h.frame(show);
        }
        if keys.is_empty() {
            h.focus(elsewhere);
            h.frame(show);
        }
        assert!(
            !EditableLabel::is_editing(h.window(), id),
            "{label}: closed"
        );
        h.frame(show);
        assert_eq!(h.window().focused(), want, "{label}");
        h.key(Key::F2);
        h.frame(show);
        let reopened = EditableLabel::is_editing(h.window(), id);
        assert_eq!(reopened, want == Some(id), "{label}: F2");
    }
}

/// A caller opens the editor without a double click, as a Rename command does: the next frame
/// records it focused with the text selected, so a key replaces "Alpha", and Enter commits and
/// closes it. A label that is not editable or is disabled stays a label.
#[test]
fn a_caller_opens_the_editor() {
    let id = WidgetId::from_hash("label-edit");
    let editing = |h: &Harness<Typed>| EditableLabel::is_editing(h.window(), id);
    let mut h = harness();
    frame(&mut h, id, true);
    assert!(!editing(&h));
    start_editing(&mut h, id);
    assert!(editing(&h));
    frame(&mut h, id, true);
    assert!(editing(&h));
    assert_eq!(h.window().focused(), Some(id));
    h.key(Key::Char('Z'));
    h.key(Key::Enter);
    let want = [
        Changed("Z".to_owned()),
        committed("Z"),
        Ended(EditEnd::Submitted),
    ];
    assert_eq!(frame(&mut h, id, true), want);
    assert!(!editing(&h));

    // An editor whose opening focus another widget took first closes on its frame, with no
    // commit: no blur would come to close it.
    start_editing(&mut h, id);
    h.focus(WidgetId::from_hash("label-elsewhere"));
    assert_eq!(frame(&mut h, id, true), []);
    assert!(!editing(&h), "the focus went elsewhere");

    start_editing(&mut h, id);
    assert_eq!(frame(&mut h, id, false), []);
    assert!(!editing(&h));
    assert_eq!(
        h.window().focused(),
        Some(id),
        "on the label, as Enter leaves it"
    );

    // A disabled label stays a label too, and its keys reach no editor.
    let disabled = |ui: &mut Ui<Typed>| {
        let label = EditableLabel::new("Alpha").id(id).disabled(true);
        Typed::rows(label.show(ui), ui);
    };
    start_editing(&mut h, id);
    h.frame(disabled);
    h.key(Key::Char('Q'));
    h.key(Key::Enter);
    h.frame(disabled);
    assert!(!editing(&h));
    assert_eq!(h.take_actions(), []);
    assert_eq!(h.window().focused(), None);

    // So does one a disabled ancestor holds; the ancestor is known from the frame before.
    let in_disabled = |ui: &mut Ui<Typed>| {
        Panel::vstack().auto_id().disabled(true).show(ui, |ui| {
            record(ui, id, true);
        });
    };
    h.frame(in_disabled);
    start_editing(&mut h, id);
    h.frame(in_disabled);
    assert!(!editing(&h));
    assert_eq!(h.window().focused(), None);
}

/// Escape closes the editor and commits nothing, and the next session starts from the text again,
/// so an Enter that follows commits nothing either.
#[test]
fn escape_keeps_the_text() {
    let id = WidgetId::from_hash("label-escape");
    let mut h = harness();
    frame(&mut h, id, true);
    open(&mut h, id);
    h.key(Key::Char('X'));
    frame(&mut h, id, true);
    h.key(Key::Escape);
    assert_eq!(frame(&mut h, id, true), [Ended(EditEnd::Canceled)]);
    assert!(!EditableLabel::is_editing(h.window(), id));
    // Opened by the caller: a double click here would land as the third and fourth clicks of a
    // run, which open nothing.
    start_editing(&mut h, id);
    frame(&mut h, id, true);
    assert_eq!(TextEdit::draft(h.window(), id), Some("Alpha"));
    h.key(Key::Enter);
    assert_eq!(frame(&mut h, id, true), [Ended(EditEnd::Submitted)]);
}

/// A label that is not editable reports its clicks and opens nothing on a double click.
#[test]
fn a_label_that_is_not_editable_stays_a_label() {
    let id = WidgetId::from_hash("label-locked");
    let mut h = harness();
    let locked = |ui: &mut Ui<Typed>| {
        record(ui, id, false).on_click(ui, |_| changed("clicked"));
    };
    h.frame(locked);
    let hit = h.rect(id).expect("label arranged").center();
    for click in 1..=2 {
        h.click(hit);
        assert_eq!(
            h.frame_actions(locked),
            [changed("clicked")],
            "click {click}"
        );
    }
    h.key(Key::Char('X'));
    h.key(Key::Enter);
    assert_eq!(h.frame_actions(locked), []);
    assert!(!EditableLabel::is_editing(h.window(), id));
    assert!(
        h.rect(id.with("label")).is_some(),
        "the label stays a label"
    );
}

/// A drag that starts on the label reports its start, for a caller that moves what the label
/// names.
#[test]
fn a_drag_on_the_label_reports_its_start() {
    let id = WidgetId::from_hash("label-drag");
    let mut h = harness();
    let moving = |ui: &mut Ui<Typed>| {
        record(ui, id, true).on_drag(ui, PointerButton::Left, |drag| {
            changed(&format!("{:?}", drag.phase))
        });
    };
    h.frame(moving);
    let hit = h.rect(id).expect("label arranged").center();
    h.press(hit, PointerButton::Left);
    h.frame(moving);
    h.drag_to(hit + Vec2::new(40.0, 0.0));
    assert_eq!(h.frame_actions(moving), [changed("Started")]);
}

/// `stop_editing` ends an edit from outside: `Submitted` commits the draft, as a blur does, and
/// `Canceled` keeps the text, as Escape does; either way the next frame shows the label. Enter or
/// F2 on the focused label opens the editor.
#[test]
fn a_caller_ends_the_edit_and_the_keys_open_it() {
    let id = WidgetId::from_hash("label-stop");
    let stop = |h: &mut Harness<Typed>, end: EditEnd| {
        h.command(|commands| EditableLabel::stop_editing(commands, id, end));
        assert!(!EditableLabel::is_editing(h.window(), id), "{end:?}");
    };
    let mut h = harness();
    frame(&mut h, id, true);
    for (end, want) in [
        (
            EditEnd::Submitted,
            &[committed("Z"), Ended(EditEnd::Submitted)][..],
        ),
        (EditEnd::Canceled, &[Ended(EditEnd::Canceled)]),
    ] {
        start_editing(&mut h, id);
        frame(&mut h, id, true);
        h.key(Key::Char('Z'));
        frame(&mut h, id, true);
        stop(&mut h, end);
        assert_eq!(frame(&mut h, id, true), want, "{end:?}");
        assert_eq!(frame(&mut h, id, true), [], "{end:?}: once");
    }
    for key in [Key::Enter, Key::F2] {
        h.focus(id);
        frame(&mut h, id, true);
        h.key(key);
        frame(&mut h, id, true);
        assert!(
            EditableLabel::is_editing(h.window(), id),
            "{key:?} opens it"
        );
        stop(&mut h, EditEnd::Canceled);
        frame(&mut h, id, true);
    }

    // One asked for and ended ahead of its first frame never shows.
    h.command(|commands| {
        EditableLabel::start_editing(commands, id);
        EditableLabel::stop_editing(commands, id, EditEnd::Submitted);
    });
    assert!(!EditableLabel::is_editing(h.window(), id));
    assert_eq!(frame(&mut h, id, true), []);
    assert!(!EditableLabel::is_editing(h.window(), id));
}

/// A label reopened by the answer to its commit starts from the text: over `Alpha`, `B` and Enter,
/// which the caller refuses, reopening at once shows `Alpha` all selected, so `C` replaces it.
#[test]
fn an_editor_reopened_on_its_commit_starts_from_the_text() {
    let id = WidgetId::from_hash("label-reopen");
    let mut app = Taking::new(
        Vec::new(),
        |given: &mut Vec<Typed>, typed: Typed, commands: &mut Commands<Typed>| {
            if typed == committed("B") {
                EditableLabel::start_editing(commands, id);
            }
            given.push(typed);
        },
        |ui: &mut Ui<Typed>, _: &Vec<Typed>| {
            record(ui, id, true);
        },
    );
    let mut h = harness();
    h.frame_taking(&mut app);
    start_editing(&mut h, id);
    h.frame_taking(&mut app);
    h.key(Key::Char('B'));
    h.key(Key::Enter);
    h.frame_taking(&mut app);
    assert_eq!(app.state.last(), Some(&Ended(EditEnd::Submitted)));
    assert!(EditableLabel::is_editing(h.window(), id));
    h.frame_taking(&mut app);
    assert_eq!(TextEdit::draft(h.window(), id), Some("Alpha"));
    h.key(Key::Char('C'));
    h.key(Key::Enter);
    h.frame_taking(&mut app);
    let want = [committed("C"), Ended(EditEnd::Submitted)];
    assert_eq!(app.state[app.state.len() - 2..], want);
}
