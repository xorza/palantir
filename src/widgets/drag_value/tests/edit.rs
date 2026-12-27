//! Click-to-edit: the draft buffer, and every way it can end.

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::edit_end::EditEnd;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::drag_value::tests::support::{SCRUB, TYPED, deferred_frame};
use crate::widgets::drag_value::{DragValue, DragValueState};
use glam::{UVec2, Vec2};

#[test]
fn click_to_edit_types_and_commits_on_enter() {
    let id = WidgetId::from_hash("dv-click-edit");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.a().committed, "the click itself commits nothing");

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.a().committed);
    assert_eq!(edit_buffer(h.ui(), id), "5.0", "seeded on entry");

    h.key(Key::Char('7'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('2'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 5.0, "typing is a live draft, not a commit");

    h.key(Key::Enter);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(
        s.a().committed && s.count_where(|e| e.committed) == 1,
        "Enter commits once"
    );
    assert_eq!(canonical, 72.0);

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.a().committed, "commit is a one-frame edge");
}

/// Escape ends the edit with the opening value and commits nothing; a live binding saw the typed
/// 42, so the revert is a change.
#[test]
fn escape_reverts_the_draft_without_a_commit() {
    let id = WidgetId::from_hash("dv-escape-revert");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    for c in ['4', '2'] {
        h.key(Key::Char(c));
        deferred_frame(&mut h, id, &mut canonical, TYPED);
    }
    h.key(Key::Escape);
    for _ in 0..2 {
        let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
        assert!(
            !s.a().changed && !s.a().committed && s.count_where(|e| e.committed) == 0,
            "{s:?}"
        );
    }
    assert_eq!(canonical, 5.0);
    assert_eq!(h.ui().focused(), Some(id), "Escape leaves the chip focused");

    let live_id = WidgetId::from_hash("dv-escape-live");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut value = 5.0_f64;
    let live = |h: &mut Harness, value: &mut f64| {
        h.frame_value(|ui| {
            let r = DragValue::new(&mut *value)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(live_id)
                .show(ui);
            (r.changed, r.committed)
        })
    };
    live(&mut h, &mut value);
    h.ui_mut().set_focus(live_id);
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
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.ui_mut().set_focus(id);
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
    h.ui_mut().set_focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(edit_buffer(h.ui(), id), "99.0");

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert_eq!(canonical, 99.0, "no stale-buffer revert to 42");
}

#[test]
fn focusing_mid_scrub_cannot_overwrite_the_typed_commit() {
    // Edit entry must replace the scrub state, or its release overwrites the typed value.
    let id = WidgetId::from_hash("dv-latch-vs-edit");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.ui_mut().set_focus(id);
    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(matches!(
        h.state::<DragValueState>(id).unwrap(),
        DragValueState::Editing(_)
    ));

    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(
        !s.a().committed,
        "disarmed scrub must not commit into the edit"
    );

    // A hand-set draft + Enter commits exactly once; the stale scrubbed 30 must not overwrite it.
    set_edit_buffer(h.ui_mut(), id, "42");
    h.key(Key::Enter);
    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(s.a().committed && s.count_where(|e| e.committed) == 1);
    assert_eq!(canonical, 42.0, "typed value, not the stale scrub");

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(
        !s.a().committed && !s.a().changed,
        "no residual scrub commit"
    );
    assert_eq!(canonical, 42.0);
}

#[test]
fn unparseable_and_non_finite_drafts_write_and_commit_nothing() {
    let id = WidgetId::from_hash("dv-bad-drafts");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 42.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    // A hand-set garbage buffer must not clobber the value on blur; non-finite parses are rejected.
    for bad in ["junk", "nan", "inf", "-inf"] {
        h.ui_mut().set_focus(id);
        h.key(Key::Enter);
        deferred_frame(&mut h, id, &mut canonical, TYPED);
        set_edit_buffer(h.ui_mut(), id, bad);
        h.ui_mut().clear_focus();
        let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
        assert!(
            !DragValue::is_editing(h.ui(), id),
            "{bad:?}: the blur closes it"
        );
        assert_eq!(
            s.count_where(|e| e.changed || e.committed),
            0,
            "{bad:?}: {s:?}"
        );
        assert_eq!(canonical, 42.0, "{bad:?} must not land");
    }
}

