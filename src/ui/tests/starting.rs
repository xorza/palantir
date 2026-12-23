//! The first frames: the warm-up pass, and what an empty `Ui` still does.

use crate::damage::Damage;
use crate::display::Display;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::preference::Preference;
use crate::renderer::frontend::Frontend;
use crate::renderer::render_plan::RenderPlan;
use crate::scene::plane::Plane;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::Ui;
use crate::ui::tests::support::{self, SURFACE};
use crate::ui::ui_preferences::UiPreferences;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, button::Button, panel::Panel};
use glam::{UVec2, Vec2};
use std::cell::RefCell;

#[test]
fn empty_ui_drives_a_frame_safely() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|_| {});

    // Empty first frame has damage `None`; force `Full`.
    let mut frontend = Frontend::for_test();
    frontend.build_alone(
        h.frames().ui().frame_scene(),
        RenderPlan {
            clear: h.ui().theme().window_bg,
            damage: Damage::Full,
        },
    );
    let buffer = frontend.buffer();
    assert!(buffer.quads.is_empty());
    assert!(buffer.texts.is_empty());
    assert!(buffer.runs.is_empty());

    assert_eq!(h.ui().forest.trees[Plane::MAIN].records.len(), 1);
    assert!(h.frames().damage().prev().is_empty());
    assert!(h.frames().damage().counters().dirty().is_empty());
    assert!(h.damage_region().is_empty());
    assert_eq!(Damage::new(h.collapsed_damage()), None);
}

#[test]
fn empty_then_populated_frame() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    h.frame(|_| {});
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |_| {});
    });
    assert_eq!(h.ui().forest.trees[Plane::MAIN].records.len(), 2);
    // The rowless user Panel gets no prev entry; the viewport root tracks it as a child marker.
    assert_eq!(h.frames().damage().prev().len(), 1);
}

#[test]
fn display_logical_rect_scales() {
    let d = Display::from_physical(UVec2::new(800, 600), 2.0);
    assert_eq!(d.logical_rect(), Rect::new(0.0, 0.0, 400.0, 300.0));

    let zoomed = Display {
        user_scale: UserScale::new(2.0).unwrap(),
        ..d
    };
    assert_eq!(zoomed.logical_rect(), Rect::new(0.0, 0.0, 200.0, 150.0));
}

#[test]
fn cold_start_runs_record_closure_twice_on_first_frame() {
    let mut h = support::cold_ui();
    let mut calls = 0_u32;
    h.frame(|_| calls += 1);
    assert_eq!(calls, 2, "first frame: warmup pass + real pass");

    let snapshot = calls;
    h.frame(|_| calls += 1);
    assert_eq!(
        calls - snapshot,
        1,
        "second frame: single record pass (no warmup, no action)",
    );
}

/// Warmup sees an empty `Input`; a pre-frame `PointerMoved` appears only in the real pass.
#[test]
fn cold_start_blacks_out_input_during_warmup_pass() {
    let mut h = support::cold_ui();
    h.hover(Vec2::new(40.0, 40.0));

    let observed: RefCell<Vec<Option<Vec2>>> = RefCell::default();
    h.frame(|ui| {
        observed.borrow_mut().push(ui.input.pointer_pos());
    });
    let observed = observed.into_inner();
    assert_eq!(observed.len(), 2, "warmup + real");
    assert_eq!(
        observed[0], None,
        "warmup pass must see Input::new() — no pointer",
    );
    assert_eq!(
        observed[1],
        Some(Vec2::new(40.0, 40.0)),
        "real pass must see the held pointer_pos that arrived pre-frame",
    );
}

/// Pointer over a widget at window open: `hovered` is set on frame 1.
#[test]
fn cold_start_routes_held_pointer_against_warmup_cascade() {
    let mut h = support::cold_ui();
    h.hover(Vec2::new(20.0, 10.0));
    assert_eq!(
        h.ui().input.hovered(),
        None,
        "pre-frame: no cascade, no hit"
    );

    let button_id = WidgetId::from_hash("btn");
    h.frame(|ui| {
        Button::new()
            .id(button_id)
            .label("hi")
            .size((60.0, 30.0))
            .show(ui);
    });

    assert_eq!(
        h.ui().input.hovered(),
        Some(button_id),
        "warmup builds cascade; refresh_pointer_targets routes held \
         pointer onto the button before the real record pass",
    );
}

#[test]
fn cold_start_first_frame_damage_is_full() {
    let mut h = support::cold_ui();
    let report = h.frame_recorded(|ui| {
        Block::new()
            .auto_id()
            .size(50.0)
            .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
            .show(ui);
    });
    assert!(
        matches!(
            report.plan,
            Some(RenderPlan {
                damage: Damage::Full,
                ..
            })
        ),
        "first frame: prev snapshot empty, every painting node is new ⇒ Full",
    );
}

