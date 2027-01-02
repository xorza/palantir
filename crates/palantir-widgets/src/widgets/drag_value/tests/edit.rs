//! Click-to-edit: the draft buffer, and every way it can end.

use crate::tests_kit::harness_kit::{self, HarnessKit as _};
use glam::{UVec2, Vec2};

use crate::tests_kit::given::Given;
use crate::widgets::drag_value::DragValue;
use crate::widgets::drag_value::tests::support::{
    SCRUB, Settings, TYPED, deferred_frame, live_frame,
};
use crate::widgets::edit::Edit;
use crate::widgets::text_edit::TextEdit;
use palantir_core::UiCommands;
use palantir_core::{Configure, EditEnd, Key, PointerButton, Shortcut, WidgetId};
use palantir_host::Harness;

#[test]
fn click_to_edit_types_and_commits_on_enter() {
    let id = WidgetId::from_hash("dv-click-edit");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed(), "the click itself commits nothing");

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed());
    assert_eq!(draft(&h, id), "5.0", "seeded on entry");

    h.key(Key::Char('7'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('2'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 5.0, "typing is a live draft, not a commit");

    h.key(Key::Enter);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(s.committed() && s.commits() == 1, "Enter commits once");
    assert_eq!(canonical, 72.0);

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed(), "commit is a one-frame edge");
}

/// Escape ends the edit with the opening value and commits nothing. The app got the typed 42, so the
/// revert is a change, for one that takes commits alone and one that takes each change.
#[test]
fn escape_reverts_the_draft_without_a_commit() {
    let id = WidgetId::from_hash("dv-escape-revert");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    for c in ['4', '2'] {
        h.key(Key::Char(c));
        deferred_frame(&mut h, id, &mut canonical, TYPED);
    }
    h.key(Key::Escape);
    for want in [&[Edit::Changed(5.0)][..], &[]] {
        assert_eq!(deferred_frame(&mut h, id, &mut canonical, TYPED).0, want);
    }
    assert_eq!(canonical, 5.0);
    assert_eq!(
        h.window().focused(),
        Some(id),
        "Escape leaves the chip focused"
    );

    let live_id = WidgetId::from_hash("dv-escape-live");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut value = 5.0_f64;
    let live = |h: &mut Harness<Edit<f64>>, value: &mut f64| {
        let given = live_frame(h, live_id, value, TYPED);
        (given.changed(), given.committed())
    };
    live(&mut h, &mut value);
    h.focus(live_id);
    h.key(Key::Enter);
    live(&mut h, &mut value);
    for c in ['4', '2'] {
        h.key(Key::Char(c));
        live(&mut h, &mut value);
    }
    assert_eq!(value, 42.0, "the typed text is written live");
    h.key(Key::Escape);
    assert_eq!(live(&mut h, &mut value), (true, false), "the revert");
    assert_eq!(value, 5.0);
    assert_eq!(live(&mut h, &mut value), (false, false), "no residue");
}

#[test]
fn a_new_edit_seeds_a_fresh_buffer() {
    // Regression: a keyboard entry re-opened stale buffer text and committed it over an
    // externally-changed value.
    let id = WidgetId::from_hash("dv-fresh-seed");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('4'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('2'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 42.0);

    canonical = 99.0;
    h.focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(draft(&h, id), "99.0");

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 99.0, "no stale-buffer revert to 42");
}

#[test]
fn focusing_mid_scrub_cannot_overwrite_the_typed_commit() {
    // Edit entry must replace the scrub state, or its release overwrites the typed value.
    let id = WidgetId::from_hash("dv-latch-vs-edit");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(DragValue::is_editing(h.window(), id));

    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(
        !s.committed(),
        "disarmed scrub must not commit into the edit"
    );

    // A hand-set draft + Enter commits exactly once; the stale scrubbed 30 must not overwrite it.
    retype(&mut h, "42");
    h.key(Key::Enter);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(s.committed() && s.commits() == 1);
    assert_eq!(canonical, 42.0, "typed value, not the stale scrub");

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed() && !s.changed(), "no residual scrub commit");
    assert_eq!(canonical, 42.0);
}

#[test]
fn unparseable_and_non_finite_drafts_write_and_commit_nothing() {
    let id = WidgetId::from_hash("dv-bad-drafts");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 42.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    // A hand-set garbage buffer must not clobber the value on blur; non-finite parses are rejected.
    for bad in ["junk", "nan", "inf", "-inf"] {
        h.focus(id);
        h.key(Key::Enter);
        deferred_frame(&mut h, id, &mut canonical, TYPED);
        retype(&mut h, bad);
        h.command(UiCommands::clear_focus);
        let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
        assert!(
            !DragValue::is_editing(h.window(), id),
            "{bad:?}: the blur closes it"
        );
        assert_eq!(s.0, [], "{bad:?}: {s:?}");
        assert_eq!(canonical, 42.0, "{bad:?} must not land");
    }
}

