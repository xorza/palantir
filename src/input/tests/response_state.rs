use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::cascade::PressTarget;
use crate::host::harness::Harness;
use crate::input::Input;
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::input::tests::{BUTTON_SURFACE, build_button, fixed_button};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::press_edge::PressEdge;
use crate::primitives::input::interaction::press_state::PressState;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;

fn focusable_id() -> WidgetId {
    WidgetId::from_hash("focusable")
}

fn build_focusable_leaf(ui: &mut Ui) {
    Block::new()
        .id(WidgetId::from_hash("focusable"))
        .focusable(true)
        .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
        .show(ui);
}

#[test]
fn focused_reflects_focused_id_synchronously() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(build_focusable_leaf);
    assert!(!h.ui().response_for(focusable_id()).focused);

    h.ui_mut().set_focus(focusable_id());
    assert!(
        h.ui().response_for(focusable_id()).focused,
        "focused must be true the same frame as set_focus",
    );

    h.ui_mut().clear_focus();
    assert!(!h.ui().response_for(focusable_id()).focused);
}

#[test]
fn disabled_reflects_cascaded_ancestor_flag() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("parent"))
            .disabled(true)
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("child"))
                    .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                    .show(ui);
            });
    };
    h.prime(2, build);

    let parent_state = h.ui().response_for(WidgetId::from_hash("parent"));
    let child_state = h.ui().response_for(WidgetId::from_hash("child"));
    assert!(parent_state.disabled);
    assert!(
        child_state.disabled,
        "child inherits cascaded disabled from parent (no self flag)",
    );
}

/// A disabled widget reports no press and no hover, which the hit index cannot produce. Geometry
/// stays.
#[test]
fn a_disabled_response_drops_the_interaction_half() {
    let busy = Response {
        rect: Some(Rect::new(1.0, 2.0, 3.0, 4.0)),
        layout_rect: Some(Rect::new(5.0, 6.0, 7.0, 8.0)),
        pointer_local: Some(Vec2::new(9.0, 10.0)),
        pointer_over: true,
        focused: true,
        left: PressState::Held,
        press: PressEdge::Held,
        ..Response::idle(WidgetId::from_hash("probe"))
    };

    let mut kept = busy;
    kept.settle_disabled(false);
    assert!(!kept.disabled);
    assert!(kept.hovered());
    assert_eq!((kept.left, kept.press), (PressState::Held, PressEdge::Held));

    let mut off = busy;
    off.settle_disabled(true);
    assert!(off.disabled);
    assert!(!off.hovered(), "the hover goes with it");
    assert_eq!(
        (off.left, off.press),
        (PressState::None, PressEdge::Idle),
        "and the press"
    );

    assert_eq!(off.rect, busy.rect);
    assert_eq!(off.layout_rect, busy.layout_rect);
    assert_eq!(off.pointer_local, busy.pointer_local);
    assert!(off.focused);
    assert!(
        off.pointer_over,
        "the observation is geometry too — a tooltip explaining the \
         disable needs it",
    );
}

#[test]
fn disabled_false_when_chain_clean() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("parent"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("child"))
                    .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                    .show(ui);
            });
    };
    h.prime(2, build);
    assert!(!h.ui().response_for(WidgetId::from_hash("child")).disabled);
}

/// A departed pointer clears every routed target, so `snapshot_frame_quiescent` can test one field.
#[test]
fn a_departed_pointer_clears_every_routed_target() {
    let id = WidgetId::from_hash("w");
    let mut s = Input::new();
    s.pointer.targets.hover = Some(id);
    s.pointer.targets.scroll = ScrollTargets::both(id);
    s.pointer.targets.pinch = Some(id);

    s.refresh_pointer_targets();
    assert_eq!(
        (
            s.pointer.targets.hover,
            s.pointer.targets.scroll,
            s.pointer.targets.pinch
        ),
        (None, ScrollTargets::default(), None),
        "a pointer that left takes every routed target with it",
    );
}