/// Requests during the blackout pass must not bias the real pass's `double_layout` gate.
#[test]
fn cold_start_warmup_relayout_does_not_trigger_pass_b() {
    let mut h = support::cold_ui();
    let mut calls = 0_u32;
    h.frame(|ui| {
        calls += 1;
        if calls == 1 {
            // Fires once in warmup; without the reset in `frame` it leaks into the real pass.
            ui.request_relayout();
        }
    });
    assert_eq!(
        calls, 2,
        "warmup pass + real pass; warmup's relayout request must be discarded",
    );
}

/// A setting the app writes in every frame, its first in the warmup, holds from the second frame,
/// so the first owes one and the third, which writes the held value, none. A frame that writes
/// nothing owes nothing.
#[test]
fn a_setting_written_in_the_warmup_owes_a_frame() {
    let zoom = UserScale::new(1.5).unwrap();
    let other = match ColorScheme::FALLBACK {
        ColorScheme::Dark => ColorScheme::Light,
        ColorScheme::Light => ColorScheme::Dark,
    };
    let shown = |h: &Harness| (h.ui().display().user_scale, h.ui().color_scheme());
    let (one, first) = (UserScale::default(), ColorScheme::FALLBACK);
    let set_zoom = |ui: &mut Ui| ui.set_user_scale(zoom);
    let set_other = |ui: &mut Ui| {
        ui.set_preferences(UiPreferences {
            scheme: Preference::Fixed(other),
            ..UiPreferences::default()
        });
    };
    let nothing: &dyn Fn(&mut Ui) = &|_| {};
    for (label, write, owed, want) in [
        ("nothing", nothing, false, (one, first)),
        ("a scale", &set_zoom, true, (zoom, first)),
        ("a scheme", &set_other, true, (one, other)),
    ] {
        let mut h = support::cold_ui();
        support::set_still_themes(&mut h);
        let report = h.frame(write);
        assert_eq!(report.repaint_requested, owed, "{label}: frame 1");
        assert_eq!(shown(&h), (one, first), "{label}: frame 1");
        h.frame(write);
        assert_eq!(shown(&h), want, "{label}: frame 2");
        let report = h.frame(write);
        assert!(!report.repaint_requested, "{label}: frame 3");
        assert_eq!(shown(&h), want, "{label}: frame 3");
    }
}

/// Warm `Harness` constructors fake `prev_stamp`, giving single-record semantics.
#[test]
fn warm_constructors_skip_the_warmup_pass() {
    let mut h = Harness::mono(SURFACE);
    let mut calls = 0_u32;
    h.frame(|_| calls += 1);
    assert_eq!(
        calls, 1,
        "the warm constructors seed prev_stamp; frame 1 is single-pass",
    );
}

/// Focus requests made during warmup outlive it.
#[test]
fn warmup_keeps_focus_requests() {
    let target = WidgetId::from_hash("warmup-focus");
    let cases = [(None, Some(target)), (Some(target), None)];
    for (before, request) in cases {
        let mut h = support::cold_ui();
        if let Some(id) = before {
            h.ui_mut().set_focus(id);
        }
        let mut records = 0_u32;
        let mut seen = Vec::new();
        h.frame(|ui| {
            if records == 0 {
                match request {
                    Some(id) => ui.set_focus(id),
                    None => ui.clear_focus(),
                }
            }
            records += 1;
            seen.push(ui.focus());
            Block::new().id(target).focusable(true).size(10.0).show(ui);
        });
        assert_eq!(records, 2, "warmup + real");
        assert_eq!(seen, [request, request], "{before:?} → {request:?}");
        assert_eq!(h.ui().focus(), request, "{before:?} → {request:?}");
    }
}

/// A scope withdrawn during warmup is gone for the visible pass.
#[test]
fn warmup_keeps_scope_releases() {
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::layout::sizing::Sizing;

    let root = WidgetId::from_hash("warmup-root");
    let inner = WidgetId::from_hash("warmup-inner");
    let editor = WidgetId::from_hash("warmup-editor");
    let mut h = support::cold_ui();
    h.ui_mut().set_focus(editor);
    h.key(Key::Escape);

    let mut records = 0_u32;
    // Whether the root reads the Escape, per pass after warmup.
    let passes = h.frame_passes(|ui| {
        let at_root = Panel::vstack()
            .id(root)
            .input_scope(KeyFilter::ALL)
            .size((Sizing::fixed(60.0), Sizing::fixed(60.0)))
            .show(ui, |ui| {
                let at_root = ui.shortcut_pressed(Key::Escape);
                Panel::vstack()
                    .id(inner)
                    .input_scope(KeyFilter::ALL)
                    .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
                    .show(ui, |ui| {
                        Block::new().id(editor).size(10.0).show(ui);
                        if records == 0 {
                            ui.withdraw_input_scope(inner);
                        }
                    });
                at_root
            })
            .inner;
        records += 1;
        at_root
    });
    assert!(*passes.a(), "the withdrawn scope cannot hold the grant");
}
