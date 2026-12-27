//! `Ui::animate` end to end: the repaint it requests and the rows it drops.

use std::cell;
use std::rc::Rc;
use std::time::Duration;

use glam::UVec2;

use crate::animation::animated::Animated;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::easing::Easing;
use crate::animation::motion_role::MotionRole;
use crate::animation::tests::support::{self, AnimationUi, SLOT};
use crate::host::harness::Harness;
use crate::internals::recorded_app;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::preference::Preference;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::selection::Selection;
use crate::ui::internals::Ui;
use crate::ui::ui_preferences::UiPreferences;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::block::Block;

/// First-touch settled: no repaint; in-flight retarget: repaint; repeated frames settle and stop requesting.
#[test]
fn animate_drives_repaint_until_settle() {
    let AnimationUi { mut h, id } = support::setup_animation_ui("anim-test");

    let repaint = h
        .frame(|ui| {
            let _ = ui.animate(
                AnimationRequest::new(id, SLOT, 0.0_f32),
                AnimationSpec::FAST,
            );
            Block::new().id(id).show(ui);
        })
        .repaint_requested;
    assert!(
        !repaint,
        "first-touch settled animation must not request repaint",
    );

    let repaint = h
        .set_time(Duration::from_millis(16))
        .frame(|ui| {
            let _ = ui.animate(
                AnimationRequest::new(id, SLOT, 1.0_f32),
                AnimationSpec::FAST,
            );
            Block::new().id(id).show(ui);
        })
        .repaint_requested;
    assert!(repaint, "in-flight animation must request repaint");

    // FAST is 120 ms; frame `n` after the retarget has spent n × 16 ms: 112 at 7, 128 at 8.
    let frames = h.settled(&mut recorded_app(|ui: &mut Ui| {
        let _ = ui.animate(
            AnimationRequest::new(id, SLOT, 1.0_f32),
            AnimationSpec::FAST,
        );
        Block::new().id(id).show(ui);
    }));
    assert_eq!(frames, 8, "the 8th 16 ms frame passes 120 ms");
}

/// An instant spec, [`AnimationSpec::SNAP`] or a duration of zero, gives its target at rest, asks
/// for no repaint and keeps no row: none on a first touch, and the row of a motion in flight goes,
/// so the next real spec starts fresh on its target.
#[test]
fn an_instant_spec_lands_on_its_target_and_keeps_no_row() {
    for instant in [
        AnimationSpec::SNAP,
        AnimationSpec::duration(Duration::ZERO, Easing::Linear),
    ] {
        let AnimationUi { mut h, id } = support::setup_animation_ui("instant");
        let mut step = |ms: u64, target: f32, spec: AnimationSpec| {
            let mut got = None;
            let report = h.set_time(Duration::from_millis(ms)).frame(|ui| {
                got = Some(ui.animate(AnimationRequest::new(id, SLOT, target), spec));
                Block::new().id(id).show(ui);
            });
            let Animated { value, settled } = got.unwrap();
            (
                value,
                settled,
                report.repaint_requested,
                h.animation_row_count::<f32>(),
            )
        };
        assert_eq!(step(0, 1.0, instant), (1.0, true, false, 0), "{instant:?}");
        let _ = step(16, 0.0, AnimationSpec::FAST);
        assert_eq!(
            step(50, 1.0, AnimationSpec::FAST),
            (0.0, false, true, 1),
            "in flight"
        );
        assert_eq!(step(60, 1.0, instant), (1.0, true, false, 0), "{instant:?}");
        assert_eq!(
            step(70, 5.0, AnimationSpec::FAST),
            (5.0, true, false, 1),
            "{instant:?}: a fresh row"
        );
    }
}

/// `FAST` from rest after a second idle: the change frame shows the start value (not the clamped 0.1 s); the next frame, 16 ms later, shows `OutCubic(16 / 120)`.
#[test]
fn a_motion_from_rest_starts_on_the_frame_of_the_change() {
    let AnimationUi { mut h, id } = support::setup_animation_ui("from-rest");
    let record = |h: &mut Harness, at: Duration, target: f32| {
        let value = cell::Cell::new(f32::NAN);
        h.set_time(at).frame(|ui| {
            value.set(
                ui.animate(AnimationRequest::new(id, SLOT, target), AnimationSpec::FAST)
                    .value,
            );
            Block::new().id(id).show(ui);
        });
        value.get()
    };
    assert_eq!(record(&mut h, Duration::ZERO, 0.0), 0.0);
    let idle = Duration::from_secs(1);
    assert_eq!(
        record(&mut h, idle, 1.0),
        0.0,
        "the change's frame shows the start"
    );
    let next = record(&mut h, idle + Duration::from_millis(16), 1.0);
    assert_eq!(next, Easing::OutCubic.apply(0.016 / 0.12));
}