/// The quiescence predicate gating `response_for`'s fast path: every pointer or capture signal
/// flips it false, `focused` deliberately does not. Routed targets cannot be tested alone, since
/// a departed pointer clears them.
#[test]
fn frame_quiescent_predicate() {
    let quiescent = |mutate: &dyn Fn(&mut Input)| {
        let mut s = Input::new();
        mutate(&mut s);
        s.snapshot_frame_quiescent();
        s.frame_quiescent
    };
    assert!(
        quiescent(&|_| {}),
        "a fresh input state (no pointer, no captures) is quiescent",
    );

    let id = WidgetId::from_hash("w");
    let broken = |label: &str, mutate: &dyn Fn(&mut Input)| {
        assert!(!quiescent(mutate), "{label} must break quiescence");
    };
    broken("pointer.pos", &|s| s.pointer.pos = Some(Vec2::ZERO));
    broken("struck", &|s| s.struck.push(id));
    let press = |s: &mut Input, button: PointerButton| {
        s.pointer.capture_mut(button).begin_press(
            PressTarget {
                id,
                sense: Sense::CLICK,
            },
            Vec2::ZERO,
            PointerKind::Mouse,
            Duration::ZERO,
            DOUBLE_CLICK_INTERVAL,
        );
    };
    broken("capture.press", &|s| press(s, PointerButton::Left));
    broken("capture.release (click)", &|s| {
        press(s, PointerButton::Right);
        s.pointer
            .capture_mut(PointerButton::Right)
            .release_on(|| Some(id));
    });
    broken("capture.release (miss)", &|s| {
        press(s, PointerButton::Middle);
        s.pointer
            .capture_mut(PointerButton::Middle)
            .release_on(|| None);
    });

    assert!(
        quiescent(&|s| s.set_focus(id)),
        "focus alone must NOT break quiescence (read live on the fast path)",
    );
}

/// On a quiescent frame `response_for` keeps the rect and defaults the interaction fields.
#[test]
fn quiescent_frame_keeps_geometry_defaults_interaction() {
    let mut h = Harness::acting(BUTTON_SURFACE);
    let id = WidgetId::from_hash("btn");
    h.frame(build_button(id));

    let r = h.ui().response_for(id);
    let placed = Rect::new(0.0, 0.0, 100.0, 40.0);
    assert_eq!(
        r.rect,
        Some(placed),
        "the quiescent fast path keeps geometry"
    );
    assert_eq!(r.layout_rect, Some(placed));

    assert!(!r.hovered());
    assert!(!r.is_pressed());
    assert!(!r.focused);
    assert_eq!((r.left, r.press), (PressState::None, PressEdge::Idle));
    assert_eq!(r.pointer_local, None);
}

/// With the pointer over a widget the frame is non-quiescent and the widget-local pointer is computed.
#[test]
fn non_quiescent_frame_computes_interaction() {
    let mut h = Harness::acting(BUTTON_SURFACE);
    let id = WidgetId::from_hash("btn");
    h.frame(build_button(id));

    let pointer = Vec2::new(50.0, 20.0);
    h.hover(pointer);
    h.frame(build_button(id));

    let r = h.ui().response_for(id);
    let layout_rect = r.layout_rect.expect("arranged layout rect present");
    assert!(
        r.hovered(),
        "pointer resting inside the button rect hovers it"
    );
    assert_eq!(
        r.pointer_local,
        Some(pointer - layout_rect.min),
        "pointer_local is the cursor offset from layout_rect.min",
    );
}

/// While a press of any button belongs to one widget, the pointer hovers no other: `hovered`
/// and `Ui::is_hover_within` read one capture-aware target, and the release gives the hover back.
#[test]
fn a_held_press_of_any_button_keeps_the_hover_off_other_widgets() {
    let (a, b) = (WidgetId::from_hash("a"), WidgetId::from_hash("b"));
    let two = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(a).show(ui);
            fixed_button(b).show(ui);
        });
    };
    let (on_a, on_b) = (Vec2::new(50.0, 20.0), Vec2::new(150.0, 20.0));
    for button in PointerButton::ALL {
        let mut h = Harness::mono(BUTTON_SURFACE);
        h.frame(two);
        h.press(on_a, button);
        h.hover(on_b);
        h.frame(two);
        assert!(
            !h.ui().response_for(b).hovered(),
            "{button:?}: A holds the press"
        );
        assert!(
            !h.ui().is_hover_within(b),
            "{button:?}: the subtree read agrees"
        );
        h.release(button);
        h.frame(two);
        assert!(
            h.ui().response_for(b).hovered(),
            "{button:?}: the release gives the hover back"
        );
        assert!(
            h.ui().is_hover_within(b),
            "{button:?}: and to the subtree read"
        );
    }
}

