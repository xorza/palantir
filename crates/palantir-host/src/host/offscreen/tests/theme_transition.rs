//! What a theme transition whose font sizes move costs the glyph atlas.

use std::time::Duration;

use glam::UVec2;

use crate::host::offscreen::{OffscreenHost, OffscreenTime};
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::{
    ColorScheme, Configure, Metrics, Palette, SizeSpec, SystemScale, TextShaper, TextSteps, Theme,
};
use palantir_render::internals::{AtlasFormat, headless_test_gpu};
use palantir_widgets::{Canvas, Text};

fn scene(ui: &mut Ui) {
    Canvas::new()
        .auto_id()
        .size(SizeSpec::FILL)
        .show(ui, |ui, canvas| {
            for row in 0..40 {
                canvas.at(ui, (8.0, 8.0 + 18.0 * row as f32), |ui| {
                    Text::new("The quick brown fox jumps over the lazy dog")
                        .id_salt(row)
                        .show(ui)
                });
            }
        });
}

/// A 300 ms transition from 14 px text to 18 px at scale 2 shows a larger size on each of its
/// first 18 frames of 16 ms, yet the glyph atlas holds them on one mask page and evicts nothing:
/// a transition's sizes fit beside the rest, so its font sizes need no quantizing.
#[test]
fn a_transition_of_font_sizes_fits_one_page_and_evicts_nothing() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::new())
        .time(OffscreenTime::Manual)
        .build();
    let target = gpu.target("palantir.test.theme_atlas", UVec2::new(1280, 1600));
    let frame = |host: &mut OffscreenHost| {
        host.advance(Duration::from_millis(16));
        host.set_system_scale(SystemScale::new(2.0).unwrap())
            .frame(target.as_target(), &mut recorded_app(scene));
        host.window().theme().text.font_size
    };
    for _ in 0..3 {
        frame(&mut host);
    }
    let d = Metrics::DEFAULT;
    let roomy = Theme::from_parts(
        &Palette::DARK,
        &Metrics {
            text: TextSteps {
                caption: d.text.caption + 4.0,
                body: d.text.body + 4.0,
                title: d.text.title + 4.0,
            },
            ..d
        },
    );
    host.set_scheme_theme(ColorScheme::Dark, roomy).unwrap();
    let sizes: Vec<f32> = (0..24).map(|_| frame(&mut host)).collect();
    let moving = &sizes[..18];
    assert!(
        moving.windows(2).all(|pair| pair[0] < pair[1]) && moving[0] > 14.0,
        "{sizes:?}"
    );
    assert_eq!(sizes[23], 18.0);
    let backend = &host.device.backend;
    let counts = backend.text_atlas_counts();
    assert_eq!((counts.evictions, counts.oversized), (0, 0), "{counts:?}");
    assert_eq!(backend.atlas_pages(AtlasFormat::R8), 1, "one mask page");
}
