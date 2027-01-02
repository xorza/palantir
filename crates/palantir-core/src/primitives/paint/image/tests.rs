use crate::internals::panic_probe;
use crate::internals::seeded_rng::SeededRng;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
#[cfg(feature = "png")]
use crate::primitives::paint::image::error::DecodePngError;
use crate::primitives::paint::image::error::ImageDataError;
use crate::primitives::paint::image::image_placement::ImagePlacement;
use crate::primitives::paint::image::{Image, fitted_size};
use glam::{UVec2, Vec2};
#[cfg(feature = "png")]
use png::chunk;
use std::num::NonZeroU32;

/// A 100×50 image in a 200×200 rect, per fit:
/// - `Fill`: the full rect (stretched).
/// - `Contain`: scale min(2, 4) = 2 → 200×100, centered.
/// - `Cover`: scale max(2, 4) = 4 → 400×200, painted 200×200 over the centered half of the width:
///   `uv_size.x = 0.5`, `uv_min.x = 0.25`.
/// - `Natural`: intrinsic 100×50, centered; 300×100 crops to the middle 200 of its 300, so
///   `uv_size.x = 2/3`, `uv_min.x = 1/6`, on one axis alone.
/// - `Tile`: raw UV, full rect.
/// - `TileSize` 12×10: the full rect, on 162×14 px 162 / 12 = 13.5 by 14 / 10 = 1.4 repeats from
///   its top left.
#[test]
fn image_fit_modes_resolve_to_expected_rects_and_uv() {
    let base = Rect::new(0.0, 0.0, 200.0, 200.0);
    let image = Size::new(100.0, 50.0);
    let tile = ImagePlacement::Tile {
        offset: Vec2::new(0.5, 0.25),
        scale: Vec2::new(3.0, 2.0),
    };
    let rows = [
        (
            ImagePlacement::Fit(Fit::Fill),
            image,
            base,
            Vec2::ZERO,
            Vec2::ONE,
        ),
        (
            ImagePlacement::Fit(Fit::Contain),
            image,
            Rect::new(0.0, 50.0, 200.0, 100.0),
            Vec2::ZERO,
            Vec2::ONE,
        ),
        (
            ImagePlacement::Fit(Fit::Cover),
            image,
            base,
            Vec2::new(0.25, 0.0),
            Vec2::new(0.5, 1.0),
        ),
        (
            ImagePlacement::Fit(Fit::Natural),
            image,
            Rect::new(50.0, 75.0, 100.0, 50.0),
            Vec2::ZERO,
            Vec2::ONE,
        ),
        (
            ImagePlacement::Fit(Fit::Natural),
            Size::new(300.0, 100.0),
            Rect::new(0.0, 50.0, 200.0, 100.0),
            Vec2::new((1.0 - 200.0 / 300.0) * 0.5, 0.0),
            Vec2::new(200.0 / 300.0, 1.0),
        ),
        (tile, image, base, Vec2::new(0.5, 0.25), Vec2::new(3.0, 2.0)),
        (
            ImagePlacement::Fit(Fit::Contain),
            Size::ZERO,
            base,
            Vec2::ZERO,
            Vec2::ONE,
        ),
    ];
    for (fit, intrinsic, rect, uv_min, uv_size) in rows {
        let got = fit.resolve(base, intrinsic);
        assert_eq!(
            (got.rect, got.uv_min, got.uv_size),
            (rect, uv_min, uv_size),
            "{fit:?} over {intrinsic:?}",
        );
    }

    let bar = Rect::new(5.0, 7.0, 162.0, 14.0);
    let tile_size = ImagePlacement::TileSize {
        size: Vec2::new(12.0, 10.0),
    };
    let got = tile_size.resolve(bar, image);
    assert_eq!(
        (got.rect, got.uv_min, got.uv_size),
        (bar, Vec2::ZERO, Vec2::new(13.5, 1.4))
    );
}

#[test]
fn image_stores_valid_rgba8_dimensions_and_pixels() {
    let pixels = vec![255, 0, 0, 255, 0, 255, 0, 128];
    let image = Image::from_srgba8(UVec2::new(2, 1), pixels.clone()).unwrap();
    assert_eq!(image.size(), UVec2::new(2, 1));
    assert_eq!(image.pixels, pixels);
    assert_eq!(
        image.as_srgba8(),
        pixels,
        "the bytes go out as they came in"
    );
    assert_eq!(image.texels()[1], SrgbaU8::new(0, 255, 0, 128));

    let blank = Image::blank(UVec2::new(2, 3));
    assert_eq!(blank.size(), UVec2::new(2, 3));
    assert_eq!(blank.pixels, vec![0; 24]);
}

