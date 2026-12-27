//! Gestures fed between two frames are spread one change of a kind per frame by `InputQueue`; each case steps frame by frame.

use std::cell::RefCell;
use std::convert::Infallible;
use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Taking;
use crate::input::capture::DRAG_THRESHOLD;
use crate::input::input_queue::MAX_HELD;
use crate::input::test_internals::{Heard, listen};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::drag::DragPhase;
use crate::primitives::input::interaction::press_state::PressState;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::Ui;
use crate::ui::commands::Commands;
use crate::ui::edit::Edit;
use crate::ui::edit_end::EditEnd;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::test_internals::Typed;

const TARGET: Vec2 = Vec2::new(50.0, 50.0);

const LEFT: PointerButton = PointerButton::Left;

fn target() -> WidgetId {
    WidgetId::from_hash("target")
}

fn draggable(ui: &mut Ui<Heard>, id: WidgetId) {
    Panel::hstack().auto_id().show(ui, |ui| {
        let block = Block::new().id(id).size(100.0).sense(Sense::DRAG).show(ui);
        listen(block, ui);
    });
}

fn scene(ui: &mut Ui<Heard>) {
    draggable(ui, target());
}

fn warm() -> Harness<Heard> {
    let mut h = Harness::acting(UVec2::new(400, 200));
    h.prime(2, scene);
    h
}

/// Step frames recording `record` while input owes one, with the actions of each frame and what
/// `record` read in it.
fn read_until_idle<A: 'static, T>(
    h: &mut Harness<A>,
    mut record: impl FnMut(&mut Ui<A>) -> T,
) -> Vec<(Vec<A>, T)> {
    let mut frames = Vec::new();
    loop {
        let mut read = None;
        let report = h.step(|ui| read = Some(record(ui)));
        frames.push((h.take_actions(), read.expect("the frame recorded")));
        if !report.repaint_requested {
            return frames;
        }
    }
}

/// The actions of each frame until input is idle.
fn step_until_idle<A: 'static>(h: &mut Harness<A>, record: impl FnMut(&mut Ui<A>)) -> Vec<Vec<A>> {
    let frames = read_until_idle(h, record);
    frames.into_iter().map(|(actions, ())| actions).collect()
}

const fn pressed(count: u8) -> Heard {
    Heard::Press(LEFT, count)
}

const fn clicked(count: u8) -> Heard {
    Heard::Click(LEFT, count)
}

const fn dragged(phase: DragPhase, by: f32) -> Heard {
    Heard::Drag(LEFT, phase, Vec2::new(by, 0.0))
}

/// A press of the left button right as the platform sends it, with no check of the harness's that
/// it is up.
fn press_again(h: &mut Harness<Heard>) {
    let press = InputEvent::PointerPressed {
        button: LEFT,
        kind: PointerKind::Mouse,
    };
    h.frames_mut().on_input(press, Duration::ZERO);
}

/// Each batch fed between two frames against the frames it lands in: a press and a release of one
/// button never share one, and arrival times, not frames, decide the double click. Moves on the
/// widget behind the click owe no frame.
#[test]
fn each_batch_lands_one_button_change_per_frame() {
    let mut h = warm();
    h.press(TARGET, LEFT);
    assert_eq!(step_until_idle(&mut h, scene), [[pressed(1)]]);

    let mut h = warm();
    h.click(TARGET);
    h.hover(TARGET + Vec2::X);
    assert_eq!(step_until_idle(&mut h, scene), [[pressed(1)], [clicked(1)]]);

    let mut h = warm();
    h.double_click(TARGET);
    assert_eq!(
        step_until_idle(&mut h, scene),
        [
            vec![pressed(1)],
            vec![clicked(1)],
            vec![pressed(2)],
            vec![clicked(2), Heard::Double]
        ],
    );
}

/// A whole drag fed between two frames shows each of its steps in a frame of its own: the press
/// where it landed, the drag's start with its travel, and the stop. The pointer leaves after them
/// all.
#[test]
fn a_drag_inside_one_frame_shows_its_press_its_start_and_its_stop() {
    let mut h = warm();
    let end = TARGET + Vec2::new(10.0, 0.0);
    h.press(TARGET, LEFT);
    h.drag_to(end);
    h.release(LEFT);
    h.on_input(InputEvent::PointerLeft);
    let frames = read_until_idle(&mut h, |ui| {
        scene(ui);
        ui.input().peek_pointer_pos()
    });
    assert_eq!(
        frames,
        [
            (vec![pressed(1)], Some(TARGET)),
            (vec![dragged(DragPhase::Started, 10.0)], Some(end)),
            (vec![dragged(DragPhase::Stopped, 10.0)], Some(end)),
            (vec![], None),
        ],
    );
}

