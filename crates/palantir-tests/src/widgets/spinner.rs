//! The turn a spinner leaves in the tree as a paint animation, which its public draws leave out.

use glam::UVec2;
use palantir_core::internals::Ui;
use palantir_core::{
    ColorScheme, Configure, Layer, MotionRole, PaintAnimation, Reduction, Reductions, RgbaF32,
    Shape, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Panel, Spinner, SpinnerTheme, Theme};
use std::time::Duration;

/// The shapes and the animation rows of the main layer.
fn kept(h: &Harness) -> (usize, usize) {
    let tree = h.ui().tree(Layer::Main);
    (tree.shapes.len(), tree.paint_animations.entries.len())
}

/// A spinner nobody sees keeps the shape it recorded and drops its row, and one past the surface's
/// edge, which a scroll or a resize may bring in with no record, keeps both.
#[test]
fn an_invisible_spinner_keeps_its_shape_without_a_row() {
    let spin = |ui: &mut Ui, visibility| {
        let spinner = Spinner::new().id(WidgetId::from_hash("spinner"));
        spinner.visibility(visibility).show(ui);
    };
    for (own, around, rows) in [
        (Visibility::Visible, Visibility::Visible, 1),
        (Visibility::Hidden, Visibility::Visible, 0),
        (Visibility::Collapsed, Visibility::Visible, 0),
        (Visibility::Visible, Visibility::Hidden, 0),
    ] {
        let mut h = Harness::mono(UVec2::new(100, 100));
        h.frame(|ui| {
            let row = Panel::hstack().auto_id().visibility(around);
            row.show(ui, |ui| spin(ui, own));
        });
        assert_eq!(kept(&h), (1, rows), "{own:?} in {around:?}");
    }

    let mut h = Harness::mono(UVec2::new(100, 100));
    h.frame(|ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Block::new().auto_id().size((100.0, 150.0)).show(ui);
            spin(ui, Visibility::Visible);
        });
    });
    assert_eq!(kept(&h), (1, 1), "past the edge");
}

/// The turn takes the theme's period, and under reduced motion it stays, as it shows progress,
/// where a decorative one recorded beside it goes.
#[test]
fn a_spin_takes_the_themes_period_and_outlasts_reduced_motion() {
    let period = Duration::from_millis(700);
    let style = SpinnerTheme {
        period,
        ..Theme::stock(ColorScheme::Dark).widgets.spinner
    };
    for (motion, want) in [
        (
            Reduction::Unreduced,
            &[
                (MotionRole::Essential, period),
                (MotionRole::Decorative, Duration::from_secs(1)),
            ][..],
        ),
        (Reduction::Reduced, &[(MotionRole::Essential, period)]),
    ] {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.set_system_reductions(Reductions {
            motion,
            ..Reductions::NONE
        });
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Spinner::new().auto_id().style(&style).show(ui);
                Panel::zstack().auto_id().size(10.0).show(ui, |ui| {
                    ui.add_shape(Shape::rect(), RgbaF32::WHITE).animate(
                        PaintAnimation::turn(0.0, 1.0).with_period(Duration::from_secs(1)),
                    );
                });
            });
        });
        let tree = h.ui().tree(Layer::Main);
        let rows = tree.paint_animations.entries.iter().map(|entry| {
            assert!(entry.animation.turns());
            (entry.animation.motion(), entry.animation.period())
        });
        assert_eq!(rows.collect::<Vec<_>>(), want, "{motion:?}");
    }
}