#[test]
fn disabling_mid_edit_discards_the_draft() {
    let id = WidgetId::from_hash("dv-disable-mid-edit");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.focus(id);

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('9'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    // Disabled while editing: focus is kicked and the draft discarded.
    let s = deferred_frame(&mut h, id, &mut canonical, |d| d.disabled(true));
    assert!(!s.committed(), "locked control emits no commit");
    assert_eq!(
        h.window().focused(),
        None,
        "disable kicks the editor's focus"
    );
    assert_eq!(canonical, 5.0);
    assert!(!DragValue::is_editing(h.window(), id));

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed() && !s.changed());
    assert_eq!(canonical, 5.0);
}

#[test]
fn toggling_editable_off_mid_edit_cannot_replay_the_draft() {
    // A pending draft must not replay after a read-only frame.
    let id = WidgetId::from_hash("dv-editable-toggle");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.focus(id);

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('9'));
    h.key(Key::Char('9'));
    h.key(Key::Char('9'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(!s.committed(), "read-only frame commits nothing");
    assert!(!DragValue::is_editing(h.window(), id));

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.committed() && !s.changed(), "no phantom commit of '999'");
    assert_eq!(canonical, 5.0);
}

/// The response of the frame that opens the editor reports the focus the click took.
#[test]
fn click_to_edit_reports_focus_on_the_same_frame() {
    let id = WidgetId::from_hash("dv-focus-sync");
    let mut h = harness_kit::mono(UVec2::new(300, 100));
    let focused_of = |h: &mut Harness| -> bool {
        h.record_value(|ui| {
            DragValue::new(5.0_f64)
                .size((100.0, 40.0))
                .id(id)
                .show(ui)
                .focused
        })
    };
    assert!(!focused_of(&mut h), "at rest: not focused");
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    assert!(focused_of(&mut h));
}

fn draft(h: &Harness<Edit<f64>>, id: WidgetId) -> &str {
    assert!(DragValue::is_editing(h.window(), id));
    TextEdit::draft(h.window(), id).expect("an open editor holds a draft")
}

/// Have the open editor hold `text` alone, as typing it over the old one leaves it.
fn retype(h: &mut Harness<Edit<f64>>, text: &str) {
    h.key(Shortcut::ctrl('A'));
    h.type_text(text);
}

/// A caller opens the editor without a click and ends it from outside: `start_editing` seeds the
/// draft from the app's value, `stop_editing(Submitted)` commits the typed 72 once, and
/// `stop_editing(Canceled)` gives the opening 5 back and commits nothing.
#[test]
fn a_caller_starts_and_stops_the_edit() {
    let id = WidgetId::from_hash("dv-caller-edit");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64| live_frame(h, id, value, TYPED).0;
    for (end, want) in [
        (EditEnd::Submitted, Edit::Committed(72.0)),
        (EditEnd::Canceled, Edit::Changed(5.0)),
    ] {
        let mut value = 5.0_f64;
        frame(&mut h, &mut value);
        h.command(|commands| DragValue::start_editing(commands, id));
        assert!(DragValue::is_editing(h.window(), id), "{end:?}");
        frame(&mut h, &mut value);
        assert_eq!(draft(&h, id), "5.0", "{end:?}: seeded on entry");
        h.type_text("72");
        frame(&mut h, &mut value);
        assert_eq!(value, 72.0, "{end:?}: premise: a live edit");
        h.command(|commands| DragValue::stop_editing(commands, id, end));
        assert!(
            !DragValue::is_editing(h.window(), id),
            "{end:?}: closed at once"
        );
        assert_eq!(frame(&mut h, &mut value), [want], "{end:?}");
        assert_eq!(frame(&mut h, &mut value), [], "{end:?}: once");
    }

    // Canceled and opened again between two frames: the editor opens on the 5 the cancel gives
    // back, as does an Escape after it.
    let mut value = 5.0_f64;
    frame(&mut h, &mut value);
    h.command(|commands| DragValue::start_editing(commands, id));
    frame(&mut h, &mut value);
    h.type_text("42");
    frame(&mut h, &mut value);
    assert_eq!(value, 42.0, "premise: a live edit");
    h.command(|commands| {
        for _ in 0..2 {
            DragValue::stop_editing(commands, id, EditEnd::Canceled);
            DragValue::start_editing(commands, id);
        }
    });
    assert_eq!(
        frame(&mut h, &mut value),
        [Edit::Changed(5.0)],
        "the restore"
    );
    assert_eq!((value, draft(&h, id)), (5.0, "5.0"));
    for _ in 0..2 {
        h.key(Key::Escape);
        assert_eq!(frame(&mut h, &mut value), []);
    }
    assert!(!DragValue::is_editing(h.window(), id));

    // An editor asked for and canceled ahead of its first frame never shows.
    h.command(|commands| {
        DragValue::start_editing(commands, id);
        DragValue::stop_editing(commands, id, EditEnd::Canceled);
    });
    assert_eq!(frame(&mut h, &mut value), []);
    assert!(!DragValue::is_editing(h.window(), id));

    // An editor whose opening focus another widget took first closes on its frame, with no
    // commit: no blur would come to close it.
    let mut value = 5.0_f64;
    h.command(|commands| DragValue::start_editing(commands, id));
    h.focus(WidgetId::from_hash("dv-elsewhere"));
    assert_eq!(frame(&mut h, &mut value), []);
    assert!(
        !DragValue::is_editing(h.window(), id),
        "the focus went elsewhere"
    );
    assert_eq!(value, 5.0);
}

