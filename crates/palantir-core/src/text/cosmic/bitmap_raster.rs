//! [`BitmapRaster`]: a color glyph's embedded bitmap, an `sbix` or `CBDT` strike's PNG or BGRA,
//! decoded and scaled from its strike's size to the size it draws at.

use crate::primitives::math::num::unit_to_u8;
use crate::primitives::paint::image::png_rgba;
use crate::text::cosmic::coverage_raster::{Placement, RasterFit};
use glam::UVec2;
use skrifa::bitmap::{BitmapData, BitmapGlyph, Origin};

/// Mitchell–Netravali parameters `B = C = 1/3`, as its authors recommend and swash scales strikes.
const MITCHELL_B: f32 = 1.0 / 3.0;
const MITCHELL_C: f32 = 1.0 / 3.0;

/// The most a strike's bitmap decodes to, 2048 px a side: past every font's, whose largest strikes
/// are a few hundred, and small enough that a broken font costs no memory that shows.
const MAX_STRIKE_BYTES: usize = 4 * 2048 * 2048;

/// Decoded strike pixels and the filter's intermediate rows, kept between glyphs.
#[derive(Debug, Default)]
pub(super) struct BitmapRaster {
    /// The strike's bitmap as straight sRGB RGBA8, used as is at the strike's own size.
    decoded: Vec<u8>,
    /// [`Self::decoded`] premultiplied in `0..=1`; a straight image would fringe the filter with
    /// the color of its transparent pixels.
    source: Vec<f32>,
    /// The horizontal pass: the target's width by the source's height, premultiplied.
    rows: Vec<f32>,
    taps: Vec<Tap>,
    /// Each target pixel's run of [`Self::taps`], with a trailing end.
    tap_starts: Vec<usize>,
}

/// What a strike's bitmap is drawn to.
#[derive(Clone, Copy, Debug)]
pub(super) struct StrikeTarget {
    /// Scales an `sbix` glyph's outline bearings.
    pub(super) units_per_em: u16,
    pub(super) ppem: f32,
    /// The longest edge its caller has room for.
    pub(super) edge_max: u32,
}

#[derive(Clone, Copy, Debug)]
struct Tap {
    at: usize,
    weight: f32,
}

