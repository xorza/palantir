//! `InputDelta::repaint_requested` gating: pointer moves over inert surfaces leave it false.

use crate::host::harness::Harness;
use crate::input::tests::forged_focus;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};

fn build_hover_target(ui: &mut Ui) {
    Panel::hstack()
        .id(WidgetId::from_hash("hot"))
        .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
        .sense(Sense::HOVER)
        .show(ui, |_| {});
}

fn build_two_hover_targets(ui: &mut Ui) {
    Panel::hstack()
        .id(WidgetId::from_hash("outer"))
        .size(SizeSpec::HUG)
        .show(ui, |ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("a"))
                .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                .sense(Sense::HOVER)
                .show(ui, |_| {});
            Panel::hstack()
                .id(WidgetId::from_hash("b"))
                .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                .sense(Sense::HOVER)
                .show(ui, |_| {});
        });
}

#[test]
fn move_over_inert_surface_does_not_request_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.hover(Vec2::new(200.0, 200.0));
    let delta = h.hover(Vec2::new(250.0, 220.0));
    assert!(
        !delta.repaint_requested,
        "move over empty surface: no repaint"
    );
}

#[test]
fn move_within_same_hovered_widget_does_not_request_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    let enter = h.hover(Vec2::new(20.0, 20.0));
    assert!(enter.repaint_requested, "enter hover target → repaint");
    let inside = h.hover(Vec2::new(50.0, 50.0));
    assert!(
        !inside.repaint_requested,
        "move inside same hover target: no repaint",
    );
}

#[test]
fn move_from_inert_into_hover_target_requests_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.hover(Vec2::new(300.0, 300.0));
    let delta = h.hover(Vec2::new(20.0, 20.0));
    assert!(delta.repaint_requested);
}

#[test]
fn move_between_two_hover_targets_requests_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 200));
    h.frame(build_two_hover_targets);
    h.hover(Vec2::new(20.0, 20.0));
    let delta = h.hover(Vec2::new(150.0, 20.0));
    assert!(delta.repaint_requested, "hovered widget changed → repaint");
}

#[test]
fn move_during_active_capture_requests_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("hot"))
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .sense(Sense::CLICK)
            .show(ui, |_| {});
    };
    h.frame(build);
    h.press(Vec2::new(50.0, 50.0), PointerButton::Left);
    // Under the drag threshold, but a press is held, so the widget reads its drag delta.
    let delta = h.hover(Vec2::new(51.0, 51.0));
    assert!(
        delta.repaint_requested,
        "move while capture is active → repaint (drag widgets consume delta)",
    );
}

#[test]
fn pointer_left_after_hover_requests_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.hover(Vec2::new(50.0, 50.0));
    let delta = h.pointer_left();
    assert!(delta.repaint_requested, "leave while hovered → repaint");
}

#[test]
fn pointer_left_with_nothing_active_does_not_request_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    let delta = h.pointer_left();
    assert!(!delta.repaint_requested);
}

/// `ModifiersChanged` wakes only with a `KeyboardWake::MODIFIER` watcher; focus alone does not.
#[test]
fn modifiers_wake_only_for_a_watcher() {
    use crate::primitives::input::keyboard::modifiers::Modifiers;
    use crate::primitives::input::watch::KeyboardWake;
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);

    assert!(
        !h.on_input(InputEvent::ModifiersChanged(Modifiers::NONE))
            .repaint_requested,
    );

    h.ui_mut().set_focus(forged_focus());
    assert!(
        !h.on_input(InputEvent::ModifiersChanged(Modifiers::SHIFT))
            .repaint_requested,
    );
    h.ui_mut().clear_focus();

    h.frame(|ui| {
        build_hover_target(ui);
        ui.keyboard_events(KeyboardWake::MODIFIER);
    });
    assert!(
        h.on_input(InputEvent::ModifiersChanged(Modifiers::NONE))
            .repaint_requested,
    );
}

/// `KeyDown` wakes only when a focused widget would consume it or a chord watcher asked for it.
#[test]
fn keydown_wakes_only_when_focus_or_watch_exists() {
    use crate::primitives::input::keyboard::key::Key;

    use crate::primitives::input::watch::PointerWake;
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);

    let delta = h.key_down(Key::Enter);
    assert!(!delta.repaint_requested, "idle key must skip the frame");
    assert!(
        !h.ui_mut().input_mut().take_action_flag(),
        "unrouted key must not schedule a settling pass",
    );

    h.ui_mut().set_focus(forged_focus());
    let delta = h.key_down(Key::Enter);
    assert!(delta.repaint_requested);

    // Watches are cleared pre-record, so re-assert it.
    h.ui_mut().clear_focus();
    h.frame(|ui| {
        build_hover_target(ui);
        ui.watch_shortcut(Key::Escape);
        let _ = PointerWake::BUTTONS;
    });
    let delta = h.key_down(Key::Escape);
    assert!(delta.repaint_requested);
}

/// Press and release on an inert surface with no focus or popup is a true no-op: the host can skip
/// the frame.
#[test]
fn press_release_on_inert_with_no_focus_does_not_request_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.hover(Vec2::new(200.0, 200.0));
    assert!(
        !h.on_input(InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse
        })
        .repaint_requested,
        "press on inert surface, no focus → no repaint",
    );
    assert!(
        !h.release(PointerButton::Left).repaint_requested,
        "stray release (no capture) → no repaint",
    );
    assert!(
        !h.ui_mut().input_mut().take_action_flag(),
        "unrouted button events must not schedule a settling pass",
    );
}

/// A click outside any focusable widget clears focus under `FocusPolicy::ClearOnMiss`: a visual
/// change.
#[test]
fn press_on_inert_clears_focus_and_requests_repaint() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.ui_mut().set_focus(forged_focus());
    h.hover(Vec2::new(200.0, 200.0));
    let delta = h.on_input(InputEvent::PointerPressed {
        button: PointerButton::Left,
        kind: PointerKind::Mouse,
    });
    assert!(
        delta.repaint_requested,
        "press on inert with prior focus → focus clear → repaint",
    );
    assert_eq!(h.ui().focus(), None, "focus must be cleared");
}

/// A bare modifier press (`Key::Other`, no text) is nothing a focused widget acts on: it neither
/// wakes nor settles a frame; a typed key does both.
#[test]
fn a_bare_modifier_press_wakes_nothing_while_a_widget_is_focused() {
    use crate::primitives::input::keyboard::key::Key;

    let field = |ui: &mut Ui| {
        Block::new()
            .id(WidgetId::from_hash("field"))
            .focusable(true)
            .size(10.0)
            .show(ui);
    };
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(field);
    h.ui_mut().set_focus(WidgetId::from_hash("field"));
    h.frame(field);

    let modifier = h.key_down(Key::Other);
    assert!(!modifier.repaint_requested, "a bare modifier wakes nothing");
    assert!(
        !h.ui_mut().input_mut().take_action_flag(),
        "and settles nothing"
    );

    let typed = h.key_down(Key::Char('c'));
    assert!(
        typed.repaint_requested,
        "control: a typed key reaches the focus"
    );
    assert!(h.ui_mut().input_mut().take_action_flag(), "and settles");
}