/// An editor nobody types in writes nothing and commits nothing, whether Enter or a blur closes it,
/// also where the bound value breaks the widget's own rule: 150 over `0..=100` and 0.13 on a grid
/// of 0.25 stay.
#[test]
fn an_untouched_editor_leaves_the_value() {
    let id = WidgetId::from_hash("dv-untouched");
    for (start, max, step) in [(150.0, 100.0, None), (0.13, 1.0, Some(0.25))] {
        for enter in [true, false] {
            let label = format!("{start} by {step:?}, Enter {enter}");
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut value = start;
            let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64| {
                let given = Given::live(h, value, |ui, &value| {
                    let chip = DragValue::new(value).range(0.0..=max).id(id);
                    match step {
                        Some(step) => chip.step(step),
                        None => chip,
                    }
                    .show(ui)
                    .on_event(ui, |edit| edit);
                });
                assert_eq!(given.0, [], "{label}");
            };
            frame(&mut h, &mut value);
            h.command(|commands| DragValue::start_editing(commands, id));
            frame(&mut h, &mut value);
            frame(&mut h, &mut value);
            assert!(
                DragValue::is_editing(h.window(), id),
                "{label}: premise: open"
            );
            if enter {
                h.key(Key::Enter);
            } else {
                h.command(UiCommands::clear_focus);
            }
            frame(&mut h, &mut value);
            frame(&mut h, &mut value);
            assert!(!DragValue::is_editing(h.window(), id), "{label}: closed");
            assert_eq!(value, start, "{label}");
        }
    }
}

/// The app moves the value under an open editor, 5 to 9. Untouched, the editor shows the 9, all
/// selected, and Escape leaves it; once 7 is typed over it, Escape brings back the 9.
#[test]
fn an_untouched_editor_follows_the_bound_value() {
    let id = WidgetId::from_hash("dv-follow");
    for typed in [false, true] {
        let mut h = harness_kit::acting(UVec2::new(300, 100));
        let mut value = 5.0_f64;
        let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64| live_frame(h, id, value, TYPED);
        frame(&mut h, &mut value);
        h.command(|commands| DragValue::start_editing(commands, id));
        frame(&mut h, &mut value);
        value = 9.0;
        frame(&mut h, &mut value).assert_signals(false, false, "the app's own write");
        assert_eq!(draft(&h, id), "9.0");
        if typed {
            h.key(Key::Char('7'));
            frame(&mut h, &mut value);
            assert_eq!((value, draft(&h, id)), (7.0, "7"));
        }
        for _ in 0..2 {
            h.key(Key::Escape);
            assert!(!frame(&mut h, &mut value).committed());
        }
        assert!(!DragValue::is_editing(h.window(), id));
        assert_eq!(value, 9.0, "typed {typed}");
    }
}

