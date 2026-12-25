//! [`GlyphRaster`]: one glyph drawn to the pixels its atlas holds: a COLR color glyph or a color
//! bitmap where the face has one, as cosmic-text tries them, else its outline as a coverage mask.

use crate::primitives::math::num::unit_to_u8;
use crate::primitives::paint::content_type::ContentType;
use crate::primitives::paint::raster_image::{RasterImage, RasterOutcome};
use crate::text::cosmic::bitmap_raster::{BitmapRaster, StrikeTarget};
use crate::text::cosmic::coverage_raster::{CoverageRaster, RasterFit};
use crate::text::cosmic::glyph_face::{ColorLayer, GlyphFace};
use crate::text::cosmic::glyph_outline::GlyphOutline;
use crate::text::cosmic::stem_darkening::StemDarkening;
use crate::text::raster_edge_max::RasterEdgeMax;
use glam::{IVec2, UVec2, Vec2};
use skrifa::GlyphId;
use skrifa::instance::Size;
use std::ops::Range;

#[derive(Clone, Copy, Debug)]
pub(super) struct GlyphRequest {
    pub(super) glyph: GlyphId,
    pub(super) ppem: f32,
    /// How far a plain outline grows; color layers are artwork, not stems, and do not.
    pub(super) darkening: StemDarkening,
    /// A synthetic italic's lean (tangent), applied after the dilation as cosmic-text does.
    pub(super) skew: Option<f32>,
    pub(super) offset: Vec2,
    pub(super) edge_max: RasterEdgeMax,
}

/// Scratch every glyph draws through, kept between glyphs, and the pixels of the last one drawn.
#[derive(Debug, Default)]
pub(super) struct GlyphRaster {
    outline: GlyphOutline,
    coverage: CoverageRaster,
    layers: Vec<ColorLayer>,
    layer_lines: Vec<Range<usize>>,
    mask: Vec<u8>,
    bitmap: BitmapRaster,
    pixels: Vec<u8>,
}

impl GlyphRaster {
    /// Draws `request` from `face`: its COLR v0 glyph, else its color bitmap, else its outline.
    /// One past `request.edge_max` fills no pixel. The pixels stay here until the next glyph.
    pub(super) fn render(
        &mut self,
        face: &GlyphFace<'_>,
        request: GlyphRequest,
    ) -> RasterOutcome<'_> {
        let mut content = ContentType::Color;
        let mut fit = self.color_outline(face, request);
        if fit == RasterFit::Nothing {
            fit = self.color_bitmap(face, request);
        }
        if fit == RasterFit::Nothing {
            content = ContentType::Mask;
            fit = self.outline(face, request);
        }
        match fit {
            RasterFit::Placed(placement) => RasterOutcome::Image(RasterImage {
                content,
                size: UVec2::new(placement.width, placement.height),
                bearing: IVec2::new(placement.left, placement.top),
                data: &self.pixels,
            }),
            RasterFit::Nothing => RasterOutcome::Nothing,
            RasterFit::Oversized(size) => RasterOutcome::Oversized(size),
        }
    }

    /// The glyph's COLR v0 layers, each filled over one grid holding them all and laid over the
    /// last in its color, straight alpha over straight alpha.
    fn color_outline(&mut self, face: &GlyphFace<'_>, request: GlyphRequest) -> RasterFit {
        if !face.color_layers_into(request.glyph, &mut self.layers) {
            return RasterFit::Nothing;
        }
        self.coverage.begin();
        self.layer_lines.clear();
        for layer in &self.layers {
            if !face.outline_into(layer.glyph, Size::new(request.ppem), &mut self.outline) {
                return RasterFit::Nothing;
            }
            if let Some(tan) = request.skew {
                self.outline.skew(tan);
            }
            self.layer_lines
                .push(self.coverage.add(&self.outline, request.offset));
        }
        let fit = self.coverage.placement(request.edge_max.color);
        let RasterFit::Placed(placement) = fit else {
            return fit;
        };
        self.pixels.clear();
        self.pixels.resize(placement.pixels() * 4, 0);
        for (layer, lines) in self.layers.iter().zip(&self.layer_lines) {
            self.coverage.fill(lines.clone(), placement, &mut self.mask);
            source_over(&mut self.pixels, &self.mask, layer.rgba);
        }
        fit
    }

    fn color_bitmap(&mut self, face: &GlyphFace<'_>, request: GlyphRequest) -> RasterFit {
        let Some(bitmap) = face.color_bitmap(request.glyph, request.ppem) else {
            return RasterFit::Nothing;
        };
        let target = StrikeTarget {
            units_per_em: face.units_per_em(),
            ppem: request.ppem,
            edge_max: request.edge_max.color,
        };
        self.bitmap.render(&bitmap, target, &mut self.pixels)
    }

    fn outline(&mut self, face: &GlyphFace<'_>, request: GlyphRequest) -> RasterFit {
        if !face.outline_into(request.glyph, Size::new(request.ppem), &mut self.outline) {
            return RasterFit::Nothing;
        }
        request.darkening.dilate(&mut self.outline);
        if let Some(tan) = request.skew {
            self.outline.skew(tan);
        }
        self.coverage.begin();
        let lines = self.coverage.add(&self.outline, request.offset);
        let fit = self.coverage.placement(request.edge_max.mask);
        if let RasterFit::Placed(placement) = fit {
            self.coverage.fill(lines, placement, &mut self.pixels);
        }
        fit
    }
}

