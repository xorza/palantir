//! Snap and lerp-only fields carry their target immediately; only their own velocity clears.

use std::cell::RefCell;
use std::time::Duration;

use crate::animation::tests::support::{self, AnimationUi, Release, SLOT};
use palantir_core::internals::{AnimationMapTyped, Spring, Ui};
use palantir_core::{
    AnimationRequest, AnimationSpec, ColorScheme, Configure, Paint, RgbaF32, WidgetId,
};
use palantir_host::internals::recorded_app;
use palantir_host::{AgentWindow, Harness};
use palantir_widgets::Block;

/// Fields left out of the motion arithmetic update on retarget mid-spring, not on settle
/// (`Chrome.corners` is `#[animate(lerp_only)]`, which motion treats as `#[animate(snap)]`).
#[test]
fn spring_snap_fields_carry_target_immediately() {
    use palantir_core::{Border, Chrome, Corners, Shadow};

    let mut map = AnimationMapTyped::<Chrome>::default();
    let id = support::widget_id("snap-carry");
    let start = Chrome {
        corners: Corners::all(2.0),
        paint: Paint {
            fill: RgbaF32::srgb(0.0, 0.0, 0.0).into(),
            border: Border::NONE,
            shadow: Shadow::NONE,
        },
    };
    let _ = map.step(
        AnimationRequest::new(id, SLOT, start.clone()),
        AnimationSpec::SPRING,
        0.016,
    );

    // Retarget fill (animated) and radius (snap): from rest the change's frame steps nothing and shows the start.
    let target = Chrome {
        corners: Corners::all(12.0),
        paint: Paint {
            fill: RgbaF32::srgb(1.0, 0.0, 0.0).into(),
            border: Border::NONE,
            shadow: Shadow::NONE,
        },
    };
    let r = map.step(
        AnimationRequest::new(id, SLOT, target.clone()),
        AnimationSpec::SPRING,
        0.016,
    );
    assert_eq!(r.value, start, "the change's frame shows the start");
    let r = map.step(
        AnimationRequest::new(id, SLOT, target.clone()),
        AnimationSpec::SPRING,
        0.016,
    );
    assert!(
        !r.settled,
        "spring with a real fill diff must remain in flight after one step",
    );
    assert_eq!(
        r.value.corners, target.corners,
        "snap field must carry target value on the first stepped frame, not lag until settle",
    );
    assert!(
        r.value.paint.fill.as_solid().unwrap().r < target.paint.fill.as_solid().unwrap().r - 0.05,
        "animated fill should still be mid-flight; got {:?}",
        r.value.paint.fill,
    );
}

#[test]
fn gradient_snap_clears_only_its_chrome_velocity() {
    use palantir_core::{Border, Brush, Chrome, Corners, Gradient, Shadow};

    let mut map = AnimationMapTyped::<Chrome>::default();
    let id = support::widget_id("gradient-background-velocity");
    let start = Chrome {
        corners: Corners::ZERO,
        paint: Paint {
            fill: Brush::Solid(RgbaF32::BLACK),
            border: Border::new(RgbaF32::BLACK, 0.0),
            shadow: Shadow::NONE,
        },
    };
    let moving = Chrome {
        corners: Corners::ZERO,
        paint: Paint {
            fill: Brush::Solid(RgbaF32::WHITE),
            border: Border::new(RgbaF32::BLACK, 10.0),
            shadow: Shadow::NONE,
        },
    };
    let _ = map.step(
        AnimationRequest::new(id, SLOT, start),
        AnimationSpec::SPRING,
        0.0,
    );
    for _ in 0..3 {
        let _ = map.step(
            AnimationRequest::new(id, SLOT, moving.clone()),
            AnimationSpec::SPRING,
            0.016,
        );
    }
    let border_velocity = support::spring_velocity(&map.rows[&(id, SLOT)])
        .paint
        .border
        .width;
    assert!(
        border_velocity > 0.0,
        "test setup must carry positive border velocity",
    );

    let gradient: Brush = Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]).into();
    let target = Chrome {
        corners: Corners::ZERO,
        paint: Paint {
            fill: gradient.clone(),
            border: Border::new(RgbaF32::BLACK, 20.0),
            shadow: Shadow::NONE,
        },
    };
    let result = map.step(
        AnimationRequest::new(id, SLOT, target),
        AnimationSpec::SPRING,
        0.0,
    );
    let row = &map.rows[&(id, SLOT)];
    let velocity = support::spring_velocity(row);
    assert_eq!(result.value.paint.fill, gradient);
    assert_eq!(velocity.paint.fill, Brush::TRANSPARENT);
    assert_eq!(velocity.paint.border.width, border_velocity);
    assert!(
        !result.settled,
        "the independently animated border still has real displacement",
    );
}

#[test]
fn gradient_snap_inside_look_repaints_only_until_numeric_fields_settle() {
    use palantir_core::{AnimatedLook, Brush, Chrome, Gradient, TextStyle};

    let AnimationUi { mut h, id } = support::setup_animation_ui("gradient-look-settle");
    let start = AnimatedLook {
        chrome: Chrome::new(RgbaF32::BLACK),
        text: TextStyle::stock(ColorScheme::Dark).with_color(RgbaF32::BLACK),
    };
    let gradient: Brush = Gradient::centered_radial([RgbaF32::BLACK, RgbaF32::WHITE]).into();
    let target = AnimatedLook {
        chrome: Chrome::new(gradient.clone()),
        text: TextStyle::stock(ColorScheme::Dark).with_color(RgbaF32::WHITE),
    };

    let frame = |h: &mut Harness, look: &AnimatedLook| {
        h.frame_passes(|ui| {
            let cur = ui
                .animate(
                    AnimationRequest::new(id, SLOT, look.clone()),
                    AnimationSpec::SPRING,
                )
                .value;
            Block::new()
                .id(WidgetId::from_hash("gradient-look-settle"))
                .show(ui);
            cur
        })
    };

    let first = frame(&mut h, &start);
    assert_eq!(*first.a(), start);
    assert!(!first.recorded().repaint_requested());

    let tick = Duration::from_millis(16);
    let retarget = frame(h.advance(tick), &target);
    assert_eq!(retarget.a().chrome.paint.fill, gradient);
    assert_ne!(retarget.a().text.color, target.text.color);
    assert!(retarget.recorded().repaint_requested());

    let last = RefCell::new(None);
    let mut app = recorded_app(|ui: &mut Ui| {
        let cur = ui
            .animate(
                AnimationRequest::new(id, SLOT, target.clone()),
                AnimationSpec::SPRING,
            )
            .value;
        assert_eq!(cur.chrome.paint.fill, gradient);
        Block::new()
            .id(WidgetId::from_hash("gradient-look-settle"))
            .show(ui);
        last.replace(Some(cur));
    });
    let frames = h.session(&mut app).settle().unwrap();
    drop(app);
    // Text color moves black → white, Oklab lightness 0 → 1 with `a` and `b` under 4e-8; frame `n`
    // after the retarget is step `n`.
    let release = Release {
        spring: Spring::DEFAULT,
        distance: 1.0,
        eps: 1.0 / 16384.0,
    };
    let step = release.settle_step(|_| 0.016);
    assert_eq!(step, 60);
    assert_eq!(frames, step, "the look's color spring settles");
    assert_eq!(last.into_inner(), Some(target.clone()));

    let after_settle = frame(h.advance(tick), &target);
    assert_eq!(*after_settle.a(), target);
    assert!(
        !after_settle.recorded().repaint_requested(),
        "a settled look must not request a surplus repaint",
    );
}
