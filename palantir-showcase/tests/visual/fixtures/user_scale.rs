//! The app's scale against the platform's: the render path sees only their product, and a larger product paints larger. Neither fixture holds a golden; each asserts a relation between two renders.

use palantir::Image;
use palantir::glam::UVec2;
use palantir::internals::Ui;
use palantir::{
    Block, Chrome, Configure, Panel, RgbaF32, SizeSpec, Sizing, SrgbaU8, SystemScale, UserScale,
};

use crate::goldens;
use crate::visual_rig::VisualRig;

const SURFACE: UVec2 = UVec2::new(200, 160);

/// A 40×24 logical block flush against the top-left corner, so painted rows and columns are the logical size times the scale factor.
fn block(ui: &mut Ui) {
    Panel::vstack()
        .id_salt("root")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            Block::new()
                .id_salt("block")
                .size((Sizing::fixed(40.0), Sizing::fixed(24.0)))
                .chrome(Chrome::new(RgbaF32::WHITE))
                .show(ui);
        });
}

/// How far the painted region reaches from the corner. `bg` is read from an empty render on the same pipeline, so it is the exact bytes of an unpainted pixel.
fn painted_extent(image: &Image, bg: SrgbaU8) -> UVec2 {
    let mut extent = UVec2::ZERO;
    for (UVec2 { x, y }, pixel) in image.enumerate_texels() {
        if pixel != bg {
            extent = extent.max(UVec2::new(x + 1, y + 1));
        }
    }
    extent
}

/// The two scale halves are interchangeable: dpr 2 with no user scale paints the same pixels as dpr 1 at 200%, which lets user scale reuse the hi-dpi path.
#[test]
fn the_two_halves_of_the_scale_factor_are_interchangeable() {
    let mut h = VisualRig::new(SURFACE);

    let system = h.scale(SystemScale::new(2.0).unwrap()).frame(block).image;
    h.host
        .edit_settings(|settings| settings.user_scale = UserScale::new(2.0).unwrap());
    let user = h.scale(SystemScale::ONE).frame(block).image;

    goldens::assert_same("user_scale_halves", &user, &system);
}

/// Scaling up paints up: 40×24 physical at 100%, 80×48 at 200%.
#[test]
fn a_larger_user_scale_paints_a_larger_block() {
    let mut h = VisualRig::new(SURFACE);
    // Read back, not converted: `DARK_BG` is linear and the target sRGB, so use what an empty render says.
    let bg = {
        let empty = h.frame(|_: &mut Ui| {}).image;
        empty.texel(UVec2::new(SURFACE.x - 1, SURFACE.y - 1))
    };

    let plain = h.frame(block).image;
    assert_eq!(painted_extent(&plain, bg), UVec2::new(40, 24));

    h.host
        .edit_settings(|settings| settings.user_scale = UserScale::new(2.0).unwrap());
    let doubled = h.frame(block).image;
    assert_eq!(painted_extent(&doubled, bg), UVec2::new(80, 48));
}