#[test]
fn disabling_mid_edit_discards_the_draft() {
    let id = WidgetId::from_hash("dv-disable-mid-edit");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.ui_mut().set_focus(id);

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('9'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    // Disabled while editing: focus is kicked and the draft discarded.
    let s = deferred_frame(&mut h, id, &mut canonical, |d| d.disabled(true));
    assert!(!s.a().committed, "locked control emits no commit");
    assert_eq!(h.ui().focused(), None, "disable kicks the editor's focus");
    assert_eq!(canonical, 5.0);
    assert!(matches!(
        h.state::<DragValueState>(id).unwrap(),
        DragValueState::Idle
    ));

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(!s.a().committed && !s.a().changed);
    assert_eq!(canonical, 5.0);
}

#[test]
fn toggling_editable_off_mid_edit_cannot_replay_the_draft() {
    // A pending draft must not replay after a read-only frame.
    let id = WidgetId::from_hash("dv-editable-toggle");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut canonical = 5.0_f64;
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.ui_mut().set_focus(id);

    h.key(Key::Enter);
    deferred_frame(&mut h, id, &mut canonical, TYPED);
    h.key(Key::Char('9'));
    h.key(Key::Char('9'));
    h.key(Key::Char('9'));
    deferred_frame(&mut h, id, &mut canonical, TYPED);

    h.ui_mut().clear_focus();
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(!s.a().committed, "read-only frame commits nothing");
    assert!(matches!(
        h.state::<DragValueState>(id).unwrap(),
        DragValueState::Idle
    ));

    let s = deferred_frame(&mut h, id, &mut canonical, TYPED);
    assert!(
        !s.a().committed && !s.a().changed,
        "no phantom commit of '999'"
    );
    assert_eq!(canonical, 5.0);
}

/// On the click frame the response already reports `focused`, though `DragValue` sets focus after
/// its entry snapshot.
#[test]
fn click_to_edit_reports_focus_on_the_same_frame() {
    let id = WidgetId::from_hash("dv-focus-sync");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut value = 5.0_f64;

    let focused_of = |h: &mut Harness, value: &mut f64| -> bool {
        h.frame_value(|ui| {
            let mut draft = *value;
            DragValue::new(&mut draft)
                .speed(1.0)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(id)
                .show(ui)
                .response
                .focused
        })
    };

    assert!(!focused_of(&mut h, &mut value), "at rest: not focused");

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    assert!(
        focused_of(&mut h, &mut value),
        "the response must report the focus the click just took",
    );
}

fn edit_buffer(ui: &Ui, id: WidgetId) -> &str {
    match ui.state::<DragValueState>(id) {
        Some(DragValueState::Editing(draft)) => &draft.buffer,
        state => panic!("expected DragValue edit state, got {state:?}"),
    }
}

/// Write the open editor's draft, as typing would have left it.
fn set_edit_buffer(ui: &mut Ui, id: WidgetId, text: &str) {
    ui.with_state::<DragValueState, _>(id, |_, state| match state {
        DragValueState::Editing(draft) => {
            text.clone_into(&mut draft.buffer);
            draft.typed = true;
        }
        state => panic!("expected DragValue edit state, got {state:?}"),
    });
}

/// A caller opens the editor without a click and ends it from outside: `start_editing` seeds the
/// draft from the bound value, `stop_editing(Submitted)` blurs the editor, whose next frame
/// commits the typed 72 once, and `stop_editing(Canceled)` restores the opening 5 and commits
/// nothing.
#[test]
fn a_caller_starts_and_stops_the_edit() {
    let id = WidgetId::from_hash("dv-caller-edit");
    let mut h = Harness::mono(UVec2::new(300, 100));
    let frame = |h: &mut Harness, value: &mut f64| {
        h.frame_value(|ui| {
            DragValue::new(&mut *value)
                .decimals(2)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(id)
                .show(ui)
        })
    };
    for (end, want, committed) in [
        (EditEnd::Submitted, 72.0, true),
        (EditEnd::Canceled, 5.0, false),
    ] {
        let mut value = 5.0_f64;
        frame(&mut h, &mut value);
        DragValue::start_editing(h.ui_mut(), id);
        assert!(DragValue::is_editing(h.ui(), id), "{end:?}");
        frame(&mut h, &mut value);
        assert_eq!(edit_buffer(h.ui(), id), "5.0", "{end:?}: seeded on entry");
        for c in ['7', '2'] {
            h.key(Key::Char(c));
            frame(&mut h, &mut value);
        }
        DragValue::stop_editing(h.ui_mut(), id, end);
        assert_eq!(
            DragValue::is_editing(h.ui(), id),
            end == EditEnd::Submitted,
            "{end:?}: a submit closes on the blur the next frame sees, a cancel at once"
        );
        let edges = frame(&mut h, &mut value);
        assert_eq!((value, edges.committed), (want, committed), "{end:?}");
        assert!(!DragValue::is_editing(h.ui(), id), "{end:?}: closed");
        assert!(
            !frame(&mut h, &mut value).committed,
            "{end:?}: one commit at most"
        );
    }

    // Reopened before a frame resolved the cancel: the live binding still holds the typed 42, and
    // the editor opens on the 5 the cancel restores, as does an Escape after it.
    let mut value = 5.0_f64;
    frame(&mut h, &mut value);
    DragValue::start_editing(h.ui_mut(), id);
    frame(&mut h, &mut value);
    for c in ['4', '2'] {
        h.key(Key::Char(c));
        frame(&mut h, &mut value);
    }
    assert_eq!(value, 42.0, "premise: a live edit");
    DragValue::stop_editing(h.ui_mut(), id, EditEnd::Canceled);
    DragValue::start_editing(h.ui_mut(), id);
    DragValue::stop_editing(h.ui_mut(), id, EditEnd::Canceled);
    DragValue::start_editing(h.ui_mut(), id);
    frame(&mut h, &mut value).assert_signals(true, false, "the restore");
    assert_eq!((value, edit_buffer(h.ui(), id)), (5.0, "5.0"));
    for _ in 0..2 {
        h.key(Key::Escape);
        assert!(!frame(&mut h, &mut value).committed);
    }
    assert!(!DragValue::is_editing(h.ui(), id));
    assert_eq!(value, 5.0);

    // So does one a typed character reopens before the cancel resolved.
    DragValue::start_editing(h.ui_mut(), id);
    frame(&mut h, &mut value);
    h.key(Key::Char('4'));
    frame(&mut h, &mut value);
    DragValue::stop_editing(h.ui_mut(), id, EditEnd::Canceled);
    h.ui_mut().set_focus(id);
    h.key(Key::Char('8'));
    frame(&mut h, &mut value);
    assert_eq!((value, edit_buffer(h.ui(), id)), (8.0, "8"));
    h.key(Key::Escape);
    frame(&mut h, &mut value);
    assert_eq!(value, 5.0, "not the canceled 4");

    // An editor whose opening focus another widget took first closes on its frame, with no
    // commit: no blur would come to close it.
    let mut value = 5.0_f64;
    DragValue::start_editing(h.ui_mut(), id);
    h.ui_mut().set_focus(WidgetId::from_hash("dv-elsewhere"));
    let edges = frame(&mut h, &mut value);
    assert!(
        !DragValue::is_editing(h.ui(), id),
        "the focus went elsewhere"
    );
    assert_eq!((value, edges.committed), (5.0, false));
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
            let mut h = Harness::mono(UVec2::new(300, 100));
            let mut value = start;
            let frame = |h: &mut Harness, value: &mut f64| {
                let edges = h.frame_passes(|ui| {
                    let chip = DragValue::new(&mut *value).range(0.0..=max).id(id);
                    match step {
                        Some(step) => chip.step(step),
                        None => chip,
                    }
                    .show(ui)
                });
                assert_eq!(
                    edges.count_where(|e| e.changed || e.committed),
                    0,
                    "{label}"
                );
            };
            frame(&mut h, &mut value);
            DragValue::start_editing(h.ui_mut(), id);
            frame(&mut h, &mut value);
            frame(&mut h, &mut value);
            assert!(DragValue::is_editing(h.ui(), id), "{label}: premise: open");
            if enter {
                h.key(Key::Enter);
            } else {
                h.ui_mut().clear_focus();
            }
            frame(&mut h, &mut value);
            frame(&mut h, &mut value);
            assert!(!DragValue::is_editing(h.ui(), id), "{label}: closed");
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
        let mut h = Harness::mono(UVec2::new(300, 100));
        let mut value = 5.0_f64;
        let frame = |h: &mut Harness, value: &mut f64| {
            h.frame_value(|ui| DragValue::new(&mut *value).id(id).show(ui))
        };
        frame(&mut h, &mut value);
        DragValue::start_editing(h.ui_mut(), id);
        frame(&mut h, &mut value);
        value = 9.0;
        frame(&mut h, &mut value).assert_signals(false, false, "the app's own write");
        assert_eq!(edit_buffer(h.ui(), id), "9.0");
        if typed {
            h.key(Key::Char('7'));
            frame(&mut h, &mut value);
            assert_eq!((value, edit_buffer(h.ui(), id)), (7.0, "7"));
        }
        for _ in 0..2 {
            h.key(Key::Escape);
            assert!(!frame(&mut h, &mut value).committed);
        }
        assert!(!DragValue::is_editing(h.ui(), id));
        assert_eq!(value, 9.0, "typed {typed}");
    }
}

