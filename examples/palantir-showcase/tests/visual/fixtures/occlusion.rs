//! Occlusion pruning at fractional coordinates: an opaque quad over another must paint what the pair paints when no pruning can apply.

use palantir::Image;
use palantir::glam::UVec2;
use palantir::internals::Ui;
use palantir::{Canvas, ClipMode, Configure, Rect, RgbaF32, Shape, SizeSpec};

use crate::fixtures;
use crate::goldens;
use crate::visual_rig::VisualRig;

const VIEWPORT: UVec2 = UVec2::new(128, 128);
const CLEAR: RgbaF32 = RgbaF32::WHITE;
const LAYER_RECT: Rect = Rect::new(20.25, 20.25, 80.0, 80.0);

fn add_layer(ui: &mut Ui, color: RgbaF32) {
    ui.add_shape(Shape::rect().at(LAYER_RECT), color);
}

/// Where the second layer records relative to the first.
#[derive(Clone, Copy, Debug)]
enum Grouping {
    /// One draw group, where the opaque top layer may prune the one under it.
    Shared,
    /// A clipped panel of its own, a separate group no pruning crosses.
    Split,
}

fn render_fractional_layers(grouping: Grouping) -> Image {
    VisualRig::unsnapped(VIEWPORT)
        .clear(CLEAR)
        .frame(|ui| {
            assert!(!ui.display().pixel_snap());
            fixtures::canvas(ui, |canvas| {
                add_layer(canvas.ui(), RgbaF32::srgb(1.0, 0.0, 0.0));
                match grouping {
                    Grouping::Shared => add_layer(canvas.ui(), RgbaF32::srgb(0.0, 0.0, 1.0)),
                    Grouping::Split => {
                        Canvas::new()
                            .auto_id()
                            .size(SizeSpec::FILL)
                            .clip(ClipMode::Rect)
                            .show(canvas.ui(), |canvas| {
                                add_layer(canvas.ui(), RgbaF32::srgb(0.0, 0.0, 1.0));
                            });
                    }
                }
            });
        })
        .image
}

#[test]
fn fractional_opaque_quads_match_unpruned_reference() {
    let optimized = render_fractional_layers(Grouping::Shared);
    let unpruned = render_fractional_layers(Grouping::Split);
    goldens::assert_same("occlusion_fractional_opaque_quads", &optimized, &unpruned);
}
