//! Visual regression suite: drives `Ui` headlessly through wgpu, reads the texture back and either
//! probes its pixels, holds it to another render, or compares it against a golden PNG in
//! `examples/palantir-showcase/tests/visual/golden/`; failures dump artifacts under
//! `examples/palantir-showcase/tests/visual/output/<name>/`.
//!
//! Both directories are gitignored, so baselines are local, and a test that draws a golden is
//! `#[ignore]`d, as one of over a second is: `cargo gate-test` runs the others, `cargo visual` all. A fresh checkout has no
//! golden: the first `cargo visual` writes each and fails it, so someone looks before it becomes
//! the reference.
//!
//! `visual_rig` raises the UI, `theme/` holds the themes it wears, `palantir::golden` compares, `fixtures/` holds the scenes. Name each new golden in `golden_name`.

#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]

mod fixtures;
mod golden_name;
mod goldens;
mod kept_on_failure;
mod theme;
mod visual_rig;

use std::cell::Cell;

use palantir::glam::UVec2;
use palantir::internals::Ui;
use palantir::{Configure, FramePaint, Panel, RgbaF32, SrgbaU8, WidgetId};

use crate::visual_rig::VisualRig;

/// VisualRig smoke test: an empty scene reads back as the clear color, and a replayed record pass reproduces it pixel-for-pixel.
#[test]
fn readback_returns_clear_color_for_empty_scene() {
    let size = UVec2::new(16, 16);
    let mut h = VisualRig::new(size);
    let (red, green, blue) = (0.5, 0.25, 0.75);
    let clear = RgbaF32::srgb(red, green, blue);
    let passes = Cell::new(0);
    let scene = |ui: &mut Ui| {
        passes.set(passes.get() + 1);
        // Another size each pass, which the layout answers by one more.
        let blank = WidgetId::from_hash("blank");
        ui.tracked_size(blank);
        Panel::zstack()
            .id(blank)
            .size(passes.get() as f32)
            .show(ui, |_| {});
    };
    let first = h.clear(clear).frame(scene);
    assert_eq!(first.paint, FramePaint::Full);
    let image = first.image;

    // Invalidated so the replay repaints; an unchanged scene would skip.
    h.host.invalidate_target_contents();
    passes.set(0);
    let replayed = h.frame(scene);
    assert_eq!(passes.get(), 2, "the record and its replay");
    assert_eq!(replayed.paint, FramePaint::Full, "the replay repaints");
    goldens::assert_same("replay_empty_scene", &replayed.image, &image);
    assert_eq!(image.size(), size);

    // sRGB → linear (`RgbaF32::srgb`) → sRGB (wgpu target) round-trips to the original 8-bit values.
    let expected = SrgbaU8::rgb(
        (red * 255.0).round() as u8,
        (green * 255.0).round() as u8,
        (blue * 255.0).round() as u8,
    );
    for (UVec2 { x, y }, p) in image.enumerate_texels() {
        fixtures::assert_px(p, expected, format_args!("clear pixel ({x}, {y})"));
    }
}