/// An editor opened under a held scrub ends it as its release would: 10 dragged by 20 commits 30
/// once, in the frame that opens the editor, by a typed 7, by Enter or by the caller, and the
/// editor holds 30 all selected. The 7 replaces it and is an edit of its own; Escape leaves 30.
#[test]
fn an_editor_opened_in_a_scrub_ends_it_with_its_commit() {
    #[derive(Clone, Copy, Debug)]
    enum Opens {
        Typing,
        Enter,
        Caller,
    }
    let id = WidgetId::from_hash("dv-open-in-scrub");
    for opens in [Opens::Typing, Opens::Enter, Opens::Caller] {
        let mut h = Harness::mono(UVec2::new(300, 100));
        let mut canonical = 10.0_f64;
        let mut commits = 0;
        let mut frame = |h: &mut Harness| {
            let passes = deferred_frame(h, id, &mut canonical, TYPED);
            commits += passes.count_where(|edges| edges.committed);
            (canonical, commits)
        };
        frame(&mut h);
        h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
        h.drag_to(Vec2::new(70.0, 20.0));
        assert_eq!(frame(&mut h), (10.0, 0), "{opens:?}: held");
        match opens {
            Opens::Typing => {
                h.key(Key::Char('7'));
            }
            Opens::Enter => {
                h.key(Key::Enter);
            }
            Opens::Caller => DragValue::start_editing(h.ui_mut(), id),
        }
        assert_eq!(frame(&mut h), (30.0, 1), "{opens:?}: the scrub's commit");
        if !matches!(opens, Opens::Typing) {
            assert_eq!(edit_buffer(h.ui(), id), "30.0", "{opens:?}");
            frame(&mut h);
            h.key(Key::Char('7'));
            frame(&mut h);
        }
        assert_eq!(edit_buffer(h.ui(), id), "7", "{opens:?}: it was selected");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h), (30.0, 1), "{opens:?}: the release");
        assert_eq!(edit_buffer(h.ui(), id), "7", "{opens:?}: selects nothing");
        h.key(Key::Escape);
        assert_eq!(frame(&mut h), (30.0, 1), "{opens:?}: Escape");
        assert!(!DragValue::is_editing(h.ui(), id), "{opens:?}");
    }

    // A live binding shows the committed 30 on that frame and the draft from the next, and an
    // opening the caller takes back leaves the scrub to its release.
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut value = 10.0_f64;
    let mut frame = |h: &mut Harness, set: Option<f64>| {
        let edges = h.frame_passes(|ui| {
            value = set.unwrap_or(value);
            let chip = DragValue::new(&mut value).id(id);
            let edges = chip.size((Sizing::fixed(100.0), Sizing::fixed(40.0)));
            let edges = edges.show(ui);
            (edges.committed, value)
        });
        *edges.a()
    };
    frame(&mut h, None);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    frame(&mut h, None);
    DragValue::start_editing(h.ui_mut(), id);
    DragValue::stop_editing(h.ui_mut(), id, EditEnd::Canceled);
    h.drag_to(Vec2::new(75.0, 20.0));
    assert_eq!(frame(&mut h, None), (false, 35.0), "the scrub goes on");
    h.ui_mut().set_focus(id);
    h.key(Key::Char('7'));
    assert_eq!(frame(&mut h, None), (true, 35.0), "the scrub's commit");
    assert_eq!(frame(&mut h, None), (false, 7.0), "the draft");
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
            let mut h = Harness::mono(UVec2::new(300, 100));
            let mut canonical = 5.0_f64;
            let mut commits = 0;
            let mut frame = |h: &mut Harness| {
                let passes = h.frame_passes(|ui| {
                    let mut draft = canonical;
                    let edges = DragValue::new(&mut draft).id(id).size(100.0).show(ui);
                    if live || edges.committed {
                        canonical = draft;
                    }
                    edges
                });
                commits += passes.count_where(|edges| edges.committed);
                (canonical, commits)
            };
            frame(&mut h);
            DragValue::start_editing(h.ui_mut(), id);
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
            assert!(!DragValue::is_editing(h.ui(), id), "{label}: closed");
        }
    }
}
