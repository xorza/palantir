//! The `Ui` a test drives, and the frames it records into.

use std::num::NonZeroU32;
use std::time::Duration;

use glam::UVec2;

use palantir_core::internals::Ui;
use palantir_core::parts::{NodeId, UiResources};
use palantir_core::widget::Recorder;
use palantir_core::{AnimationSpec, Chrome, ColorScheme, Configure, Rect, RgbaF32, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Block, Theme};

pub(super) const SURFACE: UVec2 = UVec2::new(200, 200);

pub(super) fn ui_with_shared(shared: &UiResources) -> Harness {
    Harness::from_resources(shared.clone(), SURFACE)
}

pub(super) fn blue_frame(ui: &mut Ui, salt: &'static str) -> NodeId {
    Block::new()
        .id(WidgetId::from_hash(salt))
        .size(50.0)
        .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
        .show(ui)
        .node(ui)
}

pub(super) fn add_blink_shape(ui: &mut Recorder, half: Duration) {
    use palantir_core::{PaintAnimation, PaintCurve, PaintRepeat, Shape};

    if let Some(shape) = ui.add_shape(
        Shape::rect().at(Rect::new(0.0, 0.0, 4.0, 12.0)),
        RgbaF32::srgb(1.0, 0.0, 0.0),
    ) {
        shape.animate(
            PaintAnimation::alpha(0.0, 1.0)
                .with_period(half * 2)
                .with_steps(NonZeroU32::new(2).unwrap())
                .with_repeat(PaintRepeat::Settle {
                    started_at: Duration::ZERO,
                    after: Duration::MAX,
                })
                .with_curve(PaintCurve::SQUARE),
        );
    }
}

pub(super) fn cold_ui() -> Harness {
    Harness::cold(SURFACE)
}

pub(super) fn still_theme(scheme: ColorScheme) -> Theme {
    let mut theme = Theme::stock(scheme);
    theme.base.transition = AnimationSpec::SNAP;
    theme
}

/// Give a window that has shown nothing yet [`still_theme`] for both schemes.
pub(super) fn set_still_themes(h: &mut Harness) {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        h.set_scheme_theme(scheme, still_theme(scheme)).unwrap();
    }
}
