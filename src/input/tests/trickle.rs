//! Gestures fed between two frames are spread one change of a kind per frame by `InputQueue`; each case steps frame by frame.

use crate::host::harness::Harness;
use crate::input::capture::DRAG_THRESHOLD;
use crate::input::input_queue::MAX_HELD;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::input_policy::InputPolicy;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::pointer_button_phase::PointerButtonPhase;
use crate::primitives::input::interaction::pointer_button_state::PointerButtonState;
use crate::primitives::input::interaction::pointer_edge::PointerEdge;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::input::watch::KeyboardWake;
use crate::primitives::input::watch::PointerWake;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::edit::Edit;
use crate::ui::edit_end::EditEnd;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use glam::{UVec2, Vec2};
use std::time::Duration;

const TARGET: Vec2 = Vec2::new(50.0, 50.0);

fn target() -> WidgetId {
    WidgetId::from_hash("target")
}

fn scene(ui: &mut Ui) {
    Panel::hstack().auto_id().show(ui, |ui| {
        Panel::zstack()
            .id(target())
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .sense(Sense::DRAG)
            .show(ui, |_| {});
    });
}

/// Step frames recording `record` while input owes one, keeping what `sample` read in each frame's
/// first pass.
fn sample_until_idle<T>(
    h: &mut Harness,
    mut record: impl FnMut(&mut Ui),
    mut sample: impl FnMut(&mut Ui) -> T,
) -> Vec<T> {
    let mut frames = Vec::new();
    loop {
        let mut seen = None;
        let report = h.step(|ui| {
            record(ui);
            if seen.is_none() {
                seen = Some(sample(ui));
            }
        });
        frames.push(seen.expect("the frame recorded"));
        if !report.repaint_requested {
            return frames;
        }
    }
}

/// The target's left-button state per frame, until input is idle.
fn step_until_idle(h: &mut Harness) -> Vec<PointerButtonState> {
    sample_until_idle(h, scene, |ui| ui.response_for(target()).left)
}

fn down(count: u8) -> PointerButtonState {
    PointerButtonState::new(PointerButtonPhase::Down { count }, DragState::None)
}

fn up_click(count: u8) -> PointerButtonState {
    PointerButtonState::new(
        PointerButtonPhase::Up { click: Some(count) },
        DragState::None,
    )
}

/// Each batch fed between two frames against the frames it lands in: a press frame shows `Down`, a release frame `Up{click}` (carrying its run number), never both.
#[test]
fn each_batch_lands_one_button_change_per_frame() {
    // [P]: one frame, held.
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    assert_eq!(step_until_idle(&mut h), [down(1)]);

    // [P, R]: press frame, then the click.
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.click(TARGET);
    assert_eq!(step_until_idle(&mut h), [down(1), up_click(1)]);

    // [P, R, P, R]: four frames; arrival times, not frames, decide the double-click.
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.double_click(TARGET);
    assert_eq!(
        step_until_idle(&mut h),
        [down(1), up_click(1), down(2), up_click(2)],
    );
}

/// A whole drag fed between two frames shows each of its steps in a frame of its own: the press
/// where it landed, the drag's start with its travel, and the stop. The pointer leaves after them
/// all.
#[test]
fn a_drag_inside_one_frame_shows_its_press_its_start_and_its_stop() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.drag_to(TARGET + Vec2::new(10.0, 0.0));
    h.release(PointerButton::Left);
    h.on_input(InputEvent::PointerLeft);
    let frames = sample_until_idle(&mut h, scene, |ui| {
        (ui.response_for(target()).left, ui.peek_pointer_pos())
    });
    let end = TARGET + Vec2::new(10.0, 0.0);
    let started = DragState::Started {
        delta: Vec2::new(10.0, 0.0),
    };
    let idle = PointerButtonState::new(PointerButtonPhase::Idle, DragState::None);
    assert_eq!(
        frames,
        [
            (down(1), Some(TARGET)),
            (
                PointerButtonState::new(PointerButtonPhase::Held, started),
                Some(end)
            ),
            (
                PointerButtonState::new(PointerButtonPhase::Up { click: None }, DragState::Stopped),
                Some(end)
            ),
            (idle, None),
        ],
    );
}