/// A drag from one block over two that overlap: `drop_target` is the upper one, disabled or not,
/// the lower where it lies alone, and none off all three, while no hover leaves the block that
/// holds the press. Where the upper one goes from under a still pointer, the frame that lays it out
/// asks for one more, which reads the lower. The target is within itself and the board that holds
/// it, and within no block beside it.
#[test]
fn a_drag_reads_what_lies_under_the_pointer() {
    let ids = ["source", "lower", "upper"].map(WidgetId::from_hash);
    let board = WidgetId::from_hash("board");
    let [source, lower, upper] = ids;
    let scene = |ui: &mut Ui, upper_x: f32, disabled: bool| {
        Panel::canvas()
            .id(board)
            .size((400.0, 40.0))
            .show(ui, |ui| {
                for (id, x) in [(source, 0.0), (lower, 100.0), (upper, upper_x)] {
                    Block::new()
                        .id(id)
                        .at((x, 0.0))
                        .size((60.0, 40.0))
                        .sense(Sense::DRAG)
                        .disabled(disabled && id == upper)
                        .show(ui);
                }
            });
        ui.drop_target()
    };
    let drops_in = |h: &Harness, ancestor| {
        let target = h.ui().drop_target();
        target.is_some_and(|target| h.ui().is_within(target, ancestor))
    };
    let hovered = |h: &Harness| ids.map(|id| h.ui().response_for(id).pointer_over);
    let on_both = Vec2::new(150.0, 20.0);
    let mut h = Harness::mono(UVec2::new(400, 100));
    for disabled in [false, true] {
        let read = |h: &mut Harness| h.frame_value(|ui| scene(ui, 130.0, disabled));
        assert_eq!(read(&mut h), None);
        h.hover(on_both);
        assert_eq!(read(&mut h), Some(upper));
        assert_eq!(hovered(&h), [false, false, true]);
        h.press(Vec2::new(20.0, 20.0), PointerButton::Left);
        assert_eq!(read(&mut h), Some(source));
        for (at, target) in [
            (Vec2::new(110.0, 20.0), Some(lower)),
            (on_both, Some(upper)),
            (Vec2::new(300.0, 20.0), None),
        ] {
            h.hover(at);
            assert_eq!(read(&mut h), target, "{at}, disabled {disabled}");
            assert_eq!(hovered(&h), [false; 3], "the source holds the press");
            assert_eq!(
                ids.map(|id| drops_in(&h, id)),
                ids.map(|id| target == Some(id))
            );
            assert_eq!(drops_in(&h, board), target.is_some());
        }
        h.release(PointerButton::Left);
        h.pointer_left();
    }

    h.press(Vec2::new(20.0, 20.0), PointerButton::Left);
    h.hover(on_both);
    h.frame(|ui| {
        scene(ui, 130.0, false);
    });
    let mut step = |upper_x: f32| {
        let mut target = None;
        let report = h.step(|ui| target = scene(ui, upper_x, false));
        (target, report.repaint_requested)
    };
    assert_eq!(step(130.0), (Some(upper), false));
    assert_eq!(step(200.0), (Some(upper), true));
    assert_eq!(step(200.0), (Some(lower), false));
}

