//! Which pipelines wait for the frame that draws through them.

use glam::{UVec2, Vec2};

use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use palantir_core::internals::{ONE_COLOR, Ui};
use palantir_core::{
    ColorScheme, Gradient, IconPaint, IconTable, Metrics, MotionRole, PaintAnimation, Palette,
    RgbaF32, Shape, TextShaper,
};
use palantir_render::TargetFormat;
use palantir_render::internals::{
    Clipping, FillBrush, FillForm, HiddenFragments, PipelineKey, QuadDraw, RasterForm, ShapeForm,
    headless_test_gpu,
};
use palantir_widgets::Theme;

/// A format's set starts with both halves of what most apps draw, every shadow among them, so the
/// first menu compiles nothing, and a large fill's core only where the device drops hidden
/// fragments, as no other draws one. A triangle's gradient and a turning icon wait for the first
/// frame that draws one, which builds the half it binds alone; a still icon is neither.
#[test]
fn the_first_frame_builds_what_most_apps_draw() {
    let gpu = headless_test_gpu();
    let target = gpu.target("palantir.test.lazy_pipelines", UVec2::new(80, 80));
    let gradient = FillForm::new(ShapeForm::Triangle, FillBrush::Gradient);
    let gradient = PipelineKey::Quad(QuadDraw::Fill(gradient));
    for hidden in [HiddenFragments::Shaded, HiddenFragments::Dropped] {
        let mut handles = gpu.handles();
        handles.hide_fragments_as(hidden);
        let mut host = OffscreenHost::builder(handles)
            .shaper(TextShaper::mono())
            .build();
        let icons = IconTable::from_svgs([("mark", ONE_COLOR)]).unwrap();
        let icons = host.assets().load_icons(icons);
        let mark = icons.by_name("mark").unwrap();
        let turn = PaintAnimation::turn(0.1, 1.0).with_motion(MotionRole::Essential);
        let built = |host: &OffscreenHost, clipping: Clipping| -> Vec<PipelineKey> {
            let pipelines = host
                .device
                .backend
                .format_pipelines(TargetFormat::RGBA8_SRGB);
            pipelines.built(clipping).iter().collect()
        };
        let core = PipelineKey::Quad(QuadDraw::Core);
        let common: Vec<PipelineKey> = PipelineKey::ALL[..11]
            .iter()
            .copied()
            .filter(|&key| key != core || hidden == HiddenFragments::Dropped)
            .collect();
        let with_gradient = [&*common, &[gradient]].concat();
        let spun = PipelineKey::Raster(RasterForm::Spun);
        let with_spun = [&*common, &[gradient, spun]].concat();

        host.frame(
            target.as_target(),
            &mut recorded_app(|ui: &mut Ui| {
                ui.add_shape(Shape::rect(), RgbaF32::WHITE);
                ui.add_shape(Shape::rect(), IconPaint::new(mark));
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
        assert_eq!(built(&host, Clipping::Off), with_gradient, "{hidden:?}");

        host.frame(
            target.as_target(),
            &mut recorded_app(|ui: &mut Ui| {
                ui.add_shape(Shape::rect(), IconPaint::new(mark))
                    .animate(turn);
            }),
        );
        assert_eq!(built(&host, Clipping::Off), with_spun, "{hidden:?}");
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
    for (metrics, passes) in [(Metrics::DEFAULT, 5), (opaque, 0)] {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::mono())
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
        assert_eq!(host.device.backend.blur_passes_built(), passes);
    }
}