/// A drag that goes out and comes back to 1 px from its press inside one frame is a drag, with its
/// start at the first move past the threshold, and no click; also where the press itself waits,
/// behind a click of another button.
#[test]
fn a_drag_out_and_back_inside_one_frame_is_no_click() {
    for behind_a_click in [false, true] {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.prime(2, scene);
        if behind_a_click {
            h.right_click(TARGET);
        }
        h.press(TARGET, PointerButton::Left);
        for x in [2.0, 30.0, 20.0, 1.0] {
            h.on_input(InputEvent::PointerMoved(TARGET + Vec2::new(x, 0.0)));
        }
        h.release(PointerButton::Left);
        let idle = PointerButtonState::new(PointerButtonPhase::Idle, DragState::None);
        let frames = step_until_idle(&mut h);
        let frames: Vec<_> = frames.into_iter().filter(|&left| left != idle).collect();
        let delta = |x| Vec2::new(x, 0.0);
        assert_eq!(
            frames,
            [
                down(1),
                held(DragState::Started { delta: delta(30.0) }),
                held(DragState::Active { delta: delta(1.0) }),
                up(DragState::Stopped),
            ],
            "behind a click: {behind_a_click}"
        );
    }
}

fn held(drag: DragState) -> PointerButtonState {
    PointerButtonState::new(PointerButtonPhase::Held, drag)
}

fn up(drag: DragState) -> PointerButtonState {
    PointerButtonState::new(PointerButtonPhase::Up { click: None }, drag)
}

/// A drag's last travel is read before its end, however it ends: latched at +10 and read, then
/// moved to +200 and +280 and ended before the next frame. The moves share that frame. The press
/// that shows a lost release lands after the cut.
#[test]
fn a_drags_end_waits_for_the_travel_it_shares_a_frame_with() {
    let left = PointerButton::Left;
    let lost = InputEvent::PointerPressed {
        button: left,
        kind: PointerKind::Mouse,
    };
    for (end, stop, after) in [
        (InputEvent::PointerReleased(left), DragState::Stopped, None),
        (InputEvent::PointerCanceled(left), DragState::Cut, None),
        (InputEvent::SurfaceFocusLost, DragState::Cut, None),
        // Off the target, at +280, so no press lands on it.
        (lost, DragState::Cut, Some(PointerButtonState::default())),
    ] {
        let mut h = Harness::mono(UVec2::new(400, 200));
        h.prime(2, scene);
        h.press(TARGET, left);
        h.drag_to(TARGET + Vec2::new(10.0, 0.0));
        step_until_idle(&mut h);
        h.drag_to(TARGET + Vec2::new(200.0, 0.0));
        h.drag_to(TARGET + Vec2::new(280.0, 0.0));
        h.frames_mut().on_input(end, Duration::ZERO);
        let delta = Vec2::new(280.0, 0.0);
        let frames = [
            Some(held(DragState::Active { delta })),
            Some(up(stop)),
            after,
        ];
        let want: Vec<_> = frames.into_iter().flatten().collect();
        let got = step_until_idle(&mut h);
        assert_eq!(got[..2], want[..2], "{end:?}");
        assert!(got.len() <= want.len(), "{end:?}: {got:?}");
    }
}

/// A move to where the pointer is carries no drag, so the end behind it costs no frame: a finger
/// lifts with a move to the point its last one read.
#[test]
fn a_move_that_carries_nothing_holds_no_end() {
    let mut h = Harness::mono(UVec2::new(400, 200));
    let at = TARGET + Vec2::new(10.0, 0.0);
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.drag_to(at);
    step_until_idle(&mut h);
    h.drag_to(at);
    h.release(PointerButton::Left);
    assert_eq!(step_until_idle(&mut h), [up(DragState::Stopped)]);
}

/// A drag stop and a fresh press fed together would break `PointerButtonState::new`'s invariant in one frame; spread, each state is a legal pair.
#[test]
fn a_drag_stop_and_a_new_press_never_share_a_frame() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.step(scene);
    h.drag_to(TARGET + Vec2::new(DRAG_THRESHOLD * 4.0, 0.0));
    h.step(scene);
    h.release(PointerButton::Left);
    h.press(TARGET, PointerButton::Left);
    let frames = step_until_idle(&mut h);
    assert_eq!(frames.len(), 2, "the stop, then the press");
    assert!(
        frames[0].drag.stopped(),
        "frame 1 reports the stop: {:?}",
        frames[0]
    );
    assert_eq!(frames[1], down(1), "frame 2 the fresh press, no stale stop");
}