/// A press on a widget over its own hover-only child hovers the widget that holds it: the child
/// covered nothing. Another widget under the pointer still hovers nothing, and two widgets that
/// hold a press each hover neither.
#[test]
fn a_press_over_its_own_hover_child_keeps_the_hover() {
    let (row, label, beside) = (
        WidgetId::from_hash("row"),
        WidgetId::from_hash("label"),
        WidgetId::from_hash("beside"),
    );
    let block = |id: WidgetId, sense: Sense| Block::new().id(id).size((50.0, 40.0)).sense(sense);
    let build = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::hstack()
                .id(row)
                .size((100.0, 40.0))
                .sense(Sense::CLICK)
                .show(ui, |ui| {
                    block(label, Sense::HOVER).show(ui);
                });
            block(beside, Sense::CLICK).show(ui);
        });
    };
    let hovered = |h: &Harness| {
        let ids = [row, label, beside];
        let responses = ids.map(|id| h.ui().response_for(id).hovered());
        assert_eq!(h.ui().is_hover_within(row), responses[0] || responses[1]);
        responses
    };
    let (on_label, on_beside) = (Vec2::new(20.0, 20.0), Vec2::new(120.0, 20.0));
    let mut h = Harness::mono(BUTTON_SURFACE);
    h.frame(build);
    h.hover(on_label);
    h.frame(build);
    assert_eq!(hovered(&h), [false, true, false]);
    h.press(on_label, PointerButton::Left);
    h.frame(build);
    assert_eq!(hovered(&h), [true, false, false], "the press holds the row");
    h.hover(on_beside);
    h.frame(build);
    assert_eq!(hovered(&h), [false; 3], "off the row that holds it");
    h.press(on_beside, PointerButton::Right);
    h.frame(build);
    assert_eq!(hovered(&h), [false; 3], "two widgets hold one each");
    h.release(PointerButton::Left);
    h.frame(build);
    assert_eq!(hovered(&h), [false, false, true]);
}

#[test]
fn pointer_and_drag_vectors_are_scale_invariant() {
    let id = WidgetId::from_hash("scaled-button");
    let local_pointer = Vec2::new(25.0, 10.0);
    let local_delta = Vec2::new(12.0, -8.0);

    for scale in [0.5, 1.0, 2.0] {
        let mut h = Harness::mono(UVec2::new(300, 200));
        let build = |ui: &mut Ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("scaled-parent"))
                .transform(TranslateScale::from_scale(scale))
                .size((Sizing::fixed(120.0), Sizing::fixed(60.0)))
                .show(ui, |ui| {
                    let drags = Sense::CLICK | Sense::DRAG;
                    fixed_button(id).sense(drags).show(ui);
                });
        };
        h.frame(build);

        let arranged = h.ui().response_for(id);
        let layout = arranged.layout_rect.expect("button arranged");
        let press = arranged.transform.apply_point(layout.min + local_pointer);
        let pointer = arranged
            .transform
            .apply_point(layout.min + local_pointer + local_delta);
        h.press(press, PointerButton::Left);
        h.hover(pointer);
        h.frame(build);

        let response = h.ui().response_for(id);
        assert_eq!(
            response.pointer_local,
            Some(local_pointer + local_delta),
            "pointer position at {scale}×",
        );
        assert_eq!(
            response.left.travel(),
            Some(local_delta),
            "drag vector at {scale}×",
        );
    }
}

#[test]
fn pointer_local_uses_unclipped_widget_origin() {
    let mut h = Harness::mono(BUTTON_SURFACE);
    let id = WidgetId::from_hash("clipped-child");
    let build = |ui: &mut Ui| {
        Panel::canvas()
            .id(WidgetId::from_hash("clipper"))
            .clip(ClipMode::Rect)
            .size((Sizing::fixed(50.0), Sizing::fixed(40.0)))
            .show(ui, |ui| {
                Block::new()
                    .id(id)
                    .at(Vec2::new(-20.0, 0.0))
                    .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                    .show(ui);
            });
    };
    h.frame(build);

    let arranged = h.ui().response_for(id);
    let visible = arranged.rect.expect("child visible through clip");
    let layout = arranged.layout_rect.expect("child arranged");
    let surface_origin = arranged.transform.apply_point(layout.min);
    assert_ne!(
        visible.min, surface_origin,
        "the clip must trim the widget's leading edge",
    );

    let pointer = visible.min + Vec2::new(10.0, 10.0);
    h.hover(pointer);
    h.frame(build);
    let response = h.ui().response_for(id);
    assert_eq!(
        response.pointer_local,
        Some(response.transform.inverse_vector(pointer - surface_origin)),
    );
}