/// A drag that goes out and comes back to 1 px from its press inside one frame is a drag, with its
/// start at the first move past the threshold, and no click; also where the press itself waits,
/// behind a click of another button.
#[test]
fn a_drag_out_and_back_inside_one_frame_is_no_click() {
    for behind_a_click in [false, true] {
        let mut h = warm();
        if behind_a_click {
            h.right_click(TARGET);
        }
        h.press(TARGET, LEFT);
        for x in [2.0, 30.0, 20.0, 1.0] {
            h.on_input(InputEvent::PointerMoved(TARGET + Vec2::new(x, 0.0)));
        }
        h.release(LEFT);
        let frames = step_until_idle(&mut h, scene)
            .into_iter()
            .filter_map(|mut heard| {
                heard.retain(|heard| {
                    !matches!(
                        heard,
                        Heard::Press(PointerButton::Right, _)
                            | Heard::Click(PointerButton::Right, _)
                    )
                });
                (!heard.is_empty()).then_some(heard)
            });
        assert_eq!(
            frames.collect::<Vec<_>>(),
            [
                [pressed(1)],
                [dragged(DragPhase::Started, 30.0)],
                [dragged(DragPhase::Moved, 1.0)],
                [dragged(DragPhase::Stopped, 1.0)],
            ],
            "behind a click: {behind_a_click}"
        );
    }
}

/// A drag's last travel is read before its end, however it ends: latched at +10 and read, then
/// moved to +200 and +280 and ended before the next frame. The moves share that frame. The press
/// that shows a lost release lands after the cut, here on nothing.
#[test]
fn a_drags_end_waits_for_the_travel_it_shares_a_frame_with() {
    let lost = InputEvent::PointerPressed {
        button: LEFT,
        kind: PointerKind::Mouse,
    };
    for (end, phase) in [
        (InputEvent::PointerReleased(LEFT), DragPhase::Stopped),
        (InputEvent::PointerCanceled(LEFT), DragPhase::Cut),
        (InputEvent::SurfaceFocusLost, DragPhase::Cut),
        (lost, DragPhase::Cut),
    ] {
        let mut h = warm();
        h.press(TARGET, LEFT);
        h.drag_to(TARGET + Vec2::new(10.0, 0.0));
        step_until_idle(&mut h, scene);
        h.drag_to(TARGET + Vec2::new(200.0, 0.0));
        h.drag_to(TARGET + Vec2::new(280.0, 0.0));
        h.frames_mut().on_input(end, Duration::ZERO);
        let got = step_until_idle(&mut h, scene);
        let want = [[dragged(DragPhase::Moved, 280.0)], [dragged(phase, 280.0)]];
        assert_eq!(got[..2], want, "{end:?}");
        assert!(got[2..].iter().all(Vec::is_empty), "{end:?}: {got:?}");
    }
}

/// A move to where the pointer is carries no drag, so the end behind it costs no frame: a finger
/// lifts with a move to the point its last one read.
#[test]
fn a_move_that_carries_nothing_holds_no_end() {
    let mut h = warm();
    let at = TARGET + Vec2::new(10.0, 0.0);
    h.press(TARGET, LEFT);
    h.drag_to(at);
    step_until_idle(&mut h, scene);
    h.drag_to(at);
    h.release(LEFT);
    assert_eq!(
        step_until_idle(&mut h, scene),
        [[dragged(DragPhase::Stopped, 10.0)]]
    );
}

/// A harness with a drag of [`FAR`] on the target, heard already.
fn dragging() -> Harness<Heard> {
    let mut h = warm();
    h.press(TARGET, LEFT);
    h.step(scene);
    h.drag_to(TARGET + Vec2::new(FAR, 0.0));
    h.step(scene);
    h.take_actions();
    h
}

const FAR: f32 = DRAG_THRESHOLD * 4.0;

#[test]
fn a_drag_stop_and_a_new_press_never_share_a_frame() {
    let mut h = dragging();
    h.release(LEFT);
    h.press(TARGET, LEFT);
    assert_eq!(
        step_until_idle(&mut h, scene),
        [[dragged(DragPhase::Stopped, FAR)], [pressed(1)]]
    );
}