/// A click elsewhere between two clicks on one widget breaks the run, though the third press is inside the window and radius.
#[test]
fn a_press_elsewhere_breaks_the_click_run() {
    let mut h = Harness::mono(UVec2::new(400, 200));
    h.prime(2, scene);
    h.click(TARGET);
    h.advance(Duration::from_millis(100));
    h.click(Vec2::new(300.0, 150.0));
    h.advance(Duration::from_millis(100));
    h.press(TARGET, PointerButton::Left);
    let frames = step_until_idle(&mut h);
    assert_eq!(frames.last(), Some(&down(1)), "{frames:?}");
}

/// A right-click between two left-clicks breaks the left run too.
#[test]
fn another_buttons_press_breaks_the_click_run() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.click(TARGET);
    h.press(TARGET, PointerButton::Right);
    h.release(PointerButton::Right);
    h.press(TARGET, PointerButton::Left);
    let frames = step_until_idle(&mut h);
    assert_eq!(frames.last(), Some(&down(1)), "{frames:?}");
}

fn field() -> WidgetId {
    WidgetId::from_hash("field")
}

#[derive(Clone, Copy, Debug)]
struct FieldPass {
    ended: Option<EditEnd>,
}

fn record_field(ui: &mut Ui, buffer: &mut String) -> FieldPass {
    Panel::hstack()
        .auto_id()
        .show(ui, |ui| {
            let r = TextEdit::new(buffer)
                .id(field())
                .size((Sizing::fixed(200.0), Sizing::fixed(30.0)))
                .show(ui);
            FieldPass { ended: r.ended }
        })
        .inner
}

/// `[Escape, 'a']`: Escape blurs the field in its frame, so `a` lands next frame unfocused and isn't typed in.
#[test]
fn a_key_after_escape_reaches_the_next_focus_owner() {
    let mut h = Harness::mono(UVec2::new(300, 100));
    let mut buffer = String::from("hello");
    h.prime(2, |ui| {
        record_field(ui, &mut buffer);
    });
    h.ui_mut().set_focus(field());
    h.frame(|ui| {
        record_field(ui, &mut buffer);
    });
    h.key(Key::Escape);
    h.key(Key::Char('a'));
    let escape = h.step(|ui| {
        record_field(ui, &mut buffer);
    });
    assert!(
        !escape.repaint_requested,
        "`a` reaches no one, so it owes no frame"
    );
    h.step(|ui| {
        record_field(ui, &mut buffer);
    });
    assert_eq!(buffer, "hello", "the blurred field typed nothing");
    assert_eq!(h.ui().focused(), None);
}

/// `[Enter, 'x']`: the caller reads the submitted value in Enter's frame; `x` is typed in the next.
/// Committed IME text is typed text, so `[Enter, ImeCommit("x")]` lands the same way.
#[test]
fn a_key_after_enter_is_typed_after_the_submit() {
    for commit in [false, true] {
        let mut h = Harness::mono(UVec2::new(300, 100));
        let mut buffer = String::from("hello");
        h.prime(2, |ui| {
            record_field(ui, &mut buffer);
        });
        h.ui_mut().set_focus(field());
        h.frame(|ui| {
            record_field(ui, &mut buffer);
        });
        h.key(Key::End);
        h.frame(|ui| {
            record_field(ui, &mut buffer);
        });
        h.key(Key::Enter);
        if commit {
            h.insert_text("x");
        } else {
            h.key(Key::Char('x'));
        }
        let enter = h.step_passes(|ui| record_field(ui, &mut buffer));
        assert_eq!(enter.a().ended, Some(EditEnd::Submitted), "commit {commit}");
        assert_eq!(buffer, "hello", "commit {commit}: submitted before `x`");
        h.step(|ui| {
            record_field(ui, &mut buffer);
        });
        assert_eq!(
            buffer, "hellox",
            "commit {commit}: `x` typed in the frame after"
        );
    }
}

