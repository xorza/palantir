use crate::cascade::PressTarget;
use crate::host::harness::Harness;
use crate::input::Input;
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::input::target_scroll_delta::TargetScrollDelta;
use crate::input::tests::{BUTTON_SURFACE, build_button, fixed_button};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::input_policy::InputPolicy;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::pointer_button_phase::PointerButtonPhase;
use crate::primitives::input::interaction::pointer_button_state::PointerButtonState;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use glam::{UVec2, Vec2};
use std::time::Duration;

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

/// Every disabled fold drops the interaction half, not only the last: a disabled widget must
/// not report `hovered` or `clicked`, which the hit index cannot produce. Geometry stays.
#[test]
fn folding_disabled_in_drops_the_interaction_half_at_every_fold() {
    let busy = Response {
        rect: Some(Rect::new(1.0, 2.0, 3.0, 4.0)),
        layout_rect: Some(Rect::new(5.0, 6.0, 7.0, 8.0)),
        pointer_local: Some(Vec2::new(9.0, 10.0)),
        pointer_over: true,
        focused: true,
        left: PointerButtonState::new(PointerButtonPhase::Up { click: Some(1) }, Drag::None),
        scroll: ScrollDelta {
            wheel: WheelDelta::pixels(Vec2::new(11.0, 12.0)),
            ..ScrollDelta::default()
        },
        ..Response::idle(WidgetId::from_hash("probe"))
    };

    let mut kept = busy;
    kept.merge_disabled(false);
    assert!(!kept.disabled);
    assert!(kept.hovered() && kept.left.clicked());

    let mut off = busy;
    off.merge_disabled(true);
    off.merge_disabled(false);
    assert!(off.disabled, "a later `false` cannot re-enable it");
    assert!(!off.hovered(), "the hover goes with it");
    assert!(!off.left.clicked(), "and the click");
    assert_eq!(off.left, PointerButtonState::default());
    assert_eq!(off.right, PointerButtonState::default());
    assert_eq!(off.middle, PointerButtonState::default());
    assert_eq!(off.scroll, ScrollDelta::default(), "and the wheel");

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
    broken("pointer.target_deltas", &|s| {
        s.pointer.target_deltas.push(TargetScrollDelta::new(id));
    });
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
    let mut h = Harness::mono(BUTTON_SURFACE);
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
    assert!(!r.left.clicked());
    assert!(!r.right.clicked());
    assert!(!r.focused);
    assert!(!r.left.drag.is_live());
    assert_eq!(r.left.click_count(), 0);
    assert_eq!(r.scroll.wheel.pixels, Vec2::ZERO);
    assert_eq!(r.scroll.wheel.lines, Vec2::ZERO);
    assert_eq!(r.scroll.zoom, ZoomFactor::ONE);
    assert_eq!(r.pointer_local, None);
}

/// With the pointer over a widget the frame is non-quiescent and the widget-local pointer is computed.
#[test]
fn non_quiescent_frame_computes_interaction() {
    let mut h = Harness::mono(BUTTON_SURFACE);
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

/// A drag from one block over two that overlap: `drop_target` is the upper one, disabled or not, the
/// lower where it lies alone, and none off all three, while no hover leaves the block that holds the
/// press. Where the upper one goes from under a still pointer, the frame that lays it out asks for
/// one more, which reads the lower. `is_drop_within` answers for the target and for the board that
/// holds it, and for no block beside it.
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
                ids.map(|id| h.ui().is_drop_within(id)),
                ids.map(|id| target == Some(id))
            );
            assert_eq!(h.ui().is_drop_within(board), target.is_some());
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
            response.left.drag.delta(),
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
            .clip_rect()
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

/// A warmup's scratch holds the window's one arranged frame while the pass fills it, and the
/// window's input takes it back: one left behind would hit-test the first frame against nothing.
#[test]
fn a_warmup_takes_the_arranged_frame_and_gives_it_back() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(build_focusable_leaf);
    let input = h.ui_mut().input_mut();
    let placed = input.arranged.cascade.endpoint(focusable_id());
    assert!(placed.is_some(), "the frame arranged the leaf");

    let scratch = input.warmup_scratch();
    assert_eq!(scratch.arranged.cascade.endpoint(focusable_id()), placed);
    assert_eq!(input.arranged.cascade.endpoint(focusable_id()), None);

    input.adopt_warmup(scratch);
    assert_eq!(input.arranged.cascade.endpoint(focusable_id()), placed);
}

/// A warmup reads the policies the app set before it, and those it sets hold after it.
#[test]
fn a_warmup_reads_and_keeps_the_policies() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let input = h.ui_mut().input_mut();
    assert_eq!(input.policies.focus, FocusPolicy::ClearOnMiss);
    assert_eq!(input.input_policy(), InputPolicy::OnDelta);
    input.set_focus_policy(FocusPolicy::PreserveOnMiss);
    input.set_input_policy(InputPolicy::Always);

    let mut scratch = input.warmup_scratch();
    assert_eq!(scratch.policies.focus, FocusPolicy::PreserveOnMiss);
    assert_eq!(scratch.input_policy(), InputPolicy::Always);

    scratch.set_focus_policy(FocusPolicy::ClearOnMiss);
    scratch.set_input_policy(InputPolicy::OnDelta);
    input.adopt_warmup(scratch);
    assert_eq!(input.policies.focus, FocusPolicy::ClearOnMiss);
    assert_eq!(input.input_policy(), InputPolicy::OnDelta);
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
/// transform, nothing over it, every button idle, no scroll; two ids' idle responses differ by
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
    assert_eq!(probed.left, PointerButtonState::IDLE);
    assert_eq!(probed.scroll, ScrollDelta::NONE);
    assert!(!probed.hovered() && !probed.focused && !probed.disabled);
}

/// A click a key made points nowhere, wherever the pointer rests: over a 100 × 20 widget at
/// (80, 10) it answers no fraction, where a release there answers (0.8, 0.5). Disabling drops the
/// mark with the click.
#[test]
fn a_click_by_key_has_no_press_point() {
    let rect = Rect::new(0.0, 0.0, 100.0, 20.0);
    let resting = Response {
        rect: Some(rect),
        layout_rect: Some(rect),
        pointer_local: Some(Vec2::new(80.0, 10.0)),
        pointer_over: true,
        ..Response::idle(WidgetId::from_hash("probe"))
    };
    let mut keyed = resting;
    keyed.activate();
    assert!(keyed.clicked() && keyed.by_key);
    assert_eq!(keyed.press_fraction(0.0), None);
    keyed.merge_disabled(true);
    assert!(!keyed.by_key);

    let mut released = Response {
        left: PointerButtonState::new(PointerButtonPhase::Up { click: Some(1) }, Drag::None),
        ..resting
    };
    assert_eq!(released.press_fraction(0.0), Some(Vec2::new(0.8, 0.5)));
    // A band of 20 takes 10 off each end: (30 - 10) / (100 - 20) and (10 - 10) / (40 - 20). One of
    // 100 leaves no travel on x.
    released.layout_rect = Some(Rect::new(0.0, 0.0, 100.0, 40.0));
    released.pointer_local = Some(Vec2::new(30.0, 10.0));
    assert_eq!(released.press_fraction(20.0), Some(Vec2::new(0.25, 0.0)));
    assert_eq!(released.press_fraction(100.0), Some(Vec2::ZERO));
    // The pointer's own click stands over a key's in one frame.
    released.activate();
    assert!(!released.by_key);
}
