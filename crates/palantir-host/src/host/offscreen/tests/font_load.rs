//! A font loaded between two frames reaches what the device holds of a text.

use glam::UVec2;

use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::suite_internals::{INTER, MONO};
use palantir_core::{ColorScheme, Configure, FontFamily, Image, TextShaper, TextStyle};
use palantir_render::internals::headless_test_gpu;
use palantir_widgets::Text;

/// A text in a family no font has yet paints in the one loaded, and once its own loads, as on a
/// host that had both from the start: the encoded glyphs of the first face go with the load.
#[test]
fn a_text_whose_family_loads_after_a_frame_paints_as_if_it_had_been_there() {
    let gpu = headless_test_gpu();
    let paint = |mono_before: bool| -> [Image; 2] {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::with_no_fonts())
            .build();
        host.assets().load_font(INTER).unwrap();
        if mono_before {
            host.assets().load_font(MONO).unwrap();
        }
        let target = gpu.target("palantir.test.font_load", UVec2::new(160, 32));
        let style = TextStyle {
            family: FontFamily::MONO,
            ..TextStyle::stock(ColorScheme::Dark).with_font_size(16.0)
        };
        [0, 1].map(|frame| {
            if frame == 1 && !mono_before {
                host.assets().load_font(MONO).unwrap();
            }
            host.frame(
                target.as_target(),
                &mut recorded_app(|ui: &mut Ui| {
                    Text::new("iiiiWWWW").id_salt("text").style(&style).show(ui);
                }),
            );
            target.read_back()
        })
    };
    let [fallback, loaded] = paint(false);
    let [first, again] = paint(true);
    assert!(first == again, "premise: a repeated frame paints the same");
    assert!(fallback != first, "premise: the two faces differ");
    assert!(loaded == first, "the load reached the encoded glyphs");
}
