//! Corner radii larger than their box holds.

use palantir::glam::UVec2;
use palantir::{Block, Chrome, ClipMode, Configure, Panel, Rect, RgbaF32, Shape, SizeSpec};

use crate::fixtures;
use crate::visual_rig::VisualRig;

/// Radii past half the shorter side shrink until adjacent corners meet (CSS "overlapping curves"): on a 100×40 box `corners(30)` and `corners(9999)` both become 20, a pill 100 px wide; unfitted they drew 96.6 px and nothing. A rounded clip's mask follows the same rule.
///
/// Each pill sits at x 10..110; pixel (11, y) is 18.5 px from the left arc's center (30, y + 0.5): inside.
#[test]
fn oversized_radii_fit_their_box() {
    let mut h = VisualRig::new(UVec2::new(120, 160));
    let image = h
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |canvas| {
                for (y, r) in [(10.0, 30.0), (60.0, 9999.0)] {
                    canvas.ui().add_shape(
                        Shape::rect().at(Rect::new(10.0, y, 100.0, 40.0)).corners(r),
                        RgbaF32::WHITE,
                    );
                }
                canvas.at((10.0, 110.0), |ui| {
                    Panel::zstack()
                        .id_salt("clip")
                        .size((100.0, 40.0))
                        .chrome(Chrome::rounded(RgbaF32::TRANSPARENT, 9999.0))
                        .clip(ClipMode::Rounded)
                        .show(ui, |ui| {
                            Block::new()
                                .id_salt("clipped")
                                .size(SizeSpec::FILL)
                                .chrome(Chrome::new(RgbaF32::WHITE))
                                .show(ui);
                        })
                });
            });
        })
        .image;
    let lit = |x: u32, y: u32| image.texel(UVec2::new(x, y)).r > 200;
    let dark = |x: u32, y: u32| image.texel(UVec2::new(x, y)).r < 40;
    for (label, mid) in [
        ("corners(30)", 29),
        ("corners(9999)", 79),
        ("clip corners(9999)", 129),
    ] {
        assert!(lit(11, mid), "{label}: the pill's left end");
        assert!(lit(108, mid), "{label}: the pill's right end");
        assert!(lit(60, mid), "{label}: the middle");
        assert!(dark(11, mid - 18), "{label}: outside the top-left arc");
    }
}
