//! The first frames: the warm-up pass, and what an empty `Ui` still does.

use crate::damage::Damage;
use crate::display::Display;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::preference::Preference;
use crate::renderer::frontend::Frontend;
use crate::renderer::render_plan::RenderPlan;
use crate::scene::plane::Plane;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::internals::Ui;
use crate::ui::tests::support::{self, SURFACE};
use crate::ui::ui_preferences::UiPreferences;
use crate::ui::window_settings::WindowSettings;
use crate::ui::window_settings::test_internals::Under;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, button::Button, panel::Panel};
use glam::{UVec2, Vec2};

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

/// Input ahead of the first frame waits for it: the warmup and that frame's record know where the
/// pointer is and hold no press, and the frame after gets it, on the button it was aimed at.
#[test]
fn input_ahead_of_the_first_frame_lands_in_the_one_after() {
    let id = WidgetId::from_hash("early");
    let at = Vec2::new(5.0, 5.0);
    let mut h = support::cold_ui();
    h.hover(at);
    h.press(at, PointerButton::Left);
    let mut seen = Vec::new();
    let mut record = |ui: &mut Ui| {
        let held = Button::new().id(id).size(40.0).show(ui).left.held();
        seen.push((ui.peek_pointer_pos(), held));
    };
    h.step(&mut record);
    h.step(&mut record);
    assert_eq!(
        seen,
        [(Some(at), false), (Some(at), false), (Some(at), true)]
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

/// Settings the app says at every record show from the first frame, the warmup's included, and no
/// frame owes another for them.
#[test]
fn settings_said_at_every_record_show_from_the_first_frame() {
    let zoom = UserScale::new(1.5).unwrap();
    let other = match ColorScheme::FALLBACK {
        ColorScheme::Dark => ColorScheme::Light,
        ColorScheme::Light => ColorScheme::Dark,
    };
    let stock = WindowSettings::default;
    for (label, settings, want) in [
        ("nothing", stock(), (UserScale::ONE, ColorScheme::FALLBACK)),
        (
            "a scale",
            WindowSettings {
                user_scale: zoom,
                ..stock()
            },
            (zoom, ColorScheme::FALLBACK),
        ),
        (
            "a scheme",
            WindowSettings {
                preferences: UiPreferences {
                    scheme: Preference::Fixed(other),
                    ..UiPreferences::default()
                },
                ..stock()
            },
            (UserScale::ONE, other),
        ),
    ] {
        let mut h = support::cold_ui();
        let mut seen = Vec::new();
        let mut app = Under {
            settings,
            record: |ui: &mut Ui| seen.push((ui.display().user_scale, ui.color_scheme())),
        };
        for frame in 1..=2 {
            let report = h.frame_app(&mut app);
            assert!(!report.repaint_requested, "{label}: frame {frame}");
        }
        assert_eq!(seen, [want; 3], "{label}: the warmup and two frames");
    }
}

/// Input that came before the first frame keeps its physical place under the scale that frame
/// says: a pointer at (30, 15) at a scale of one is at (20, 10) at 1.5.
#[test]
fn a_scale_said_in_the_first_frame_restates_the_pointer() {
    let mut h = support::cold_ui();
    h.hover(Vec2::new(30.0, 15.0));
    let mut seen = Vec::new();
    h.frame_app(&mut Under {
        settings: WindowSettings {
            user_scale: UserScale::new(1.5).unwrap(),
            ..WindowSettings::default()
        },
        record: |ui: &mut Ui| seen.push(ui.pointer_pos()),
    });
    assert_eq!(seen.last(), Some(&Some(Vec2::new(20.0, 10.0))));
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
            seen.push(ui.focused());
            Block::new().id(target).focusable(true).size(10.0).show(ui);
        });
        assert_eq!(records, 2, "warmup + real");
        assert_eq!(seen, [request, request], "{before:?} → {request:?}");
        assert_eq!(h.ui().focused(), request, "{before:?} → {request:?}");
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
