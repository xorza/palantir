//! `InputDelta::repaint_requested` gating: pointer moves over inert surfaces leave it false.

use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::input::tests::forged_focus;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;

fn build_hover_target(ui: &mut Ui<Infallible>) {
    Panel::hstack()
        .id(WidgetId::from_hash("hot"))
        .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
        .sense(Sense::HOVER)
        .show(ui, |_| {});
}

fn build_two_hover_targets(ui: &mut Ui<Infallible>) {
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
    let build = |ui: &mut Ui<Infallible>| {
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

/// A modifier wakes a frame only where the record reads the modifiers; a focus alone does not.
#[test]
fn modifiers_wake_only_a_reader() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(build_hover_target);
    h.ui_mut().set_focus(forged_focus());
    let shift = InputEvent::ModifiersChanged(Modifiers::SHIFT);
    assert!(!h.on_input(shift).repaint_requested);

    h.frame(|ui| {
        build_hover_target(ui);
        let _ = ui.modifiers();
    });
    assert!(!h.on_input(shift).repaint_requested, "no change");
    let none = InputEvent::ModifiersChanged(Modifiers::NONE);
    assert!(h.on_input(none).repaint_requested);
}

/// A key wakes a frame only where something takes it: the focused button its Enter and no letter,
/// the focused field a letter and no bare modifier, a row its own chord, and nothing where the
/// focus is on a widget that takes no key.
#[test]
fn a_key_wakes_only_what_takes_it() {
    let (button, field, plain) = (
        WidgetId::from_hash("button"),
        WidgetId::from_hash("field"),
        WidgetId::from_hash("plain"),
    );
    let scene = |ui: &mut Ui<()>| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Button::new().id(button).focusable(true).show(ui);
            TextEdit::new("").id(field).show(ui);
            Block::new().id(plain).focusable(true).size(10.0).show(ui);
        });
        ui.on_shortcut(Key::Escape, |_| ());
    };
    let letter = Key::Char('c');
    for (focus, takes) in [
        (None, &[Key::Escape][..]),
        (Some(plain), &[Key::Escape]),
        (Some(button), &[Key::Escape, Key::Enter]),
        (Some(field), &[Key::Escape, Key::Enter, letter]),
    ] {
        for key in [Key::Escape, Key::Enter, letter, Key::Other] {
            let mut h = Harness::acting(UVec2::new(400, 400));
            h.frame(scene);
            if let Some(id) = focus {
                h.ui_mut().set_focus(id);
            }
            h.frame(scene);
            assert_eq!(
                h.key_down(key).repaint_requested,
                takes.contains(&key),
                "{key:?} with {focus:?} focused"
            );
        }
    }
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
    assert_eq!(h.ui().focused(), None, "focus must be cleared");
}