#[test]
fn fill_with_visits_every_texel_in_row_major_order() {
    let mut image = Image::blank(UVec2::new(3, 2));
    let mut visited = 0;
    image.fill_with(|at| {
        let texel = SrgbaU8::rgb(at.x as u8, at.y as u8, visited);
        visited += 1;
        texel
    });
    assert_eq!(visited, 6);
    assert_eq!(
        image.texels(),
        &[
            SrgbaU8::rgb(0, 0, 0),
            SrgbaU8::rgb(1, 0, 1),
            SrgbaU8::rgb(2, 0, 2),
            SrgbaU8::rgb(0, 1, 3),
            SrgbaU8::rgb(1, 1, 4),
            SrgbaU8::rgb(2, 1, 5),
        ]
    );
}

#[test]
fn repeat_row_copies_one_row_into_the_others() {
    for rows in [1, 3] {
        for source in 0..rows {
            let mut image = Image::blank(UVec2::new(2, rows));
            let row = [SrgbaU8::rgb(1, 2, 3), SrgbaU8::rgb(4, 5, 6)];
            image.row_mut(source).copy_from_slice(&row);
            image.repeat_row(source);
            assert_eq!(image.texels(), row.repeat(rows as usize));
        }
    }
}

/// Debug-only: release panics on the out-of-range copy from the slice, not the named row.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "row 3 of 3")]
fn repeat_row_rejects_a_row_outside_the_image() {
    Image::blank(UVec2::new(2, 3)).repeat_row(3);
}

#[test]
fn image_rejects_invalid_rgba8_dimensions_and_lengths() {
    #[derive(Debug)]
    struct Case {
        width: u32,
        height: u32,
        len: usize,
    }

    let cases = [
        Case {
            width: 0,
            height: 1,
            len: 0,
        },
        Case {
            width: 1,
            height: 0,
            len: 0,
        },
        Case {
            width: u32::MAX,
            height: u32::MAX,
            len: 0,
        },
        Case {
            width: 2,
            height: 2,
            len: 15,
        },
    ];

    let expected = [
        ImageDataError::ZeroSize {
            size: UVec2::new(0, 1),
        },
        ImageDataError::ZeroSize {
            size: UVec2::new(1, 0),
        },
        ImageDataError::LengthOverflow {
            size: UVec2::new(u32::MAX, u32::MAX),
        },
        ImageDataError::LengthMismatch {
            size: UVec2::new(2, 2),
            expected: 16,
            actual: 15,
        },
    ];
    for (case, expected) in cases.into_iter().zip(expected) {
        assert_eq!(
            Image::from_srgba8(UVec2::new(case.width, case.height), vec![0; case.len]),
            Err(expected),
            "{case:?}",
        );
    }
    assert_eq!(
        expected[3].to_string(),
        "RGBA8 byte length 15 does not match 2x2x4 = 16"
    );
}

/// A 4 × 2 image of black and white columns, black first, fits a `max_side` of 2 as 2 × 1. The
/// tent, widened by 2, weighs the columns at its center 3/4 each and the next ones out 1/4, over
/// the columns the image has: the left texel holds 3/4 white of 7/4, the right one 1/4 + 3/4 of
/// 7/4. In linear light that is 3/7 and 4/7, which sRGB encodes as 175 and 199; a mean of the
/// encoded bytes would give 109 and 146. An image that fits comes back as it is.
#[test]
fn a_fitted_image_averages_in_linear_light() {
    let mut image = Image::blank(UVec2::new(4, 2));
    image.fill_with(|at| {
        let v = if at.x % 2 == 0 { 0 } else { 255 };
        SrgbaU8 {
            r: v,
            g: v,
            b: v,
            a: 255,
        }
    });
    let fitted = image.fitted(NonZeroU32::new(2).unwrap());
    assert_eq!(fitted.size(), UVec2::new(2, 1));
    let grey = |v: u8| SrgbaU8 {
        r: v,
        g: v,
        b: v,
        a: 255,
    };
    assert_eq!(fitted.texels(), [grey(175), grey(199)]);
    assert_eq!(image.fitted(NonZeroU32::new(4).unwrap()), image);
}