/// A chord is a command though its press carries text, as `Alt+D` does on Windows and Linux: the `x`
/// behind it waits a frame, as the command may move focus.
#[test]
fn a_key_after_a_chord_that_carries_text_waits() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let watch = |ui: &mut Ui| {
        scene(ui);
        let _ = ui.keyboard_events(KeyboardWake::KEY);
    };
    h.prime(2, watch);
    h.hold_modifiers(Modifiers::CTRL);
    for c in ['d', 'x'] {
        h.on_input(InputEvent::KeyDown {
            key: Key::Char(c),
            repeat: false,
            physical: Key::Other,
            text: KeyText::from_char(c),
        });
    }
    let frames = sample_until_idle(&mut h, watch, |ui| {
        let presses = ui.keyboard_events(KeyboardWake::KEY).iter();
        presses.map(|press| press.key).collect::<Vec<_>>()
    });
    assert_eq!(frames, [[Key::Char('d')], [Key::Char('x')]]);
}

fn field_b() -> WidgetId {
    WidgetId::from_hash("field-b")
}

fn record_two_fields(ui: &mut Ui, a: &mut String, b: &mut String) {
    Panel::hstack().auto_id().show(ui, |ui| {
        TextEdit::new(a)
            .id(field())
            .size((Sizing::fixed(120.0), Sizing::fixed(30.0)))
            .show(ui);
        TextEdit::new(b)
            .id(field_b())
            .size((Sizing::fixed(120.0), Sizing::fixed(30.0)))
            .show(ui);
    });
}

#[derive(Clone, Copy, Debug)]
enum FocusMover {
    Tab,
    PressOnB,
}

/// Keys typed ahead of a focus move reach the field they were typed in: with `['a', Tab]` and
/// `['a', press on B]` fed together, `a` lands in A, and focus moves to B the frame after.
#[test]
fn keys_typed_before_a_focus_move_stay_with_their_field() {
    for mover in [FocusMover::Tab, FocusMover::PressOnB] {
        let mut h = Harness::mono(UVec2::new(300, 100));
        let (mut a, mut b) = (String::new(), String::new());
        h.prime(2, |ui| record_two_fields(ui, &mut a, &mut b));
        h.ui_mut().set_focus(field());
        h.frame(|ui| record_two_fields(ui, &mut a, &mut b));
        h.key(Key::Char('a'));
        match mover {
            FocusMover::Tab => {
                h.key(Key::Tab);
            }
            FocusMover::PressOnB => {
                h.click(field_b());
            }
        }
        h.frame(|ui| record_two_fields(ui, &mut a, &mut b));
        assert_eq!((a.as_str(), b.as_str()), ("a", ""), "{mover:?}");
        assert_eq!(h.ui().focused(), Some(field_b()), "{mover:?}");
    }
}

/// A Space that acts is a command: a second one waits a frame, so two strikes on a focused checkbox
/// toggle it twice, and letters behind one reach the field its click focuses.
#[test]
fn a_space_that_acts_holds_the_keys_behind_it() {
    use crate::widgets::button::Button;
    use crate::widgets::checkbox::Checkbox;

    let mut checked = false;
    let mut h = Harness::acting(UVec2::new(200, 200));
    let mut frame = |h: &mut Harness<Edit<bool>>| {
        h.frame_over(&mut checked, |ui, &checked| {
            let toggle = Checkbox::new(checked).id(target()).show(ui);
            toggle.on_event(ui, |edit| *edit);
        })
    };
    frame(&mut h);
    h.ui_mut().set_focus(target());
    frame(&mut h);
    h.type_text("  ");
    let step = |on: bool| [Edit::Changed(on), Edit::Committed(on)];
    assert_eq!(frame(&mut h), [step(true), step(false)].concat());

    let mut text = String::new();
    let mut h = Harness::mono(UVec2::new(200, 200));
    let mut record = |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            if Button::new().id(target()).show(ui).clicked() {
                ui.set_focus(field());
            }
            TextEdit::new(&mut text).id(field()).show(ui);
        });
    };
    h.frame(&mut record);
    h.ui_mut().set_focus(target());
    h.frame(&mut record);
    h.type_text(" abc");
    for _ in 0..4 {
        h.step(&mut record);
    }
    assert_eq!(text, "abc");
}

/// A press reads the modifiers it arrived under: Shift released in the batch that pressed waits a
/// frame, so the press frame still holds Shift.
#[test]
fn a_press_reads_the_modifiers_it_came_under() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.hold_modifiers(Modifiers::SHIFT);
    h.press(TARGET, PointerButton::Left);
    h.hold_modifiers(Modifiers::NONE);
    let seen = sample_until_idle(&mut h, scene, |ui| {
        (ui.response_for(target()).left, ui.modifiers())
    });
    assert_eq!(seen.first(), Some(&(down(1), Modifiers::SHIFT)), "{seen:?}");
    assert_eq!(
        seen.last().map(|&(_, mods)| mods),
        Some(Modifiers::NONE),
        "{seen:?}"
    );
}