/// Lay `mask`'s coverage of `rgba` over `pixels`, both straight sRGB RGBA8, as source-over
/// composites straight alpha: `a = aₛ + a_d(1 − aₛ)` and each channel the alphas' weighted mean.
fn source_over(pixels: &mut [u8], mask: &[u8], rgba: [u8; 4]) {
    let color = rgba.map(|c| f32::from(c) / 255.0);
    for (px, &coverage) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        let src_a = f32::from(coverage) / 255.0 * color[3];
        if src_a == 0.0 {
            continue;
        }
        let dst_a = f32::from(px[3]) / 255.0;
        let under = dst_a * (1.0 - src_a);
        let out_a = src_a + under;
        for c in 0..3 {
            px[c] = unit_to_u8((color[c] * src_a + f32::from(px[c]) / 255.0 * under) / out_a);
        }
        px[3] = unit_to_u8(out_a);
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::paint::content_type::ContentType;
    use crate::primitives::paint::raster_image::RasterOutcome;
    use crate::text::cosmic::glyph_face::{ColorLayer, GlyphFace};
    use crate::text::cosmic::glyph_raster::{GlyphRaster, GlyphRequest, source_over};
    use crate::text::cosmic::stem_darkening::StemDarkening;
    use crate::text::cosmic::tests::{
        color_font_with_second_layer_in, mono, mono_face, raster_image, two_layer_color_font,
    };
    use crate::text::raster_edge_max::RasterEdgeMax;
    use cosmic_text::Weight;
    use glam::Vec2;
    use glam::{IVec2, UVec2};
    use skrifa::GlyphId;

    fn coverage(ppem: f32, darken: bool) -> Vec<u8> {
        let font = mono();
        let face = mono_face(&font, Weight::NORMAL);
        let darkening = if darken {
            StemDarkening::at_ppem(ppem)
        } else {
            StemDarkening::NONE
        };
        let request = GlyphRequest {
            glyph: face.glyph_of('n'),
            ppem,
            darkening,
            skew: None,
            offset: Vec2::ZERO,
            edge_max: RasterEdgeMax::FOREIGN,
        };
        raster_image(GlyphRaster::default().render(&face, request))
            .data
            .to_vec()
    }

    /// At 12 ppem the stems grow by 0.1452 px a side, so the darkened `n` holds more coverage
    /// than the plain one; past 72 ppem nothing grows, and the two masks are the same bytes.
    #[test]
    fn small_text_darkens_and_large_text_draws_as_its_outline_stands() {
        let total = |mask: &[u8]| mask.iter().map(|&a| u32::from(a)).sum::<u32>();
        assert!(total(&coverage(12.0, true)) > total(&coverage(12.0, false)));
        assert_eq!(coverage(80.0, true), coverage(80.0, false));
    }

    /// A full layer replaces what lies under it; a half-covered one over transparent keeps its
    /// own color at half alpha, straight; over an opaque pixel it mixes half and half, opaque:
    /// red over blue at 128/255 coverage gives (128, 0, 127, 255).
    #[test]
    fn a_layer_lays_over_straight_alpha() {
        let mut pixels = [0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 255, 255];
        source_over(&mut pixels, &[255, 128, 128], [255, 0, 0, 255]);
        assert_eq!(pixels, [255, 0, 0, 255, 255, 0, 0, 128, 128, 0, 127, 255]);

        let mut untouched = [10, 20, 30, 40];
        source_over(&mut untouched, &[0], [255, 0, 0, 255]);
        assert_eq!(untouched, [10, 20, 30, 40], "no coverage leaves the pixel");
    }

    /// A COLR v0 glyph draws its layers in their palette colors over one grid: at 10 ppem the
    /// 1000-unit em square is 10 × 10 px, its left five columns opaque red and its right five
    /// the half-transparent blue alone, as the layers meet at x = 5 and do not overlap.
    #[test]
    fn a_color_glyph_draws_each_layer_in_its_palette_color() {
        let font = two_layer_color_font();
        let face = GlyphFace::new(&font, 0, Weight::NORMAL).expect("the face parses");
        let mut layers = Vec::new();
        assert!(face.color_layers_into(GlyphId::new(0), &mut layers));
        assert_eq!(
            layers,
            [
                ColorLayer {
                    glyph: GlyphId::new(1),
                    rgba: [255, 0, 0, 255],
                },
                ColorLayer {
                    glyph: GlyphId::new(2),
                    rgba: [0, 0, 255, 128],
                },
            ]
        );
        assert!(
            !face.color_layers_into(GlyphId::new(1), &mut layers),
            "a layer is no color glyph"
        );
        // Index 0xFFFF, the text's color, and one past the two-color palette, 2 in the next
        // palette's records and 5 past them all, take the neutral gray a shared raster draws for
        // the text's color.
        for idx in [0xFFFF, 2, 5] {
            let font = color_font_with_second_layer_in(idx);
            let face = GlyphFace::new(&font, 0, Weight::NORMAL).expect("the face parses");
            assert!(face.color_layers_into(GlyphId::new(0), &mut layers));
            assert_eq!(layers[1].rgba, [128, 128, 128, 255], "index {idx}");
        }

        let mut raster = GlyphRaster::default();
        let request = GlyphRequest {
            glyph: GlyphId::new(0),
            ppem: 10.0,
            darkening: StemDarkening::at_ppem(10.0),
            skew: None,
            offset: Vec2::ZERO,
            edge_max: RasterEdgeMax::FOREIGN,
        };
        let image = raster_image(raster.render(&face, request));
        assert_eq!(image.content, ContentType::Color);
        assert_eq!(image.size, UVec2::new(10, 10));
        assert_eq!(image.bearing, IVec2::new(0, 10));
        let row = [[255, 0, 0, 255]; 5]
            .into_iter()
            .chain([[0, 0, 255, 128]; 5])
            .flatten()
            .collect::<Vec<u8>>();
        assert_eq!(image.data, row.repeat(10), "undarkened, as artwork");

        // Glyph 1 alone draws as a plain outline, a coverage mask of its five columns, darkened.
        let plain = GlyphRequest {
            glyph: GlyphId::new(1),
            darkening: StemDarkening::NONE,
            ..request
        };
        let mask = raster_image(raster.render(&face, plain));
        assert_eq!(mask.content, ContentType::Mask);
        assert_eq!(mask.size, UVec2::new(5, 10));
        assert_eq!(mask.data, [255; 50]);
    }

    /// A glyph past its limit is refused before a pixel is filled, each content by its own limit:
    /// the outline, half as wide as the em, is 1025 × 2049 px at 2049 ppem against 2048, and the
    /// color glyph 1025² at 1025 ppem against 1024. A step smaller each draws.
    #[test]
    fn a_glyph_past_its_limit_fills_nothing() {
        let font = two_layer_color_font();
        let face = GlyphFace::new(&font, 0, Weight::NORMAL).expect("the face parses");
        let request = |glyph, ppem| GlyphRequest {
            glyph: GlyphId::new(glyph),
            ppem,
            darkening: StemDarkening::NONE,
            skew: None,
            offset: Vec2::ZERO,
            edge_max: RasterEdgeMax {
                mask: 2048,
                color: 1024,
            },
        };
        let mut raster = GlyphRaster::default();
        for (glyph, ppem, size) in [
            (1, 2049.0, UVec2::new(1025, 2049)),
            (0, 1025.0, UVec2::splat(1025)),
        ] {
            match raster.render(&face, request(glyph, ppem)) {
                RasterOutcome::Oversized(refused) => assert_eq!(refused, size),
                other => panic!("{other:?} at {ppem} ppem"),
            }
        }
        assert_eq!((raster.pixels.capacity(), raster.mask.capacity()), (0, 0));

        let mask = raster_image(raster.render(&face, request(1, 2048.0)));
        assert_eq!(mask.size, UVec2::new(1024, 2048));
        let color = raster_image(raster.render(&face, request(0, 1024.0)));
        assert_eq!(color.size, UVec2::splat(1024));
    }
}