impl BitmapRaster {
    /// Draws `bitmap` to `target` into `out` (cleared first) as straight sRGB RGBA8 and returns its
    /// placement against the pen: nothing where the data does not decode or holds no color.
    #[expect(
        clippy::cast_sign_loss,
        reason = "a decoded size and a positive scale make a non-negative product"
    )]
    pub(super) fn render(
        &mut self,
        bitmap: &BitmapGlyph<'_>,
        target: StrikeTarget,
        out: &mut Vec<u8>,
    ) -> RasterFit {
        let StrikeTarget {
            units_per_em,
            ppem,
            edge_max,
        } = target;
        out.clear();
        let Some(size) = self.decode(bitmap).filter(|size| size.min_element() > 0) else {
            return RasterFit::Nothing;
        };
        let (width, height) = (size.x, size.y);
        let strike_ppem = bitmap.ppem_y;
        if !(strike_ppem > 0.0 && ppem > 0.0) || units_per_em == 0 {
            return RasterFit::Nothing;
        }
        let scale = ppem / strike_ppem;
        let scaled = |n: u32| ((n as f32 * scale).round() as u32).max(1);
        let (target_w, target_h) = (scaled(width), scaled(height));
        if target_w.max(target_h) > edge_max {
            return RasterFit::Oversized(UVec2::new(target_w, target_h));
        }
        // Bearings in strike pixels: `sbix` sits by its outline's left side bearing and its box's
        // bottom (font units), then its own offset; `CBDT` by its top-left bearing alone, as
        // Skia's fontations port places both.
        let font_to_strike = strike_ppem / f32::from(units_per_em);
        let left = bitmap.bearing_x * font_to_strike + bitmap.inner_bearing_x;
        let top = match bitmap.placement_origin {
            Origin::BottomLeft => {
                bitmap.bearing_y * font_to_strike + bitmap.inner_bearing_y + height as f32
            }
            Origin::TopLeft => bitmap.bearing_y * font_to_strike + bitmap.inner_bearing_y,
        };
        let placement = Placement {
            left: (left * scale).round() as i32,
            top: (top * scale).round() as i32,
            width: target_w,
            height: target_h,
        };
        if target_w == width && target_h == height {
            out.extend_from_slice(&self.decoded);
        } else {
            self.resample([width, height], [target_w, target_h], out);
        }
        RasterFit::Placed(placement)
    }

    /// Decodes `bitmap` into [`Self::decoded`] and returns its size; `None` for data that does
    /// not decode, a BGRA block of another size than the glyph's, or a mask.
    fn decode(&mut self, bitmap: &BitmapGlyph<'_>) -> Option<UVec2> {
        self.decoded.clear();
        match bitmap.data {
            BitmapData::Png(bytes) => {
                png_rgba::decode(bytes, &mut self.decoded, MAX_STRIKE_BYTES).ok()
            }
            // Premultiplied BGRA, reordered to RGBA and divided by its alpha.
            BitmapData::Bgra(bytes) => {
                let size = UVec2::new(bitmap.width, bitmap.height);
                if bytes.len() != size.x as usize * size.y as usize * 4 {
                    return None;
                }
                self.decoded
                    .extend(bytes.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, a]| {
                        unpremultiply([r, g, b, a].map(|c| f32::from(c) / 255.0))
                    }));
                Some(size)
            }
            BitmapData::Mask(_) => None,
        }
    }

    /// Scales [`Self::decoded`] from `from` to `to` into `out` with the Mitchell filter, widened
    /// by the shrink so a downscale averages every source pixel it covers.
    fn resample(&mut self, from: [u32; 2], to: [u32; 2], out: &mut Vec<u8>) {
        let [src_w, src_h] = from.map(|n| n as usize);
        let [dst_w, dst_h] = to.map(|n| n as usize);
        self.source.clear();
        self.source.extend(
            self.decoded
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|&[r, g, b, a]| {
                    let alpha = f32::from(a) / 255.0;
                    let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0 * alpha);
                    [r, g, b, alpha]
                }),
        );
        taps(src_w, dst_w, &mut self.taps, &mut self.tap_starts);
        self.rows.clear();
        self.rows.resize(dst_w * src_h * 4, 0.0);
        for row in 0..src_h {
            let src = &self.source[row * src_w * 4..(row + 1) * src_w * 4];
            let dst = &mut self.rows[row * dst_w * 4..(row + 1) * dst_w * 4];
            for (x, px) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                for tap in &self.taps[self.tap_starts[x]..self.tap_starts[x + 1]] {
                    for (c, v) in px.iter_mut().enumerate() {
                        *v += src[tap.at * 4 + c] * tap.weight;
                    }
                }
            }
        }
        taps(src_h, dst_h, &mut self.taps, &mut self.tap_starts);
        out.reserve_exact(dst_w * dst_h * 4);
        for y in 0..dst_h {
            for x in 0..dst_w {
                let mut premultiplied = [0.0f32; 4];
                for tap in &self.taps[self.tap_starts[y]..self.tap_starts[y + 1]] {
                    let px = &self.rows[(tap.at * dst_w + x) * 4..][..4];
                    for (v, &c) in premultiplied.iter_mut().zip(px) {
                        *v += c * tap.weight;
                    }
                }
                out.extend(unpremultiply(premultiplied));
            }
        }
    }
}