/// The quiescent and non-quiescent paths must agree on every field they both own; toggles only `frame_quiescent`.
#[test]
fn quiescent_and_full_paths_agree_on_geometry() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(build_focusable_leaf);

    // Drives the window's `Input` against its frozen cascade, flipping only the quiescent bit.
    let s = h.ui_mut().input_mut();
    s.set_focus(focusable_id());

    // A position no pass resolved it at, so the endpoint comes from the index.
    s.frame_quiescent = true;
    let quiet = s.response(focusable_id(), usize::MAX);
    s.frame_quiescent = false;
    let full = s.response(focusable_id(), usize::MAX);

    assert_eq!(quiet.rect, full.rect);
    assert_eq!(quiet.layout_rect, full.layout_rect);
    assert_eq!(quiet.transform, full.transform);
    assert_eq!(quiet.disabled, full.disabled);
    assert_eq!(quiet.focused, full.focused);
    assert_eq!(
        quiet.rect,
        Some(Rect::new(0.0, 0.0, 50.0, 50.0)),
        "the fixed 50 × 50 root arranges at the origin, or the comparison \
         is vacuous",
    );
    assert!(quiet.focused, "focus must survive the quiescent path");
}

/// A widget probed before it ever records is `Response::idle` of its id: no rect, identity
/// transform, nothing over it, no button held; two ids' idle responses differ by
/// the id alone.
#[test]
fn an_unrecorded_widget_probes_as_its_idle_response() {
    let h = Harness::mono(BUTTON_SURFACE);
    let id = WidgetId::from_hash("never-recorded");
    let probed = h.ui().response_for(id);
    assert_eq!(probed, Response::idle(id));
    assert_eq!(
        Response {
            id,
            ..Response::idle(WidgetId::from_hash("other"))
        },
        probed
    );
    assert_eq!(probed.rect, None);
    assert_eq!(probed.transform, TranslateScale::IDENTITY);
    assert_eq!(
        (probed.left, probed.press),
        (PressState::None, PressEdge::Idle)
    );
    assert!(!probed.hovered() && !probed.focused && !probed.disabled);
}

/// What the press effect of a 100 x 40 button follows: a press at (80, 10) lands there, goes on,
/// and ends at the center, and a key that acts on the focused button gives an end alone. The widget
/// beside it follows none, and a disabled one none of its own.
#[test]
fn the_press_effect_follows_the_press_and_the_key() {
    let (id, beside) = (WidgetId::from_hash("btn"), WidgetId::from_hash("beside"));
    let mut h = Harness::mono(UVec2::new(220, 80));
    let edges = |h: &mut Harness, disabled: bool| {
        h.frame_value(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                fixed_button(id).disabled(disabled).focusable(true).show(ui);
                fixed_button(beside).show(ui);
            });
            [id, beside].map(|id| ui.response_for(id).press)
        })
    };
    let center = Vec2::new(50.0, 20.0);
    let follows = |h: &mut Harness, disabled: bool, want: PressEdge, label: &str| {
        assert_eq!(edges(h, disabled), [want, PressEdge::Idle], "{label}");
    };
    follows(&mut h, false, PressEdge::Idle, "at rest");
    let point = Vec2::new(80.0, 10.0);
    h.press(point, PointerButton::Left);
    follows(&mut h, false, PressEdge::Pressed { point }, "the press");
    follows(&mut h, false, PressEdge::Held, "held");
    h.release(PointerButton::Left);
    follows(&mut h, false, PressEdge::Released { center }, "the release");
    follows(&mut h, false, PressEdge::Idle, "after it");
    h.key(Key::Enter);
    follows(&mut h, false, PressEdge::Released { center }, "the key");
    follows(&mut h, false, PressEdge::Idle, "after it");
    follows(&mut h, true, PressEdge::Idle, "disabled");
    h.press(point, PointerButton::Left);
    follows(&mut h, true, PressEdge::Idle, "a press on it disabled");
}
