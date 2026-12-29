//! A texture a widget computes, over a recorder with no device.

use std::num::NonZeroU32;

use glam::UVec2;
use palantir_core::parts::{ImageToken, TextureLimit, WindowParts};
use palantir_core::suite_internals::panic_probe;
use palantir_core::widget::TexelSurface;
use palantir_core::{Image, SrgbaU8};
use palantir_host::Harness;

const RED: SrgbaU8 = SrgbaU8::rgb(255, 0, 0);
const BLUE: SrgbaU8 = SrgbaU8::rgb(0, 0, 255);

const PLAIN: fn(&SrgbaU8, &mut Image) = |&color, image| image.texels_mut().fill(color);

#[test]
fn a_surface_keeps_its_texels_and_its_handle_until_it_resizes() {
    let h = Harness::mono(UVec2::new(8, 8));
    let mut surface = TexelSurface::default();
    let size = UVec2::new(2, 3);
    let first = surface.fill(h.ui(), size, RED, PLAIN).clone();
    let texels = surface.filled_image().unwrap().texels().as_ptr();
    assert_eq!(ImageToken::of(&first).generation(), 0);
    let reused = surface.fill(h.ui(), size, RED, |_, _| {
        panic!("a surface whose key stands fills nothing");
    });
    assert_eq!(ImageToken::of(reused).id(), ImageToken::of(&first).id());
    assert_eq!(ImageToken::of(reused).generation(), 0);

    let updated = ImageToken::of(surface.fill(h.ui(), size, BLUE, PLAIN)).id();
    assert_eq!(updated, ImageToken::of(&first).id());
    assert_eq!(ImageToken::of(&first).generation(), 1);
    let image = surface.filled_image().unwrap();
    assert_eq!(image.texels().as_ptr(), texels);
    assert_eq!(image.texels(), &[BLUE; 6]);

    let turned = UVec2::new(3, 2);
    let resized = surface.fill(h.ui(), turned, RED, PLAIN).clone();
    assert_ne!(ImageToken::of(&resized).id(), ImageToken::of(&first).id());
    assert_eq!(resized.size(), turned);
    assert_eq!(ImageToken::of(&resized).generation(), 0);
    assert_eq!(surface.filled_image().unwrap().texels(), &[RED; 6]);
}

/// Each axis stands in `1..=` the device's limit, 4 here: a size past it, and one of no texel.
#[test]
fn a_surface_is_held_to_the_device_limit() {
    let h = Harness::mono(UVec2::new(8, 8));
    let limit = TextureLimit::from_device(NonZeroU32::new(4).unwrap());
    WindowParts::of(&h.ui().window)
        .resources
        .attach_device(limit);
    let mut surface = TexelSurface::default();
    for (asked, held) in [((9, 2), (4, 2)), ((0, 4), (1, 4)), ((3, 5), (3, 4))] {
        let handle = surface.fill(h.ui(), UVec2::from(asked), RED, PLAIN);
        assert_eq!(handle.size(), UVec2::from(held), "{asked:?}");
    }
}

/// The first fill of a texture, and one that writes it over.
#[test]
fn a_fill_that_swaps_its_image_panics() {
    let h = Harness::mono(UVec2::new(8, 8));
    for filled in [false, true] {
        let mut surface = TexelSurface::default();
        if filled {
            surface.fill(h.ui(), UVec2::new(2, 2), RED, PLAIN);
        }
        panic_probe::assert_panics_with("a fill keeps the size of its image", || {
            surface.fill(h.ui(), UVec2::new(2, 2), BLUE, |_, image| {
                *image = Image::blank(UVec2::ONE);
            });
        });
    }
}
