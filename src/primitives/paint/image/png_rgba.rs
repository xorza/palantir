//! PNG to and from straight sRGB RGBA8, through the `png` crate: an [`Image`](super::Image)'s file
//! and a color glyph's embedded bitmap. Refused: the `image` crate, a decoder of every format
//! around the one codec palantir reads.

use glam::UVec2;
#[cfg(feature = "png")]
use png::Encoder;
use png::{BitDepth, ColorType, Decoder, Transformations};
use std::io::Cursor;
#[cfg(feature = "png")]
use std::io::Write;

/// Decode the PNG in `bytes` into `out`, which it clears first, as straight RGBA8, a gray image's
/// gray in each channel and an image without alpha opaque, sixteen bits a channel cut to their
/// high byte; its size. An image of more than `max_bytes` so decoded is refused by its header,
/// before anything is allocated, as a header of a few bytes can name gigabytes.
pub(crate) fn decode(
    bytes: &[u8],
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<UVec2, png::DecodingError> {
    out.clear();
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(
        Transformations::EXPAND | Transformations::STRIP_16 | Transformations::ALPHA,
    );
    let header = decoder.read_header_info()?;
    let texels = u64::from(header.width) * u64::from(header.height);
    if texels > max_bytes as u64 / 4 {
        return Err(png::DecodingError::LimitsExceeded);
    }
    let mut reader = decoder.read_info()?;
    let len = reader
        .output_buffer_size()
        .ok_or(png::DecodingError::LimitsExceeded)?;
    out.resize(len, 0);
    let frame = reader.next_frame(out)?;
    out.truncate(frame.buffer_size());
    let size = UVec2::new(frame.width, frame.height);
    match frame.color_type {
        ColorType::Rgba => {}
        ColorType::GrayscaleAlpha => {
            // Widened in place from the back, so no pixel is read after it is overwritten.
            let pixels = out.len() / 2;
            out.resize(pixels * 4, 0);
            for at in (0..pixels).rev() {
                let (gray, alpha) = (out[at * 2], out[at * 2 + 1]);
                out[at * 4..at * 4 + 4].copy_from_slice(&[gray, gray, gray, alpha]);
            }
        }
        // `ALPHA` and `EXPAND` leave an 8-bit image with an alpha channel.
        ColorType::Rgb | ColorType::Grayscale | ColorType::Indexed => {
            unreachable!("the transformations add alpha to {:?}", frame.color_type)
        }
    }
    debug_assert_eq!(frame.bit_depth, BitDepth::Eight);
    debug_assert_eq!(out.len(), size.x as usize * size.y as usize * 4);
    Ok(size)
}

#[cfg(feature = "png")]
pub(crate) fn encode(
    pixels: &[u8],
    size: UVec2,
    out: impl Write,
) -> Result<(), png::EncodingError> {
    let mut encoder = Encoder::new(out, size.x, size.y);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use crate::primitives::paint::image::png_rgba;
    use glam::UVec2;
    use png::{BitDepth, ColorType, DecodingError, Encoder};

    fn png_of(color: ColorType, depth: BitDepth, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        bytes
    }

    /// Every color type decodes to straight RGBA8: RGBA as it is, RGB opaque, gray and gray with
    /// alpha into each channel, sixteen-bit channels to their high byte; bytes that are no PNG are
    /// refused; RGBA encodes and decodes back to its bytes.
    #[test]
    fn every_color_type_decodes_to_rgba8() {
        let mut out = Vec::new();
        let decoded = |png: Vec<u8>, out: &mut Vec<u8>| {
            assert_eq!(png_rgba::decode(&png, out, 8).unwrap(), UVec2::new(2, 1));
            out.clone()
        };
        let rgba = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(
            decoded(png_of(ColorType::Rgba, BitDepth::Eight, &rgba), &mut out),
            rgba
        );
        assert_eq!(
            decoded(
                png_of(ColorType::Rgb, BitDepth::Eight, &[1, 2, 3, 4, 5, 6]),
                &mut out
            ),
            [1, 2, 3, 255, 4, 5, 6, 255]
        );
        assert_eq!(
            decoded(
                png_of(ColorType::Grayscale, BitDepth::Eight, &[9, 200]),
                &mut out
            ),
            [9, 9, 9, 255, 200, 200, 200, 255]
        );
        assert_eq!(
            decoded(
                png_of(
                    ColorType::GrayscaleAlpha,
                    BitDepth::Eight,
                    &[9, 10, 200, 20]
                ),
                &mut out
            ),
            [9, 9, 9, 10, 200, 200, 200, 20]
        );
        // 0x1234 and 0xABCD keep 0x12 and 0xAB.
        assert_eq!(
            decoded(
                png_of(
                    ColorType::Grayscale,
                    BitDepth::Sixteen,
                    &[0x12, 0x34, 0xAB, 0xCD]
                ),
                &mut out
            ),
            [0x12, 0x12, 0x12, 255, 0xAB, 0xAB, 0xAB, 255]
        );

        assert!(png_rgba::decode(b"not a png", &mut out, 8).is_err());
        #[cfg(feature = "png")]
        {
            let mut bytes = Vec::new();
            png_rgba::encode(&rgba, UVec2::new(2, 1), &mut bytes).unwrap();
            assert_eq!(decoded(bytes, &mut out), rgba, "an encode decodes back");
        }
    }

    /// An image past the bound is refused by its header alone, with nothing allocated: 60000 x
    /// 60000 at 4 bytes a texel is 14.4 GB, of a file with no texel. 2 x 1 gray texels are 8 bytes
    /// as RGBA8, which a bound of 8 takes and one of 7 refuses.
    #[test]
    fn an_image_past_the_bound_is_refused_by_its_header() {
        let mut header = Vec::new();
        drop(
            Encoder::new(&mut header, 60_000, 60_000)
                .write_header()
                .unwrap(),
        );
        let mut out = Vec::new();
        assert!(matches!(
            png_rgba::decode(&header, &mut out, 512 << 20),
            Err(DecodingError::LimitsExceeded)
        ));
        assert_eq!(out.capacity(), 0);

        let gray = png_of(ColorType::Grayscale, BitDepth::Eight, &[9, 200]);
        assert!(matches!(
            png_rgba::decode(&gray, &mut out, 7),
            Err(DecodingError::LimitsExceeded)
        ));
        assert_eq!(
            png_rgba::decode(&gray, &mut out, 8).unwrap(),
            UVec2::new(2, 1)
        );
    }
}