/// An editor opened under a held scrub goes on from it, by a typed 7, by Enter, by Enter with the 7 in
/// the same frame, or by the caller: 10 dragged by 20 shows 30, all selected, and nothing commits.
/// The 7 replaces it, the release does nothing, and the edit ends in one commit of the 7, or in none
/// and the 10 on Escape.
#[test]
fn an_editor_opened_in_a_scrub_goes_on_from_it() {
    #[derive(Clone, Copy, Debug)]
    enum Opens {
        Typing,
        Enter,
        EnterAndTyping,
        Caller,
    }
    let id = WidgetId::from_hash("dv-open-in-scrub");
    for opens in [
        Opens::Typing,
        Opens::Enter,
        Opens::EnterAndTyping,
        Opens::Caller,
    ] {
        for (end, ends) in [
            (Key::Enter, Edit::Committed(7.0)),
            (Key::Escape, Edit::Changed(10.0)),
        ] {
            let label = format!("{opens:?}, {end:?}");
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut value = 10.0_f64;
            let mut frame = |h: &mut Harness<Edit<f64>>| live_frame(h, id, &mut value, TYPED).0;
            frame(&mut h);
            h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
            h.drag_to(Vec2::new(70.0, 20.0));
            assert_eq!(frame(&mut h), [Edit::Changed(30.0)], "{label}: held");
            match opens {
                Opens::Typing => {}
                Opens::Enter | Opens::EnterAndTyping => {
                    h.key(Key::Enter);
                }
                Opens::Caller => h.command(|commands| DragValue::start_editing(commands, id)),
            }
            if matches!(opens, Opens::Enter | Opens::Caller) {
                assert_eq!(frame(&mut h), [], "{label}: opened");
                assert_eq!(draft(&h, id), "30.0", "{label}");
            }
            h.key(Key::Char('7'));
            assert_eq!(frame(&mut h), [Edit::Changed(7.0)], "{label}: typed");
            assert_eq!(draft(&h, id), "7", "{label}: it was selected");
            h.drag_to(Vec2::new(75.0, 20.0));
            h.release(PointerButton::Left);
            assert_eq!(frame(&mut h), [], "{label}: the release");
            h.key(end);
            assert_eq!(frame(&mut h), [ends], "{label}: the end");
            assert!(!DragValue::is_editing(h.window(), id), "{label}");
        }
    }
}

/// A drag whose scrub an edit took over scrubs no more once the edit is gone, as it is one gesture: 10
/// dragged by 20 shows 30, the edit ends with what it holds, by Enter or as the chip stops being
/// editable, and 20 px more with the release give nothing.
#[test]
fn a_drag_an_edit_took_over_scrubs_no_more() {
    // (the keys, the chip after them, what they give)
    type Case = (&'static [Key], Settings, &'static [Edit<f64>]);
    let id = WidgetId::from_hash("dv-after-edit");
    let cases: [Case; 3] = [
        (&[Key::Enter, Key::Enter], TYPED, &[Edit::Committed(30.0)]),
        (
            &[Key::Char('7'), Key::Enter],
            TYPED,
            &[Edit::Changed(7.0), Edit::Committed(7.0)],
        ),
        (&[Key::Char('7')], SCRUB, &[Edit::Changed(7.0)]),
    ];
    for (keys, then, given) in cases {
        for frame in [live_frame, deferred_frame] {
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut value = 10.0_f64;
            frame(&mut h, id, &mut value, TYPED);
            h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
            h.drag_to(Vec2::new(70.0, 20.0));
            let held = frame(&mut h, id, &mut value, TYPED);
            assert_eq!(held.0, [Edit::Changed(30.0)], "{keys:?}");
            for &key in keys {
                h.key(key);
            }
            assert_eq!(frame(&mut h, id, &mut value, then).0, given, "{keys:?}");
            assert!(!DragValue::is_editing(h.window(), id), "{keys:?}");
            h.drag_to(Vec2::new(90.0, 20.0));
            assert_eq!(frame(&mut h, id, &mut value, then).0, [], "{keys:?}");
            h.release(PointerButton::Left);
            assert_eq!(frame(&mut h, id, &mut value, then).0, [], "{keys:?}");
        }
    }
}

/// Text that is no number holds the value the edit began with, whatever parsed on the way to it:
/// 5 typed over by `12x`, by nothing or by `abc` stays 5 and commits nothing on Enter, for a
/// caller that binds live and for one that seeds each frame.
#[test]
fn text_that_is_no_number_holds_the_opening_value() {
    let id = WidgetId::from_hash("dv-no-number");
    for live in [true, false] {
        for text in ["12x", "", "abc"] {
            let label = format!("{text:?}, live {live}");
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut canonical = 5.0_f64;
            let mut commits = 0;
            let mut frame = |h: &mut Harness<Edit<f64>>| {
                let frame = if live { live_frame } else { deferred_frame };
                commits += frame(h, id, &mut canonical, TYPED).commits();
                (canonical, commits)
            };
            frame(&mut h);
            h.command(|commands| DragValue::start_editing(commands, id));
            frame(&mut h);
            h.key(Key::Char('1'));
            let shown = if live { 1.0 } else { 5.0 };
            assert_eq!(frame(&mut h), (shown, 0), "{label}: premise");
            h.key(Key::Backspace);
            for c in text.chars() {
                h.key(Key::Char(c));
                frame(&mut h);
            }
            assert_eq!(frame(&mut h), (5.0, 0), "{label}");
            h.key(Key::Enter);
            assert_eq!(frame(&mut h), (5.0, 0), "{label}: Enter");
            assert!(!DragValue::is_editing(h.window(), id), "{label}: closed");
        }
    }
}