/// A press or a release on nothing is read by a watcher under the modifiers it came under: Ctrl
/// pressed right after it lands a frame later.
#[test]
fn a_watched_edge_on_nothing_holds_a_modifier_change() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, watched_scene);
    let mods = |h: &mut Harness| {
        sample_until_idle(h, watched_scene, |ui| {
            let buttons = ui.pointer_events(PointerWake::BUTTONS).len();
            (buttons, ui.modifiers())
        })
    };
    let empty = Vec2::new(150.0, 150.0);
    mods(&mut h);
    h.press(empty, PointerButton::Left);
    h.hold_modifiers(Modifiers::CTRL);
    assert_eq!(mods(&mut h), [(1, Modifiers::NONE), (0, Modifiers::CTRL)]);
    h.release(PointerButton::Left);
    h.hold_modifiers(Modifiers::NONE);
    assert_eq!(mods(&mut h), [(1, Modifiers::CTRL), (0, Modifiers::NONE)]);
}

/// A held event that changes nothing owes a frame only where the policy records for it: a click and
/// then a move on the same widget take the press frame and the release frame, and one more under
/// `Always`.
#[test]
fn a_held_event_that_changes_nothing_owes_a_frame_only_under_always() {
    for (policy, frames) in [(InputPolicy::OnDelta, 2), (InputPolicy::Always, 3)] {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.prime(2, scene);
        h.ui_mut().set_input_policy(policy);
        h.click(TARGET);
        h.hover(TARGET + Vec2::X);
        assert_eq!(step_until_idle(&mut h).len(), frames, "{policy:?}");
    }
}

fn watched_scene(ui: &mut Ui) {
    scene(ui);
    let _ = ui.pointer_events(PointerWake::BUTTONS);
}

/// What one frame's pass A saw of the left button: the target's state, and the `Up`s watchers got.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LeftFrame {
    state: PointerButtonState,
    ups: usize,
}

fn step_watched_until_idle(h: &mut Harness) -> Vec<LeftFrame> {
    sample_until_idle(h, watched_scene, |ui| LeftFrame {
        state: ui.response_for(target()).left,
        ups: ui
            .captured_pointer_events()
            .iter()
            .filter(|e| matches!(e, PointerEvent::Released { .. }))
            .count(),
    })
}

/// `[P, R, P]` fed together lands one change a frame, each edge once: the second press finds the
/// first already released by the time it applies, so no release is made up for it.
#[test]
fn a_fast_double_press_reports_each_edge_once() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, watched_scene);
    h.press(TARGET, PointerButton::Left);
    h.release(PointerButton::Left);
    h.press(TARGET, PointerButton::Left);
    let frames = step_watched_until_idle(&mut h);
    let states: Vec<PointerButtonState> = frames.iter().map(|f| f.state).collect();
    assert_eq!(states, [down(1), up_click(1), down(2)]);
    assert_eq!(frames.iter().map(|f| f.ups).sum::<usize>(), 1, "{frames:?}");
}

/// A press while the button is still down means its release was lost: that capture ends as a cut
/// gesture, with no click, in its own frame, and the new press lands in the next.
#[test]
fn a_press_of_a_held_button_ends_the_lost_capture_without_a_click() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, watched_scene);
    h.press(TARGET, PointerButton::Left);
    h.step(watched_scene);
    h.frames_mut().on_input(
        InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse,
        },
        Duration::ZERO,
    );
    let frames = step_watched_until_idle(&mut h);
    let states: Vec<PointerButtonState> = frames.iter().map(|f| f.state).collect();
    assert_eq!(
        states,
        [
            PointerButtonState::new(PointerButtonPhase::Up { click: None }, DragState::None),
            down(2),
        ],
    );
    assert_eq!(
        frames.iter().map(|f| f.ups).sum::<usize>(),
        0,
        "nothing was released"
    );
}