/// With motion reduced, a retarget lands on its target in the frame that asks, with no repaint to
/// finish it; with full motion it is in flight: its frame shows the start, 0, and asks for the
/// next. The motion preference decides: the system's ask under `System`, and a pick by hand over
/// it either way. Reduced power snaps it too under `System`. An essential request moves under
/// reduced motion and reduced power alike. A motion in flight when the window hides lands on its
/// target on the first frame shown again, essential or not.
#[test]
fn reduced_motion_and_a_hidden_span_snap_every_transition() {
    let show = |h: &mut Harness, id: WidgetId, target: f32, role: MotionRole, shown_again: bool| {
        let mut value = f32::NAN;
        let record = |ui: &mut Ui| {
            value = ui
                .animate(
                    AnimationRequest::new(id, SLOT, target).with_motion(role),
                    AnimationSpec::FAST,
                )
                .value;
            Block::new().id(id).show(ui);
        };
        let report = if shown_again {
            h.frame_shown_again(record)
        } else {
            h.frame(record)
        };
        (value, report.repaint_requested)
    };
    let step = |h: &mut Harness, id: WidgetId, target: f32, role| show(h, id, target, role, false);
    let retarget =
        |system_reduced: bool, power: bool, preference: Preference<Reduction>, role: MotionRole| {
            let AnimationUi { mut h, id } = support::setup_animation_ui("reduced");
            h.set_system_reductions(Reductions {
                motion: Reduction::of(system_reduced),
                power: Reduction::of(power),
                ..Reductions::NONE
            });
            h.edit_settings(|settings| {
                settings.preferences = UiPreferences {
                    motion: preference,
                    ..UiPreferences::default()
                }
            });
            step(&mut h, id, 0.0, role);
            let moved = step(h.set_time(Duration::from_millis(16)), id, 1.0, role);
            (h, id, moved)
        };
    let decorative = MotionRole::Decorative;
    assert_eq!(
        retarget(true, false, Preference::System, decorative).2,
        (1.0, false)
    );
    assert_eq!(
        retarget(
            false,
            false,
            Preference::Fixed(Reduction::Reduced),
            decorative
        )
        .2,
        (1.0, false)
    );
    assert_eq!(
        retarget(false, true, Preference::System, decorative).2,
        (1.0, false),
        "reduced power snaps a transition that follows the system"
    );
    for (system_reduced, power, preference, role) in [
        (
            true,
            false,
            Preference::Fixed(Reduction::Unreduced),
            decorative,
        ),
        (
            false,
            true,
            Preference::Fixed(Reduction::Unreduced),
            decorative,
        ),
        (true, false, Preference::System, MotionRole::Essential),
        (false, true, Preference::System, MotionRole::Essential),
    ] {
        assert_eq!(
            retarget(system_reduced, power, preference, role).2,
            (0.0, true),
            "motion {system_reduced}, power {power}, {preference:?}, {role:?}: in flight"
        );
    }
    for role in [decorative, MotionRole::Essential] {
        let (mut h, id, moved) = retarget(false, false, Preference::System, role);
        assert_eq!(moved, (0.0, true), "in flight");
        assert_eq!(
            show(h.set_time(Duration::from_millis(32)), id, 1.0, role, true),
            (1.0, false)
        );
        assert_eq!(
            step(h.set_time(Duration::from_millis(48)), id, 1.0, role),
            (1.0, false)
        );
    }
}

/// A look follows a theme change and fades a state change. A themed leaf at rest wears the dark
/// button look; the shown theme turns light, and the next frame wears the light look exactly, as
/// the state that picks it did not change. Then the pointer moves over it: the state changes, so
/// 16 ms later the look is part way to the hovered one, not on it.
#[test]
fn a_look_follows_a_theme_change_and_fades_a_state_change() {
    let mut h = Harness::builder(UVec2::new(100, 100))
        .mono()
        .frame_dt(Duration::from_millis(16))
        .build();
    let id = WidgetId::from_hash("themed-leaf");
    let wear = |h: &mut Harness| -> (AnimatedLook, AnimatedLook) {
        h.frame_value(|ui| {
            let mut leaf = Widget::leaf()
                .id(id)
                .sense(Sense::CLICK)
                .size((Sizing::fixed(40.0), Sizing::fixed(40.0)));
            let response = leaf.response(ui);
            let theme = Rc::clone(ui.theme());
            let plan = theme
                .button
                .plan(&response, Selection::Unselected, theme.text);
            let want = plan.target.clone();
            let look = leaf.wear(ui, plan);
            leaf.record(ui, Some(&look.chrome), |_| {});
            (look, want)
        })
    };
    let (look, want) = wear(&mut h);
    assert_eq!(look, want, "first touch rests on its look");

    let shown = h.ui().color_scheme();
    let other = match shown {
        ColorScheme::Light => ColorScheme::Dark,
        ColorScheme::Dark => ColorScheme::Light,
    };
    h.set_scheme_theme(shown, Theme::stock(other)).unwrap();
    let (look, want) = wear(h.advance(Duration::from_millis(16)));
    assert_eq!(look, want, "a theme change is followed at once");

    h.hover(id);
    let _ = wear(h.advance(Duration::from_millis(16)));
    let (look, want) = wear(h.advance(Duration::from_millis(16)));
    assert_ne!(look, want, "a state change fades");
}