/// Fills `taps` with each of `to` target pixels' taps over `from` source pixels, run `i` spanning
/// `starts[i]..starts[i + 1]`: the Mitchell kernel at each source center, stretched by the
/// shrink, normalized to sum to one.
#[expect(
    clippy::cast_sign_loss,
    reason = "each source index is held at zero or more before the cast"
)]
fn taps(from: usize, to: usize, taps: &mut Vec<Tap>, starts: &mut Vec<usize>) {
    taps.clear();
    starts.clear();
    let scale = to as f32 / from as f32;
    let stretch = scale.recip().max(1.0);
    let support = 2.0 * stretch;
    for target in 0..to {
        starts.push(taps.len());
        let center = (target as f32 + 0.5) / scale - 0.5;
        let first = (center - support).ceil().max(0.0) as usize;
        let last = ((center + support).floor().max(0.0) as usize).min(from - 1);
        let run = taps.len();
        taps.extend((first..=last).map(|at| Tap {
            at,
            weight: mitchell((at as f32 - center) / stretch),
        }));
        // Every target center lies within half a pixel of a source center, where the kernel holds
        // at least 0.78 of its peak, so the sum is never near zero.
        let sum: f32 = taps[run..].iter().map(|tap| tap.weight).sum();
        debug_assert!(sum > 0.5, "taps of {sum} at {center}");
        for tap in &mut taps[run..] {
            tap.weight /= sum;
        }
    }
    starts.push(taps.len());
}

fn mitchell(x: f32) -> f32 {
    let (b, c) = (MITCHELL_B, MITCHELL_C);
    let x = x.abs();
    let x2 = x * x;
    let x3 = x2 * x;
    let weight = if x < 1.0 {
        (12.0 - 9.0 * b - 6.0 * c) * x3 + (-18.0 + 12.0 * b + 6.0 * c) * x2 + (6.0 - 2.0 * b)
    } else if x < 2.0 {
        (-b - 6.0 * c) * x3
            + (6.0 * b + 30.0 * c) * x2
            + (-12.0 * b - 48.0 * c) * x
            + (8.0 * b + 24.0 * c)
    } else {
        0.0
    };
    weight / 6.0
}

/// Premultiplied RGBA in `0..=1`, its overshoot clamped, as straight RGBA8.
fn unpremultiply(premultiplied: [f32; 4]) -> [u8; 4] {
    let alpha = premultiplied[3].clamp(0.0, 1.0);
    let channel = |v: f32| {
        unit_to_u8(if alpha > 0.0 {
            (v / alpha).clamp(0.0, 1.0)
        } else {
            0.0
        })
    };
    [
        channel(premultiplied[0]),
        channel(premultiplied[1]),
        channel(premultiplied[2]),
        unit_to_u8(alpha),
    ]
}

#[cfg(test)]
mod tests {
    use crate::text::cosmic::bitmap_raster::{BitmapRaster, StrikeTarget, mitchell};
    use crate::text::cosmic::coverage_raster::{Placement, RasterFit};
    use glam::UVec2;
    use skrifa::bitmap::{BitmapData, BitmapGlyph, MaskData, Origin};

    /// A 1000-unit em drawn at `ppem`, 64 px an edge at most.
    fn at(ppem: f32) -> StrikeTarget {
        StrikeTarget {
            units_per_em: 1000,
            ppem,
            edge_max: 64,
        }
    }

    fn placed(fit: RasterFit) -> Placement {
        match fit {
            RasterFit::Placed(placement) => placement,
            other => panic!("{other:?} places no strike"),
        }
    }