/// A drag whose release was lost ends cut off, not released, before the press that shows the loss.
#[test]
fn a_press_of_a_held_button_cuts_the_lost_drag() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.step(scene);
    h.drag_to(TARGET + Vec2::new(DRAG_THRESHOLD * 4.0, 0.0));
    h.step(scene);
    h.frames_mut().on_input(
        InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse,
        },
        Duration::ZERO,
    );
    assert_eq!(
        step_until_idle(&mut h),
        [
            PointerButtonState::new(PointerButtonPhase::Up { click: None }, DragState::Cut),
            down(1),
        ],
    );
}

/// Losing surface focus right after a press waits a frame, so the press is seen before focus loss
/// ends it.
#[test]
fn focus_loss_after_a_press_ends_it_the_frame_after() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.on_input(InputEvent::SurfaceFocusLost);
    assert_eq!(
        step_until_idle(&mut h),
        [
            down(1),
            PointerButtonState::new(PointerButtonPhase::Up { click: None }, DragState::None),
        ],
    );
}

fn replacement() -> WidgetId {
    WidgetId::from_hash("replacement")
}

/// The scene with the target gone and another drag target in its place.
fn replaced_scene(ui: &mut Ui) {
    Panel::hstack().auto_id().show(ui, |ui| {
        Panel::zstack()
            .id(replacement())
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .sense(Sense::DRAG)
            .show(ui, |_| {});
    });
}

/// An eviction's cut edge lands in the frame after its widget vanished; a press held behind it
/// waits one more, so a cut and a fresh press of one button never share a frame.
#[test]
fn an_evicted_capture_and_a_held_press_never_share_a_frame() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.step(scene);
    h.drag_to(TARGET + Vec2::new(DRAG_THRESHOLD * 4.0, 0.0));
    h.release(PointerButton::Left);
    h.press(TARGET, PointerButton::Left);
    let frames = sample_until_idle(&mut h, replaced_scene, |ui| {
        ui.pointer_actions()
            .filter(|action| action.button == PointerButton::Left)
            .map(|action| action.edge)
            .collect::<Vec<_>>()
    });
    assert!(
        frames
            .iter()
            .any(|edges| edges.contains(&PointerEdge::DragCut)),
        "the eviction cuts the drag off: {frames:?}",
    );
    for edges in &frames {
        assert!(
            !(edges.contains(&PointerEdge::DragCut)
                && edges
                    .iter()
                    .any(|e| matches!(e, PointerEdge::Pressed { .. }))),
            "a cut and a press share a frame: {frames:?}",
        );
    }
    assert!(
        frames
            .iter()
            .flatten()
            .any(|e| matches!(e, PointerEdge::Pressed { .. })),
        "the held press lands: {frames:?}",
    );
}

/// A capture whose widget vanishes mid-drag ends with a stop edge; its frame records rather than paints from the retained tree.
#[test]
fn an_evicted_drag_asks_for_the_frame_that_reports_its_stop() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.prime(2, scene);
    h.press(TARGET, PointerButton::Left);
    h.step(scene);
    h.drag_to(TARGET + Vec2::new(DRAG_THRESHOLD * 4.0, 0.0));
    h.step(scene);
    let gone = h.step(|ui| {
        Panel::hstack().auto_id().show(ui, |_| {});
    });
    assert!(
        gone.repaint_requested,
        "the eviction's stop edge owes a frame and the report asks for it",
    );
}

/// A full queue flushes: the event past [`MAX_HELD`] held ones applies with all of them at once,
/// in order, so the queue stays bounded and loses none. Each command-key press waits a frame of
/// its own, so presses fed with no frame between them fill the queue.
#[test]
fn a_full_queue_applies_every_held_event_at_once() {
    let scene = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::zstack()
                .id(target())
                .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                .focusable(true)
                .show(ui, |_| {});
        });
    };
    let mut h = Harness::mono(UVec2::new(200, 120));
    h.frame(scene);
    h.ui_mut().set_focus(target());
    h.frame(scene);

    // The first press applies; the next MAX_HELD wait and fill the queue.
    for _ in 0..=MAX_HELD {
        h.on_input(InputEvent::key_down(Key::ArrowDown));
    }
    assert!(h.ui().input().has_held_input(), "the queue is full");
    h.on_input(InputEvent::key_down(Key::ArrowDown));
    assert!(!h.ui().input().has_held_input(), "the full queue flushed");
    let presses = h.frame_value(|ui| {
        scene(ui);
        ui.keyboard_events(KeyboardWake::KEY).len()
    });
    assert_eq!(presses, MAX_HELD + 2, "every press reached the frame");
}
