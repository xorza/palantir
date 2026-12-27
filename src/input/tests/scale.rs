//! A change of scale under a pointer that stands still: each kept position is said again in the new
//! layout's logical px.

use crate::cascade::PressTarget;
use crate::display::system_scale::SystemScale;
use crate::host::harness::Harness;
use crate::input::Input;
use crate::input::capture::{Capture, DOUBLE_CLICK_INTERVAL, PressMotion};
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::input::watch::PointerWake;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};
use std::time::Duration;

fn scale(factor: f32) -> SystemScale {
    SystemScale::new(factor).unwrap()
}

/// The pointer at physical (80, 20) is at (80, 20) at scale 1 and (40, 10) at 2. A press held over
/// the change is still a click where the next move reports the same place, and a second click there
/// makes a double-click.
#[test]
fn a_still_press_over_a_scale_change_is_a_click() {
    let id = WidgetId::from_hash("pressed");
    let button = |ui: &mut Ui| {
        Button::new()
            .id(id)
            .size((100.0, 40.0))
            .sense(Sense::CLICK | Sense::DRAG)
            .show(ui)
            .left
    };
    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(|ui| {
        button(ui);
    });
    h.press(Vec2::new(80.0, 20.0), PointerButton::Left);
    h.frame(|ui| {
        button(ui);
    });
    h.set_system_scale(scale(2.0));
    h.frame(|ui| {
        button(ui);
    });
    assert_eq!(h.ui().peek_pointer_pos(), Some(Vec2::new(40.0, 10.0)));

    let still = InputEvent::PointerMoved(Vec2::new(40.0, 10.0));
    h.on_input(still);
    let held = h.frame_passes(button);
    assert_eq!(held.a().drag, DragState::None);
    h.release(PointerButton::Left);
    assert!(h.frame_passes(button).a().clicked());

    h.set_system_scale(scale(1.0));
    h.frame(|ui| {
        button(ui);
    });
    h.press(Vec2::new(80.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    let doubled = [(); 2].map(|()| h.frame_passes(button).a().double_clicked());
    assert!(doubled.contains(&true));
}

/// Physical (100, 100) at scale 1.25 is (80, 80): the pointer leaves what lies at (100, 100) for
/// what lies there, with no event of its own.
#[test]
fn a_still_pointer_hovers_what_the_new_scale_puts_under_it() {
    let [near, far] =
        [("near", 75.0), ("far", 95.0)].map(|(name, at)| (WidgetId::from_hash(name), at));
    let body = |ui: &mut Ui| {
        Panel::canvas().auto_id().show(ui, |ui| {
            for (id, at) in [near, far] {
                Button::new()
                    .id(id)
                    .at((at, at))
                    .size((10.0, 10.0))
                    .show(ui);
            }
        });
    };
    let mut h = Harness::mono(UVec2::new(300, 300));
    h.frame(body);
    h.on_input(InputEvent::PointerMoved(Vec2::splat(100.0)));
    h.frame(body);
    assert!(h.ui().is_hover_within(far.0), "premise");
    h.set_system_scale(scale(1.25));
    h.frame(body);
    assert!(h.ui().is_hover_within(near.0));
    assert!(!h.ui().is_hover_within(far.0));
}

/// What a record painted at the pointer follows it to where the new scale puts it: physical
/// (100, 100) is (80, 80) at 1.25, which the scale's own frame reads too late, so it asks for one
/// more and that one for none. So it is under a watch of the moves and under a held press; with
/// neither, nothing read the place.
#[test]
fn a_pointers_place_at_a_new_scale_reaches_its_readers() {
    let id = WidgetId::from_hash("pressed");
    for (watches, presses, asks) in [
        (true, false, true),
        (false, true, true),
        (false, false, false),
    ] {
        let label = format!("watch {watches}, press {presses}");
        let mut record = |ui: &mut Ui| {
            Button::new().id(id).size((200.0, 200.0)).show(ui);
            if watches {
                ui.pointer_pos()
            } else {
                ui.peek_pointer_pos()
            }
        };
        let mut h = Harness::mono(UVec2::new(300, 300));
        h.frame_value(&mut record);
        h.on_input(InputEvent::PointerMoved(Vec2::splat(100.0)));
        if presses {
            h.press(Vec2::splat(100.0), PointerButton::Left);
        }
        // The look the hover or the press begins settles first.
        h.advance_frames(10, Duration::from_millis(50), |ui| {
            record(ui);
        });

        h.set_system_scale(scale(1.25));
        let mut read = Vec::new();
        let mut frame = |h: &mut Harness| {
            let report = h.step(|ui| read.push(record(ui)));
            report.repaint_requested
        };
        assert_eq!(frame(&mut h), asks, "{label}: the scale's frame");
        assert!(!frame(&mut h), "{label}: the one after");
        assert_eq!(
            read,
            [100.0, 80.0].map(|at| Some(Vec2::splat(at))),
            "{label}"
        );
    }
}

/// A new scale is a move to a row of the pointer's moves: physical (100, 100) is (80, 80) at 1.25,
/// which the frame after the scale's own hands over, once.
#[test]
fn a_row_of_moves_hears_the_place_a_new_scale_gives() {
    let mut h = Harness::builder(UVec2::new(300, 300))
        .actions::<PointerEvent>()
        .mono()
        .build();
    let frame = |h: &mut Harness<PointerEvent>| {
        h.frame(|ui| ui.on_pointer(PointerWake::MOVE, |event| event));
        h.take_actions()
    };
    frame(&mut h);
    h.on_input(InputEvent::PointerMoved(Vec2::splat(100.0)));
    assert_eq!(frame(&mut h), [PointerEvent::Moved(Vec2::splat(100.0))]);
    h.set_system_scale(scale(1.25));
    assert_eq!(frame(&mut h), []);
    assert_eq!(frame(&mut h), [PointerEvent::Moved(Vec2::splat(80.0))]);
    assert_eq!(frame(&mut h), []);
}

/// A held move is said again too, and so is the press a move is measured from: pressed at 10, said
/// again as 5, a pointer at 8 has gone 3 px, under the 4 a drag starts at. A latched drag keeps the
/// origin 10, so with the pointer at 30, said again as 15, its travel is 5.
#[test]
fn held_moves_and_captures_are_restated() {
    let mut input = Input::new();
    let feed = |input: &mut Input, event| {
        input.feed(event);
    };
    feed(&mut input, InputEvent::PointerMoved(Vec2::splat(20.0)));
    input.restate_scale(1.0, 2.0);
    assert_eq!(
        input.pointer_pos_after_held_input(),
        Some(Vec2::splat(10.0))
    );

    let at = |x: f32| Vec2::new(x, 0.0);
    let press = || {
        let mut capture = Capture::default();
        let target = PressTarget {
            id: WidgetId::from_hash("target"),
            sense: Sense::DRAG,
        };
        capture.begin_press(
            target,
            at(10.0),
            PointerKind::Mouse,
            Duration::ZERO,
            DOUBLE_CLICK_INTERVAL,
        );
        capture
    };
    let mut still = press();
    assert_eq!(still.travel_to(at(13.0)), PressMotion::Still);
    still.restate(0.5);
    assert_eq!(still.travel_to(at(8.0)), PressMotion::Still, "3 px from 5");
    assert_eq!(
        still.travel_to(at(9.0)),
        PressMotion::Latched,
        "4 px from 5"
    );

    let mut dragged = press();
    assert_eq!(dragged.travel_to(at(30.0)), PressMotion::Latched);
    dragged.restate(0.5);
    let drag = dragged
        .button_state(WidgetId::from_hash("target"), TranslateScale::IDENTITY)
        .drag;
    assert_eq!(drag.delta(), Some(at(5.0)));
}
