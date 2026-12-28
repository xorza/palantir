//! Which pipelines wait for the frame that draws through them.

use glam::{UVec2, Vec2};

use crate::gpu::atlas::page_slots::PageSlots;
use crate::gpu::pipeline::clip_variant::Clipping;
use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
use crate::gpu::test_gpu::headless_test_gpu;
use crate::gpu::texel::TargetFormat;
use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::shape::Shape;
use crate::text::shaper::TextShaper;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::ui::internals::Ui;

/// A format's set starts with both halves of what most apps draw, every shadow among them, so the
/// first menu compiles nothing. A triangle's gradient waits for the first frame that draws one,
/// which builds the half it binds alone.
#[test]
fn the_first_frame_builds_what_most_apps_draw() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let target = gpu.target("palantir.test.lazy_pipelines", UVec2::new(80, 80));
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
    let gradient = QuadDraw::Fill(FillForm::new(ShapeForm::Triangle, FillBrush::Gradient));
    let common: Vec<QuadDraw> = QuadDraw::ALL
        .into_iter()
        .filter(|&draw| draw != gradient)
        .collect();

    host.frame(
        target.as_target(),
        &mut recorded_app(|ui: &mut Ui| {
            ui.add_shape(Shape::rect(), RgbaF32::WHITE);
        }),
    );
    assert_eq!(built(&host, Clipping::Off), common);
    assert_eq!(built(&host, Clipping::On), common);

    host.frame(
        target.as_target(),
        &mut recorded_app(|ui: &mut Ui| {
            ui.add_shape(
                Shape::triangle(Vec2::ZERO, Vec2::new(40.0, 0.0), Vec2::new(0.0, 40.0)),
                Gradient::linear(0.0, [RgbaF32::WHITE, RgbaF32::BLACK]),
            );
        }),
    );
    assert_eq!(built(&host, Clipping::Off), QuadDraw::ALL);
    assert_eq!(built(&host, Clipping::On), common);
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