/// Color averages premultiplied: a transparent texel's color weighs nothing, so a 2 × 1 image of
/// opaque red beside transparent green fits to 1 × 1 as red at half alpha, not a red-green blend.
#[test]
fn a_fitted_image_weighs_color_by_alpha() {
    let mut image = Image::blank(UVec2::new(2, 1));
    image.texels_mut().copy_from_slice(&[
        SrgbaU8 {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        },
        SrgbaU8 {
            r: 0,
            g: 255,
            b: 0,
            a: 0,
        },
    ]);
    assert_eq!(
        image.fitted(NonZeroU32::MIN).texels(),
        [SrgbaU8 {
            r: 255,
            g: 0,
            b: 0,
            a: 128,
        }]
    );
}

/// A fit keeps a size that fits, and scales one that does not so that its longer side is the
/// limit: 1000 of 1600 at 800 is 500, and 3 of 1001 at 10 rounds to 0.03, which keeps 1. Odd
/// sides round to the nearest: 999 of 1998 at 1000 is 499.5, which rounds up.
#[test]
fn a_fit_rounds_each_side_and_keeps_one_texel() {
    for (size, max_side, fitted) in [
        ([5, 5], 5, [5, 5]),
        ([1600, 1000], 800, [800, 500]),
        ([1000, 1600], 800, [500, 800]),
        ([1001, 3], 10, [10, 1]),
        ([1998, 999], 1000, [1000, 500]),
    ] {
        assert_eq!(
            fitted_size(UVec2::from(size), max_side),
            UVec2::from(fitted),
            "{size:?} at {max_side}"
        );
    }
}

/// The row-by-row fit holds the whole-image two-pass one bit for bit, every channel of every
/// texel, on pseudo-random texels with varied alpha: wide (37 × 23 to 10 × 6), tall (23 × 37),
/// and at a ratio near one (12 × 9 to 11 × 8), where the ring is shallowest.
#[test]
fn a_fit_row_by_row_matches_the_whole_image_two_pass() {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::paint::image::{tent_taps, weighed};

    /// The fit as two passes over whole-image buffers: every row filtered across, then down.
    fn two_pass(image: &Image, max_side: u32) -> Vec<SrgbaU8> {
        let size = image.fitted(NonZeroU32::new(max_side).unwrap()).size();
        let (from_w, from_h) = (image.size().x as usize, image.size().y as usize);
        let (to_w, to_h) = (size.x as usize, size.y as usize);
        let linear: Vec<[f32; 4]> = image
            .texels()
            .iter()
            .map(|texel| {
                let RgbaF32 { r, g, b, a } = RgbaF32::from_srgba8(*texel);
                [r * a, g * a, b * a, a]
            })
            .collect();
        let mut rows = vec![[0.0; 4]; to_w * from_h];
        let mut taps = Vec::new();
        for x in 0..to_w {
            tent_taps(x, from_w, to_w, &mut taps);
            for y in 0..from_h {
                rows[y * to_w + x] = weighed(&taps, |i| linear[y * from_w + i]);
            }
        }
        let mut out = Vec::new();
        for y in 0..to_h {
            tent_taps(y, from_h, to_h, &mut taps);
            for x in 0..to_w {
                let [r, g, b, a] = weighed(&taps, |i| rows[i * to_w + x]);
                let straight = if a > 0.0 { a.recip() } else { 0.0 };
                out.push(RgbaF32::new(r * straight, g * straight, b * straight, a).to_srgba8());
            }
        }
        out
    }

    let mut rng = SeededRng::new(0x9e37_79b9);
    for (size, max_side) in [
        (UVec2::new(37, 23), 10),
        (UVec2::new(23, 37), 10),
        (UVec2::new(12, 9), 11),
    ] {
        let mut image = Image::blank(size);
        image.fill_with(|_| {
            let [r, g, b, a] = (rng.next() as u32).to_le_bytes();
            SrgbaU8 { r, g, b, a }
        });
        assert_eq!(
            image.fitted(NonZeroU32::new(max_side).unwrap()).texels(),
            two_pass(&image, max_side),
            "{size}"
        );
    }
}