    fn glyph(
        data: BitmapData<'_>,
        width: u32,
        height: u32,
        ppem: f32,
        origin: Origin,
    ) -> BitmapGlyph<'_> {
        BitmapGlyph {
            data,
            bearing_x: 0.0,
            bearing_y: 0.0,
            inner_bearing_x: 0.0,
            inner_bearing_y: 0.0,
            ppem_x: ppem,
            ppem_y: ppem,
            advance: None,
            width,
            height,
            placement_origin: origin,
        }
    }

    /// The Mitchell kernel is 8/9 at its center, 1/18 at one, zero at two and past, and its taps
    /// at the integers sum to one: 8/9 + 2 · 1/18.
    #[test]
    fn the_kernel_weighs_its_neighbors_and_sums_to_one() {
        assert!((mitchell(0.0) - 8.0 / 9.0).abs() < 1e-6);
        assert!((mitchell(1.0) - 1.0 / 18.0).abs() < 1e-6);
        assert!((mitchell(-1.0) - 1.0 / 18.0).abs() < 1e-6);
        assert_eq!(mitchell(2.0), 0.0);
        assert_eq!(mitchell(3.5), 0.0);
    }

    /// A BGRA strike at its own size comes back as straight RGBA, each premultiplied channel
    /// divided by its alpha: (B 40, G 20, R 10, A 128) is (20, 40, 80, 128), rounded; a PNG strike
    /// byte for byte. A block of another size, a mask and an empty glyph draw nothing.
    #[test]
    fn a_strike_at_its_own_size_comes_back_straight() {
        let bgra = [40, 20, 10, 128, 0, 0, 255, 255];
        let mut out = Vec::new();
        let mut raster = BitmapRaster::default();
        let placement = placed(raster.render(
            &glyph(BitmapData::Bgra(&bgra), 2, 1, 20.0, Origin::TopLeft),
            at(20.0),
            &mut out,
        ));
        assert_eq!(placement.width, 2);
        assert_eq!(placement.height, 1);
        assert_eq!(out, [20, 40, 80, 128, 255, 0, 0, 255]);

        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[1, 2, 3, 255, 10, 20, 30, 3])
            .unwrap();
        writer.finish().unwrap();
        placed(raster.render(
            &glyph(BitmapData::Png(&png), 2, 1, 20.0, Origin::TopLeft),
            at(20.0),
            &mut out,
        ));
        assert_eq!(out, [1, 2, 3, 255, 10, 20, 30, 3]);

        let short = glyph(BitmapData::Bgra(&bgra[..4]), 2, 1, 20.0, Origin::TopLeft);
        assert_eq!(
            raster.render(&short, at(20.0), &mut out),
            RasterFit::Nothing
        );
        let mask = glyph(
            BitmapData::Mask(MaskData {
                bpp: 8,
                is_packed: false,
                data: &[255],
            }),
            1,
            1,
            20.0,
            Origin::TopLeft,
        );
        assert_eq!(raster.render(&mask, at(20.0), &mut out), RasterFit::Nothing);
        let empty = glyph(BitmapData::Bgra(&[]), 0, 0, 20.0, Origin::TopLeft);
        assert_eq!(
            raster.render(&empty, at(20.0), &mut out),
            RasterFit::Nothing
        );
    }

    /// Halving a strike filters each target pixel over the four source columns the stretched
    /// kernel reaches, renormalized where the border cuts it. Opaque columns
    /// black, white, black, white: the first target pixel, centered at source 0.5, weighs them by
    /// `m(±0.25) = 0.7821`, `m(0.75) = 0.2561` and `m(1.25) = −0.0234` (each over the stretch of
    /// 2), so white holds `(0.7821 − 0.0234) / 1.7969 = 0.4222` of it, 108; the second, centered
    /// at 2.5, holds `(0.2561 + 0.7821) / 1.7969 = 0.5778`, 147. Uniform color stays exact at any
    /// scale, alpha included; doubling doubles the size.
    #[test]
    fn scaling_averages_and_keeps_uniform_color_exact() {
        let mut bgra = Vec::new();
        for _row in 0..4 {
            for col in 0..4 {
                let v = if col % 2 == 0 { 0 } else { 255 };
                bgra.extend([v, v, v, 255]);
            }
        }
        let mut out = Vec::new();
        let mut raster = BitmapRaster::default();
        let placement = placed(raster.render(
            &glyph(BitmapData::Bgra(&bgra), 4, 4, 20.0, Origin::TopLeft),
            at(10.0),
            &mut out,
        ));
        assert_eq!([placement.width, placement.height], [2, 2]);
        assert_eq!(out, [108, 108, 108, 255, 147, 147, 147, 255].repeat(2));

        // Premultiplied R 60, G 30, B 15 at alpha 120: straight 127.5, 63.75 and 31.875 of 255.
        let uniform: Vec<u8> = [15, 30, 60, 120].repeat(9);
        for (ppem, edge) in [(10.0, 2), (40.0, 6)] {
            let placement = placed(raster.render(
                &glyph(BitmapData::Bgra(&uniform), 3, 3, 20.0, Origin::TopLeft),
                at(ppem),
                &mut out,
            ));
            assert_eq!(
                [placement.width, placement.height],
                [edge, edge],
                "ppem {ppem}"
            );
            for px in out.as_chunks::<4>().0 {
                assert_eq!(*px, [128, 64, 32, 120], "ppem {ppem}");
            }
        }

        // Each side rounds, and none is under a pixel: 136 · 16 / 109 = 19.96, 128 · 16 / 109 =
        // 18.79 and 3 · 5 / 20 = 0.75.
        for (strike, strike_ppem, ppem, want) in [
            ([136, 128], 109.0, 16.0, [20, 19]),
            ([109, 109], 109.0, 16.0, [16, 16]),
            ([3, 3], 20.0, 5.0, [1, 1]),
        ] {
            let [width, height] = strike;
            let bgra = [0, 0, 0, 255].repeat((width * height) as usize);
            let glyph = glyph(
                BitmapData::Bgra(&bgra),
                width,
                height,
                strike_ppem,
                Origin::TopLeft,
            );
            let placement = placed(raster.render(&glyph, at(ppem), &mut out));
            assert_eq!([placement.width, placement.height], want, "{strike:?}");
        }

        // 3 · 440 / 20 = 66 px, past the 64 of `at`: refused with nothing drawn.
        let strike = glyph(BitmapData::Bgra(&uniform), 3, 3, 20.0, Origin::TopLeft);
        let fit = raster.render(&strike, at(440.0), &mut out);
        assert_eq!(fit, RasterFit::Oversized(UVec2::splat(66)));
        assert!(out.is_empty());
    }

    /// `CBDT` sits by its top-left bearing; `sbix` by its outline's left side bearing and bottom
    /// (font units), then its own offset: at a
    /// 20-ppem strike of a 1000-unit em, a bearing of (100, -200) units is (2, -4) px, the offset
    /// (1, 3) moves it to (3, -1), and a 4-row bitmap's top is 3. Drawn at 40 ppem every bearing
    /// doubles.
    #[test]
    fn each_origin_places_its_bitmap_by_its_bearings() {
        let bgra = [0, 0, 0, 255].repeat(8);
        let mut out = Vec::new();
        let mut raster = BitmapRaster::default();
        let mut cbdt = glyph(BitmapData::Bgra(&bgra), 2, 4, 20.0, Origin::TopLeft);
        cbdt.inner_bearing_x = 1.0;
        cbdt.inner_bearing_y = 5.0;
        assert_eq!(
            raster.render(&cbdt, at(20.0), &mut out),
            RasterFit::Placed(Placement {
                left: 1,
                top: 5,
                width: 2,
                height: 4
            })
        );

        let mut sbix = glyph(BitmapData::Bgra(&bgra), 2, 4, 20.0, Origin::BottomLeft);
        sbix.bearing_x = 100.0;
        sbix.bearing_y = -200.0;
        sbix.inner_bearing_x = 1.0;
        sbix.inner_bearing_y = 3.0;
        assert_eq!(
            raster.render(&sbix, at(20.0), &mut out),
            RasterFit::Placed(Placement {
                left: 3,
                top: 3,
                width: 2,
                height: 4
            })
        );
        assert_eq!(
            raster.render(&sbix, at(40.0), &mut out),
            RasterFit::Placed(Placement {
                left: 6,
                top: 6,
                width: 4,
                height: 8
            })
        );
    }

    /// A strike's PNG draws up to 2048 px a side, scaled to its size on screen, and one a column
    /// wider draws nothing.
    #[test]
    fn a_strike_past_the_largest_draws_nothing() {
        let mut raster = BitmapRaster::default();
        let mut out = Vec::new();
        for (width, drawn) in [(2048, Some(2)), (2049, None)] {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, width, 2048);
            encoder.set_color(png::ColorType::Grayscale);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&vec![0; width as usize * 2048])
                .unwrap();
            writer.finish().unwrap();
            let data = BitmapData::Png(&bytes);
            let strike = glyph(data, width, 2048, 2048.0, Origin::TopLeft);
            // 2 px of a strike of 2048.
            let fit = raster.render(&strike, at(2.0), &mut out);
            let placed = match fit {
                RasterFit::Placed(placement) => Some(placement.width),
                RasterFit::Nothing | RasterFit::Oversized(_) => None,
            };
            assert_eq!(placed, drawn, "{width} px");
        }
    }
}
