//! The surface and output changes that force a full frame.

use glam::UVec2;

use crate::cascade::cascade_input_hash::CascadeInputHash;
use crate::common::hash::Hasher;
use crate::damage::Damage;
use crate::damage::tests::support::{BLUE, DISPLAY, RED, Rig, one_frame};
use crate::display::system_scale::SystemScale;
use crate::display::user_scale::UserScale;
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::renderer::render_plan::RenderPlan;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel};

/// A Display change between frames (resize, scale factor, snap flip) forces `Full` however few
/// widgets are dirty: the backend recreates the backbuffer, and a partial paint over it would leave
/// the rest clear color.
#[test]
fn display_change_forces_full_repaint() {
    type Move = fn(&mut Harness);
    let cases: [(&str, Move); 5] = [
        ("resize_1px", |h| {
            h.resize(UVec2::new(199, 200));
        }),
        ("system_scale", |h| {
            h.set_system_scale(SystemScale::new(2.0).unwrap());
        }),
        // The user scale rasterizes like the system one and can move alone.
        ("user_scale", |h| {
            h.edit_settings(|settings| settings.user_scale = UserScale::new(1.25).unwrap());
        }),
        // A DPI-monitor move leaves `logical_rect` identical, yet the swapchain
        // reconfigures; comparing logical rects alone gave Skip and stale content.
        ("dpi_move_constant_logical", |h| {
            h.resize(UVec2::new(400, 400))
                .set_system_scale(SystemScale::new(2.0).unwrap());
        }),
        ("pixel_snap_flip", |h| {
            h.set_pixel_snap(false);
        }),
    ];
    for (label, mutated) in cases {
        let mut rig = Rig::mono(DISPLAY.physical);
        let mut build = |ui: &mut Ui| {
            one_frame(ui, BLUE);
        };

        let f1 = rig.frame_without_baseline(&mut build);
        assert!(matches!(f1, Some(Damage::Full)), "case: {label} f1");
        let f2 = rig.frame(&mut build);
        assert!(f2.is_none(), "case: {label} f2 must Skip");
        assert!(
            rig.h.frames().damage().counters().dirty().is_empty(),
            "case: {label} steady"
        );
        mutated(&mut rig.h);
        let mutated_plan = rig.frame(&mut build);
        assert!(
            matches!(mutated_plan, Some(Damage::Full)),
            "case: {label} display change"
        );
        assert!(
            !rig.h.frames().damage().counters().dirty().is_empty(),
            "case: {label} display change should mark some nodes dirty (rects shifted)",
        );

        let stable = rig.frame(&mut build);
        assert!(
            stable.is_none(),
            "case: {label} post-mutation steady must Skip",
        );
        assert!(
            rig.h.frames().damage().counters().dirty().is_empty(),
            "case: {label} post-mutation dirty empty"
        );
    }
}

/// Reproducer of the resize flicker: the surface changed while the damage rect fell below the area
/// threshold. Without the surface-change short-circuit a small partial paint follows a backbuffer
/// clear. A Fixed-size root keeps descendant rects stable, so the `prev` nudge is the only damage.
#[test]
fn small_damage_with_surface_change_forces_full_repaint() {
    let mut rig = Rig::mono(UVec2::new(2000, 2000));
    // Two Fixed children in a Fixed VStack, both inside the 2000×2000 surface
    // (the Vacant arm skips off-surface widgets). "small" ends at (0, 60, 50, 60).
    let mut scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .size((Sizing::fixed(60.0), Sizing::fixed(120.0)))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("big"))
                    .size((60.0, 60.0))
                    .chrome(Chrome::new(BLUE))
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("small"))
                    .size((50.0, 60.0))
                    .chrome(Chrome::new(BLUE))
                    .show(ui);
            });
    };

    rig.frame(&mut scene);
    rig.frame(&mut scene);
    assert!(rig.h.frames().damage().counters().dirty().is_empty());

    // Change "small"'s prev `cascade_input`, its visibility kept: 3000 of 4M area, far below the
    // full-repaint threshold.
    let target_widget_id = WidgetId::from_hash("small");
    let snap = rig
        .h
        .frames_mut()
        .damage_mut()
        .prev_mut()
        .get_mut(&target_widget_id)
        .expect("small in prev");
    snap.cascade_input = CascadeInputHash::finish(
        &Hasher::new(),
        Rect::ZERO,
        None,
        snap.cascade_input.invisible(),
    );

    rig.h.resize(UVec2::new(1999, 2000));
    let resize_plan = rig.frame_without_baseline(&mut scene);

    assert!(
        matches!(resize_plan, Some(Damage::Full)),
        "small-damage + surface-change must force full repaint \
         (this is the showcase resize-flicker case — encoder would emit a \
         damage-filtered partial paint over a backend-cleared backbuffer)",
    );
}

/// A stable surface across frames does not fire the short-circuit, or partial
/// repaint would never apply.
#[test]
fn stable_surface_does_not_short_circuit() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |ui: &mut Ui, color: RgbaF32| {
        one_frame(ui, color);
    };

    rig.frame(|ui| build(ui, BLUE));
    let warm = rig.frame(|ui| build(ui, BLUE));
    assert!(warm.is_none(), "warm steady-state must Skip");
    assert!(rig.h.frames().damage().counters().dirty().is_empty());
    // Frame 3: one leaf changes color; `Partial` proves the short-circuit didn't fire.
    let changed = rig.frame(|ui| build(ui, RED));
    let Some(Damage::Partial(damage)) = changed else {
        panic!(
            "stable surface + one-leaf change should produce a partial \
             repaint, got {changed:?} — surface-change short-circuit fired incorrectly",
        );
    };
    assert!(
        damage.coverage < 0.5,
        "damage region should be small (partial repaint range), got {damage:?}",
    );
}

/// The clear color is the bottom paint layer and no widget carries it; a
/// partial frame only pre-fills scissors, so a new color escalates once.
#[test]
fn a_new_clear_color_forces_full_damage() {
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| one_frame(ui, BLUE));
    assert!(
        rig.frame(|ui| one_frame(ui, BLUE)).is_none(),
        "premise: an unchanged scene skips",
    );

    rig.h.ui_mut().theme_mut().window_bg = RED;
    assert_eq!(
        rig.frame_plan(|ui| one_frame(ui, BLUE)),
        Some(RenderPlan {
            clear: RED,
            damage: Damage::Full,
        }),
        "a clear color reaches the screen through a full repaint or not \
         at all, and the repaint clears to the color it escalated for",
    );

    assert!(
        rig.frame(|ui| one_frame(ui, BLUE)).is_none(),
        "the color the last frame presented under is the baseline now",
    );
}

#[test]
fn invalid_prior_output_forces_full_damage() {
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| one_frame(ui, BLUE));

    let next = rig.frame_without_baseline(|ui| one_frame(ui, RED));
    assert!(
        matches!(next, Some(Damage::Full)),
        "invalid output must discard the incremental baseline: {next:?}",
    );
}

#[test]
fn valid_skip_preserves_incremental_damage_baseline() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let first = rig.frame_without_baseline(|ui| one_frame(ui, BLUE));
    assert!(matches!(first, Some(Damage::Full)));
    let skip = rig.frame(|ui| one_frame(ui, BLUE));
    assert!(skip.is_none(), "identical content must Skip");

    let next = rig.frame(|ui| one_frame(ui, RED));
    assert!(
        matches!(next, Some(Damage::Partial(..))),
        "valid skip must retain the incremental baseline: {next:?}",
    );
}