/// `texel` reads row-major, column then row; `magnified` repeats each texel into a block of the
/// factor's side, 2 × 1 at 3 becoming 6 × 3; a texel past the size panics.
#[test]
fn a_texel_reads_by_position_and_magnifies_into_a_block() {
    let (red, blue) = (SrgbaU8::rgb(255, 0, 0), SrgbaU8::rgb(0, 0, 255));
    let mut image = Image::blank(UVec2::new(2, 1));
    image.texels_mut().copy_from_slice(&[red, blue]);
    assert_eq!(image.texel(UVec2::new(0, 0)), red);
    assert_eq!(image.texel(UVec2::new(1, 0)), blue);

    let big = image.magnified(NonZeroU32::new(3).unwrap());
    assert_eq!(big.size(), UVec2::new(6, 3));
    for y in 0..3 {
        for x in 0..6 {
            let want = if x < 3 { red } else { blue };
            assert_eq!(big.texel(UVec2::new(x, y)), want, "({x}, {y})");
        }
    }
    assert_eq!(image.magnified(NonZeroU32::MIN), image);
    panic_probe::assert_panics_with("lies outside", || image.texel(UVec2::new(2, 0)));
}

#[cfg(feature = "png")]
#[test]
fn an_image_round_trips_through_png() {
    let mut image = Image::blank(UVec2::new(3, 2));
    image.fill_with(|at| SrgbaU8::new(at.x as u8 * 80, at.y as u8 * 120, 7, 200));
    let mut bytes = Vec::new();
    image.write_png(&mut bytes).unwrap();
    assert_eq!(Image::from_png(&bytes).unwrap(), image);
}

/// Each way a PNG fails is a case of its own: bytes of another kind, and a PNG cut in its texels or
/// of no width, whose header and its CRC the decoder reads.
#[cfg(feature = "png")]
#[test]
fn a_png_that_does_not_decode_says_why() {
    assert!(matches!(
        Image::from_png(b"not a png"),
        Err(DecodePngError::NotPng)
    ));
    let mut bytes = Vec::new();
    Image::blank(UVec2::new(3, 2))
        .write_png(&mut bytes)
        .unwrap();
    let cut = &bytes[..bytes.len() / 2];
    assert!(matches!(
        Image::from_png(cut),
        Err(DecodePngError::Broken(_))
    ));
    // The width, the first four bytes of the header chunk's data, at 8 + 4 + 4.
    bytes[16..20].fill(0);
    assert!(matches!(
        Image::from_png(&bytes),
        Err(DecodePngError::Broken(_))
    ));
}

/// A writer whose flush fails, as a buffered file does when its last block finds the disk full.
#[cfg(feature = "png")]
#[derive(Debug)]
struct FailingFlush;

#[cfg(feature = "png")]
impl std::io::Write for FailingFlush {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("flush failed"))
    }
}

/// Writing a PNG flushes its writer, so a buffered file's last block fails the write.
#[cfg(feature = "png")]
#[test]
fn writing_a_png_reports_the_flush_that_fails() {
    let error = Image::blank(UVec2::ONE)
        .write_png(FailingFlush)
        .unwrap_err();
    assert_eq!(error.to_string(), "flush failed");
}

/// A crop holds the region's texels, each enumerated with where it lies in the crop, row by row:
/// the 3 × 2 at (1, 1) of a 4 × 3 whose texel at (x, y) is `(x, y, 9, 255)` holds the texels of
/// (1, 1), (2, 1), (3, 1), (1, 2), (2, 2) and (3, 2), at (0, 0) through (2, 1). A width unlike its
/// height shows a row break at the width, and the offset shows on both axes.
#[test]
fn a_crop_enumerates_its_regions_texels_where_they_lie() {
    let mut image = Image::blank(UVec2::new(4, 3));
    image.fill_with(|at| SrgbaU8::new(at.x as u8, at.y as u8, 9, 255));
    let crop = image.cropped(UVec2::new(1, 1), UVec2::new(3, 2));
    assert_eq!(crop.size(), UVec2::new(3, 2));
    let texels: Vec<(UVec2, SrgbaU8)> = crop.enumerate_texels().collect();
    assert_eq!(
        texels,
        [
            (UVec2::new(0, 0), SrgbaU8::rgb(1, 1, 9)),
            (UVec2::new(1, 0), SrgbaU8::rgb(2, 1, 9)),
            (UVec2::new(2, 0), SrgbaU8::rgb(3, 1, 9)),
            (UVec2::new(0, 1), SrgbaU8::rgb(1, 2, 9)),
            (UVec2::new(1, 1), SrgbaU8::rgb(2, 2, 9)),
            (UVec2::new(2, 1), SrgbaU8::rgb(3, 2, 9)),
        ]
    );
    panic_probe::assert_panics_with("lies outside", || {
        image.cropped(UVec2::new(2, 1), UVec2::new(3, 2))
    });
}