/// A click elsewhere between two clicks on one widget breaks the run, though the third press is
/// inside the window and radius; so does a click of another button on it.
#[test]
fn a_press_elsewhere_or_of_another_button_breaks_the_click_run() {
    let elsewhere = |h: &mut Harness<Heard>| _ = h.click(Vec2::new(300.0, 150.0));
    let other = |h: &mut Harness<Heard>| _ = h.right_click(TARGET);
    let betweens: [fn(&mut Harness<Heard>); 2] = [elsewhere, other];
    for between in betweens {
        let mut h = warm();
        h.click(TARGET);
        h.advance(Duration::from_millis(100));
        between(&mut h);
        h.advance(Duration::from_millis(100));
        h.press(TARGET, LEFT);
        let frames = step_until_idle(&mut h, scene);
        assert_eq!(frames.last(), Some(&vec![pressed(1)]), "{frames:?}");
    }
}

fn field() -> WidgetId {
    WidgetId::from_hash("field")
}

fn record_field(ui: &mut Ui<Infallible>, buffer: &mut String) {
    Panel::hstack().auto_id().show(ui, |ui| {
        TextEdit::live(ui, field(), buffer)
            .size((200.0, 30.0))
            .show(ui);
    });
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

/// `[Enter, 'x']`: the submit hands over the text without the `x`, which is typed after it, by a key
/// and by an input method alike.
#[test]
fn a_key_after_enter_is_typed_after_the_submit() {
    for commit in [false, true] {
        let mut h = Harness::acting(UVec2::new(300, 100));
        let mut buffer = String::from("hello");
        let mut frame = |h: &mut Harness<Typed>| {
            h.frame_over(&mut buffer, |ui, text| {
                TextEdit::new(text.as_str()).id(field()).show(ui).typed(ui);
            })
        };
        frame(&mut h);
        h.ui_mut().set_focus(field());
        h.key(Key::End);
        h.key(Key::Char('!'));
        assert_eq!(frame(&mut h), [Typed::Changed("hello!".to_owned())]);
        h.key(Key::Enter);
        if commit {
            h.insert_text("x");
        } else {
            h.key(Key::Char('x'));
        }
        let mut given = frame(&mut h);
        given.extend(frame(&mut h));
        let want = [
            Typed::Committed("hello!".to_owned()),
            Typed::Ended(EditEnd::Submitted),
            Typed::Changed("hello!x".to_owned()),
        ];
        assert_eq!(given, want, "input method {commit}");
    }
}

/// A chord is a command though its press carries text, as `Alt+D` does on Windows and Linux: the `x`
/// behind it waits a frame, as the command may move focus.
#[test]
fn a_key_after_a_chord_that_carries_text_waits() {
    let rows = |ui: &mut Ui<Key>| ui.on_keys(|press| press.key);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.prime(2, rows);
    h.hold_modifiers(Modifiers::CTRL);
    for c in ['d', 'x'] {
        h.on_input(InputEvent::KeyDown {
            key: Key::Char(c),
            repeat: false,
            physical: Key::Other,
            text: KeyText::from_char(c),
        });
    }
    assert_eq!(
        step_until_idle(&mut h, rows),
        [[Key::Char('d')], [Key::Char('x')]]
    );
}

fn field_b() -> WidgetId {
    WidgetId::from_hash("field-b")
}

fn record_two_fields(ui: &mut Ui<Infallible>, a: &mut String, b: &mut String) {
    Panel::hstack().auto_id().show(ui, |ui| {
        TextEdit::live(ui, field(), a).size((120.0, 30.0)).show(ui);
        TextEdit::live(ui, field_b(), b)
            .size((120.0, 30.0))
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

/// A Space or a letter that acts is a command: a second one waits a frame, so two strikes on a
/// focused checkbox toggle it twice, and letters behind a Space on a button, or behind a letter a
/// row takes with nothing focused, reach the field it focuses.
#[test]
fn a_typing_key_that_acts_holds_the_keys_behind_it() {
    enum Act {
        Focus,
        Text(String),
    }

    use crate::widgets::button::Button;
    use crate::widgets::checkbox::Checkbox;

    let mut checked = false;
    let mut h = Harness::acting(UVec2::new(200, 200));
    let mut frame = |h: &mut Harness<Edit<bool>>| {
        h.frame_over(&mut checked, |ui, &checked| {
            Checkbox::new(checked)
                .id(target())
                .show(ui)
                .on_event(ui, |edit| edit);
        })
    };
    frame(&mut h);
    h.ui_mut().set_focus(target());
    frame(&mut h);
    h.type_text("  ");
    let step = |on: bool| [Edit::Changed(on), Edit::Committed(on)];
    assert_eq!(frame(&mut h), [step(true), step(false)].concat());

    let text = RefCell::new(String::new());
    let mut app = Taking::new(
        (),
        |(), act, _: &Window, commands: &mut Commands<Act>| match act {
            Act::Focus => commands.focus(field()),
            Act::Text(typed) => *text.borrow_mut() = typed,
        },
        |ui, ()| {
            ui.on_key(Key::Char('n'), |_| Act::Focus);
            ui.on_shortcut(Shortcut::key(Key::Char('m')), |_| Act::Focus);
            Panel::vstack().auto_id().show(ui, |ui| {
                Button::new()
                    .id(target())
                    .show(ui)
                    .on_click(ui, |_| Act::Focus);
                TextEdit::new(text.borrow().as_str())
                    .id(field())
                    .show(ui)
                    .on_change(ui, Act::Text);
            });
        },
    );
    for (focused, keys) in [(Some(target()), " abnm"), (None, "nabnm"), (None, "mabnm")] {
        text.borrow_mut().clear();
        let mut h = Harness::acting(UVec2::new(200, 200));
        h.frame_app(&mut app);
        if let Some(id) = focused {
            h.ui_mut().set_focus(id);
        }
        h.frame_app(&mut app);
        h.type_text(keys);
        h.settled(&mut app);
        assert_eq!(*text.borrow(), "abnm", "{keys:?}");
    }
}

/// A press reads the modifiers it arrived under: Shift released in the batch that pressed waits a
/// frame, so the press frame still holds Shift.
#[test]
fn a_press_reads_the_modifiers_it_came_under() {
    let mut h = warm();
    h.hold_modifiers(Modifiers::SHIFT);
    h.press(TARGET, LEFT);
    h.hold_modifiers(Modifiers::NONE);
    let frames = read_until_idle(&mut h, |ui| {
        scene(ui);
        ui.modifiers()
    });
    assert_eq!(
        frames,
        [
            (vec![pressed(1)], Modifiers::SHIFT),
            (vec![], Modifiers::NONE)
        ]
    );
}

/// A press or a release on nothing reaches a row under the modifiers it came under: Ctrl
/// pressed right after it lands a frame later.
#[test]
fn a_watched_edge_on_nothing_holds_a_modifier_change() {
    let mut h = Harness::acting(UVec2::new(200, 200));
    let read = |h: &mut Harness<PointerEvent>| {
        let frames = read_until_idle(h, |ui| {
            ui.on_pointer(PointerWake::BUTTONS, |event| event);
            ui.modifiers()
        });
        let count = |(events, mods): (Vec<_>, _)| (events.len(), mods);
        frames.into_iter().map(count).collect::<Vec<_>>()
    };
    read(&mut h);
    h.press(TARGET, LEFT);
    h.hold_modifiers(Modifiers::CTRL);
    assert_eq!(read(&mut h), [(1, Modifiers::NONE), (0, Modifiers::CTRL)]);
    h.release(LEFT);
    h.hold_modifiers(Modifiers::NONE);
    assert_eq!(read(&mut h), [(1, Modifiers::CTRL), (0, Modifiers::NONE)]);
}

/// `[P, R, P]` fed together lands one change a frame, each edge once: the second press finds the
/// first already released by the time it applies, so no release is made up for it.
#[test]
fn a_fast_double_press_reports_each_edge_once() {
    let mut h = warm();
    h.press(TARGET, LEFT);
    h.release(LEFT);
    h.press(TARGET, LEFT);
    assert_eq!(
        step_until_idle(&mut h, scene),
        [[pressed(1)], [clicked(1)], [pressed(2)]]
    );
}

/// A press while the button is still down means its release was lost: that press ends in a frame of
/// its own, with no click, or its drag cut off and not released, and the new one lands in the next.
#[test]
fn a_press_of_a_held_button_ends_the_lost_one_first() {
    let mut h = warm();
    h.press(TARGET, LEFT);
    h.step(scene);
    h.take_actions();
    press_again(&mut h);
    assert_eq!(step_until_idle(&mut h, scene), [vec![], vec![pressed(2)]]);

    let mut h = dragging();
    press_again(&mut h);
    assert_eq!(
        step_until_idle(&mut h, scene),
        [[dragged(DragPhase::Cut, FAR)], [pressed(1)]]
    );
}

/// Losing surface focus right after a press waits a frame, so the press is seen before focus loss
/// ends it.
#[test]
fn focus_loss_after_a_press_ends_it_the_frame_after() {
    let mut h = warm();
    h.press(TARGET, LEFT);
    h.on_input(InputEvent::SurfaceFocusLost);
    let frames = read_until_idle(&mut h, |ui| {
        scene(ui);
        ui.response_for(target()).left
    });
    assert_eq!(
        frames,
        [
            (vec![pressed(1)], PressState::Held),
            (vec![], PressState::None)
        ]
    );
}

/// An eviction's cut lands in the frame after its widget vanished; a press held behind it waits one
/// more, so a cut and a fresh press of one button never share a frame. The press lands on the
/// target's replacement.
#[test]
fn an_evicted_capture_and_a_held_press_never_share_a_frame() {
    let mut h = warm();
    h.press(TARGET, LEFT);
    h.step(scene);
    h.take_actions();
    h.drag_to(TARGET + Vec2::new(FAR, 0.0));
    h.release(LEFT);
    h.press(TARGET, LEFT);
    let replaced = |ui: &mut Ui<Heard>| draggable(ui, WidgetId::from_hash("replacement"));
    assert_eq!(
        step_until_idle(&mut h, replaced),
        [
            [dragged(DragPhase::Started, FAR)],
            [dragged(DragPhase::Cut, FAR)],
            [pressed(1)]
        ]
    );
}

/// A capture whose widget vanishes mid-drag ends with a stop edge; its frame records rather than paints from the retained tree.
#[test]
fn an_evicted_drag_asks_for_the_frame_that_reports_its_stop() {
    let mut h = dragging();
    let gone = h.step(|ui| {
        Panel::hstack().auto_id().show(ui, |_| {});
    });
    assert!(gone.repaint_requested);
}

/// The press that flushes a full queue cuts the drag whose release was lost, as any other does. A
/// right press on the target holds back the modifier changes that fill the queue, and the last
/// held event takes the pointer off the surface, so the left press lands on nothing. The modifiers
/// restate the drag, once in their frame.
#[test]
fn a_flush_cuts_the_lost_drag() {
    let mut h = dragging();
    h.press(TARGET + Vec2::new(FAR, 0.0), PointerButton::Right);
    for idx in 1..MAX_HELD {
        let mods = [Modifiers::NONE, Modifiers::SHIFT][idx % 2];
        h.on_input(InputEvent::ModifiersChanged(mods));
    }
    h.on_input(InputEvent::PointerLeft);
    assert_eq!(h.ui().input().held_input_room(), 0, "the queue is full");
    press_again(&mut h);
    assert!(!h.ui().input().has_held_input(), "the full queue flushed");
    let heard = step_until_idle(&mut h, scene).concat();
    assert_eq!(
        heard,
        [
            Heard::Press(PointerButton::Right, 1),
            dragged(DragPhase::Moved, FAR),
            dragged(DragPhase::Cut, FAR)
        ]
    );
}

/// A full queue flushes: the event past [`MAX_HELD`] held ones applies with all of them at once,
/// in order, so the queue stays bounded and loses none. Each command-key press waits a frame of
/// its own, so presses fed with no frame between them fill the queue.
#[test]
fn a_full_queue_applies_every_held_event_at_once() {
    let rows = |ui: &mut Ui<()>| ui.on_key(Key::ArrowDown, |_| ());
    let mut h = Harness::acting(UVec2::new(200, 120));
    h.frame(rows);

    // The first press applies; the next MAX_HELD wait and fill the queue.
    for _ in 0..=MAX_HELD {
        h.on_input(InputEvent::key_down(Key::ArrowDown));
    }
    assert!(h.ui().input().has_held_input(), "the queue is full");
    h.on_input(InputEvent::key_down(Key::ArrowDown));
    assert!(!h.ui().input().has_held_input(), "the full queue flushed");
    h.step(rows);
    assert_eq!(h.take_actions().len(), MAX_HELD + 2);
}
