//! Which pipelines wait for the frame that draws through them.

use glam::{UVec2, Vec2};

use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::{ColorScheme, Gradient, Metrics, Palette, RgbaF32, Shape, TextShaper, Theme};
use palantir_render::TargetFormat;
use palantir_render::internals::{
    Clipping, FillBrush, FillForm, HiddenFragments, PageSlots, QuadDraw, ShapeForm,
    headless_test_gpu,
};

/// A format's set starts with both halves of what most apps draw, every shadow among them, so the
/// first menu compiles nothing, and a large fill's core only where the device drops hidden
/// fragments, as no other draws one. A triangle's gradient waits for the first frame that draws
/// one, which builds the half it binds alone.
#[test]
fn the_first_frame_builds_what_most_apps_draw() {
    let gpu = headless_test_gpu();
    let target = gpu.target("palantir.test.lazy_pipelines", UVec2::new(80, 80));
    let gradient = QuadDraw::Fill(FillForm::new(ShapeForm::Triangle, FillBrush::Gradient));
    for hidden in [HiddenFragments::Shaded, HiddenFragments::Dropped] {
        let mut handles = gpu.handles();
        handles.hide_fragments_as(hidden);
        let mut host = OffscreenHost::builder(handles)
            .shaper(TextShaper::test_mono())
            .build();
        let built = |host: &OffscreenHost, clipping: Clipping| -> Vec<QuadDraw> {
            let quad = &host
                .device
                .backend
                .format_pipelines(TargetFormat::RGBA8_SRGB)
                .quad;
            QuadDraw::ALL
                .into_iter()
                .filter(|&draw| quad.is_built(draw, clipping, PageSlots::FIRST))
                .collect()
        };
        let drawn: Vec<QuadDraw> = QuadDraw::ALL
            .into_iter()
            .filter(|&draw| draw != QuadDraw::Core || hidden == HiddenFragments::Dropped)
            .collect();
        let common: Vec<QuadDraw> = drawn
            .iter()
            .copied()
            .filter(|&draw| draw != gradient)
            .collect();

        host.frame(
            target.as_target(),
            &mut recorded_app(|ui: &mut Ui| {
                ui.add_shape(Shape::rect(), RgbaF32::WHITE);
            }),
        );
        assert_eq!(built(&host, Clipping::Off), common, "{hidden:?}");
        assert_eq!(built(&host, Clipping::On), common, "{hidden:?}");

        host.frame(
            target.as_target(),
            &mut recorded_app(|ui: &mut Ui| {
                ui.add_shape(
                    Shape::triangle(Vec2::ZERO, Vec2::new(40.0, 0.0), Vec2::new(0.0, 40.0)),
                    Gradient::linear(0.0, [RgbaF32::WHITE, RgbaF32::BLACK]),
                );
            }),
        );
        assert_eq!(built(&host, Clipping::Off), drawn, "{hidden:?}");
        assert_eq!(built(&host, Clipping::On), common, "{hidden:?}");
    }
}

/// The blur's pipelines build at the first frame of a theme whose floats read what lies under
/// them, as the stock ones do, though the frame draws no float; under a theme of opaque floats
/// they wait for a backdrop.
#[test]
fn the_blur_builds_with_the_theme_that_wants_it() {
    let gpu = headless_test_gpu();
    let opaque = Metrics {
        float_material: None,
        ..Metrics::DEFAULT
    };
    for (metrics, ready) in [(Metrics::DEFAULT, true), (opaque, false)] {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::test_mono())
            .build();
        for scheme in ColorScheme::ALL {
            let theme = Theme::from_parts(Palette::stock(scheme), &metrics);
            host.set_scheme_theme(scheme, theme).unwrap();
        }
        let target = gpu.target("palantir.test.lazy_blur", UVec2::new(8, 8));
        host.frame(
            target.as_target(),
            &mut recorded_app(|ui: &mut Ui| {
                ui.add_shape(Shape::rect(), RgbaF32::WHITE);
            }),
        );
        assert_eq!(host.device.backend.backdrops_ready(), ready);
    }
}