/// A side past `u32` is refused rather than wrapped: `3 · 1431655766 = 2^32 + 2`.
#[test]
fn a_magnified_side_past_u32_is_refused() {
    let factor = NonZeroU32::new(1_431_655_766).unwrap();
    panic_probe::assert_panics_with("3x1 magnified 1431655766 times", || {
        Image::blank(UVec2::new(3, 1)).magnified(factor)
    });
}

/// A size of no texel and a row past the last are refused at the caller's line.
#[test]
fn a_bad_size_or_row_is_refused_at_the_caller() {
    let mut image = Image::blank(UVec2::new(3, 2));
    let empty = UVec2::new(0, 2);
    let line = line!() + 1;
    let site = panic_probe::panic_site("non-zero, got 0x2", || Image::blank(empty));
    assert_eq!(site, format!("{}:{line}", file!()));
    let line = line!() + 1;
    let site = panic_probe::panic_site("row 2 of 2", || image.row_mut(2).fill(SrgbaU8::default()));
    assert_eq!(site, format!("{}:{line}", file!()));
    let line = line!() + 1;
    let site = panic_probe::panic_site("row 2 of 2", || image.repeat_row(2));
    assert_eq!(site, format!("{}:{line}", file!()));
}

/// A file whose texels take more than 512 MiB is refused by its header:
/// `11586² · 4 = 536 941 584`, past `2^29 = 536 870 912`.
#[cfg(feature = "png")]
#[test]
fn a_png_past_the_limit_is_refused() {
    let mut header = Vec::new();
    drop(
        png::Encoder::new(&mut header, 11_586, 11_586)
            .write_header()
            .unwrap(),
    );
    assert!(matches!(
        Image::from_png(&header),
        Err(DecodePngError::TooLarge)
    ));

    // One texel, and a text chunk past the decoder's 64 MiB for metadata.
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let text = vec![b'a'; 65 << 20];
    writer.write_chunk(chunk::tEXt, &text).unwrap();
    writer.write_image_data(&[0; 4]).unwrap();
    writer.finish().unwrap();
    assert!(matches!(
        Image::from_png(&bytes),
        Err(DecodePngError::TooLarge)
    ));
}

/// The texture is sRGB-encoded (as `Rgba8UnormSrgb` decodes on sample); linear bytes would paint
/// far too bright. A texel at `s = 0.25, v = 0.5` on hue 0 has HSV `R = v`, `G = B = v(1 - s)` as
/// encoded components 0.5 and 0.375, so 128 and 96 (188 and 166 if read as linear).
#[test]
fn a_plane_is_srgb_encoded() {
    let mut image = Image::blank(UVec2::new(2, 3));
    image.fill_color_plane(ColorModel::Hsv, 0.0);
    assert_eq!(image.texels()[2], SrgbaU8::rgb(128, 96, 96));
}

/// The plane solves each column once and skips the decode and encode of HSV, and still writes
/// the bytes of `ColorCoords::to_color` at every texel's center: both models, hues on either
/// side of a sector edge, past a turn and of no turn, and widths that leave a partial column
/// block.
#[test]
fn a_plane_matches_the_color_of_every_texel() {
    for model in ColorModel::ALL {
        for hue in [0.0, 0.1, 1.0 / 6.0, 0.62, 0.999, 1.25, f32::NAN] {
            for size in [UVec2::new(1, 1), UVec2::new(16, 3), UVec2::new(37, 23)] {
                let mut image = Image::blank(size);
                image.fill_color_plane(model, hue);
                let mut expected = Image::blank(size);
                expected.fill_with(|at| {
                    let share = (at.as_vec2() + 0.5) / size.as_vec2();
                    ColorCoords::new(model, hue, share.x, 1.0 - share.y)
                        .to_color()
                        .to_srgba8()
                });
                assert_eq!(
                    image.texels(),
                    expected.texels(),
                    "{model:?} at hue {hue}, {size}"
                );
            }
        }
    }
}
