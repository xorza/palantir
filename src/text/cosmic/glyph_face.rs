//! [`GlyphFace`]: one cosmic face read through skrifa at one weight, for what the rasterizer and
//! the ink table draw from it: its outlines, its COLR layers, its color bitmaps and its em.

use crate::text::cosmic::axis_range::AxisRange;
use crate::text::cosmic::glyph_outline::GlyphOutline;
use cosmic_text::Weight;
use skrifa::bitmap::{BitmapFormat, BitmapGlyph, BitmapStrikes};
use skrifa::instance::{Location, Size};
use skrifa::outline::DrawSettings;
use skrifa::raw::TableProvider as _;
use skrifa::{FontRef, GlyphId, MetadataProvider as _, Tag};
use std::fmt;

/// The one axis set. Every other axis, Inter's `opsz` among them, stays at the face's default, as
/// cosmic-text 0.19 shapes and advances on `wght` alone (`font/mod.rs`); a raster at another
/// optical size would draw glyphs the shaper did not measure. Refused: a cosmic-text fork for
/// `opsz`.
const WGHT_AXIS: Tag = Tag::new(b"wght");

/// The color of a layer with palette index `0xFFFF`, which COLR reserves for the text's own
/// color. A color glyph's raster is shared by every run whatever its color, so it takes swash's
/// neutral gray.
const FOREGROUND: [u8; 4] = [128, 128, 128, 255];

/// One layer of a COLR v0 glyph: the glyph it fills and its straight sRGB color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ColorLayer {
    pub(super) glyph: GlyphId,
    pub(super) rgba: [u8; 4],
}

#[derive(Clone)]
pub(super) struct GlyphFace<'a> {
    font: FontRef<'a>,
    location: Location,
}

// Manual: skrifa's `FontRef` is not `Debug`.
impl fmt::Debug for GlyphFace<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlyphFace")
            .field("location", &self.location)
            .finish_non_exhaustive()
    }
}

impl<'a> GlyphFace<'a> {
    /// Face `idx` of `data` at `weight` on [`WGHT_AXIS`] where the face varies on it and its
    /// axis is in order, else its default instance; `None` where the bytes hold no such face.
    pub(super) fn new(data: &'a [u8], idx: u32, weight: Weight) -> Option<Self> {
        let font = FontRef::from_index(data, idx).ok()?;
        let axes = font.axes();
        let wght = axes
            .iter()
            .find(|axis| axis.tag() == WGHT_AXIS)
            .and_then(|axis| {
                AxisRange::new(axis.min_value(), axis.default_value(), axis.max_value())
                    .coordinate(f32::from(weight.0))
            });
        let location = match wght {
            Some(wght) => axes.location([(WGHT_AXIS, wght)]),
            None => Location::default(),
        };
        Some(Self { font, location })
    }

    /// Zero where the `head` table is missing.
    pub(super) fn units_per_em(&self) -> u16 {
        self.font.head().map_or(0, |head| head.units_per_em())
    }

    /// Draws `glyph`'s outline at `size`, unhinted, into `outline` (cleared first); `false` where
    /// the face has no outline for it or it does not parse.
    pub(super) fn outline_into(
        &self,
        glyph: GlyphId,
        size: Size,
        outline: &mut GlyphOutline,
    ) -> bool {
        outline.clear();
        let Some(drawn) = self.font.outline_glyphs().get(glyph) else {
            return false;
        };
        drawn
            .draw(DrawSettings::unhinted(size, &self.location), outline)
            .is_ok()
    }

    /// Fills `layers` (cleared first) with `glyph`'s COLR v0 layers, bottom first, from palette
    /// 0; `false` where the face has no such glyph or its tables do not read. COLR v1 is left to
    /// the plain outline, as swash left it.
    pub(super) fn color_layers_into(&self, glyph: GlyphId, layers: &mut Vec<ColorLayer>) -> bool {
        layers.clear();
        let Ok(colr) = self.font.colr() else {
            return false;
        };
        let Ok(Some(range)) = colr.v0_base_glyph(glyph) else {
            return false;
        };
        let cpal = self.font.cpal().ok();
        let palette = cpal.as_ref().and_then(|cpal| {
            let first = usize::from(cpal.color_record_indices().first()?.get());
            let records = cpal.color_records_array()?.ok()?.get(first..)?;
            records.get(..usize::from(cpal.num_palette_entries()))
        });
        for at in range {
            let Ok((layer, palette_idx)) = colr.v0_layer(at) else {
                layers.clear();
                return false;
            };
            // Index `0xFFFF` is the text's color, and an index past the palette names no color;
            // COLR's readers draw the text color for both.
            let rgba = palette
                .and_then(|records| records.get(usize::from(palette_idx)))
                .filter(|_| palette_idx != 0xFFFF)
                .map_or(FOREGROUND, |c| [c.red(), c.green(), c.blue(), c.alpha()]);
            layers.push(ColorLayer {
                glyph: layer.into(),
                rgba,
            });
        }
        !layers.is_empty()
    }

    /// The color strike's bitmap of `glyph` best for `ppem`: `sbix`, else `CBDT`; that size, else
    /// the nearest larger, else the nearest smaller.
    pub(super) fn color_bitmap(&self, glyph: GlyphId, ppem: f32) -> Option<BitmapGlyph<'a>> {
        self.color_strikes()?.glyph_for_size(Size::new(ppem), glyph)
    }

    pub(super) fn has_color_bitmaps(&self) -> bool {
        self.color_strikes()
            .is_some_and(|strikes| !strikes.is_empty())
    }

    fn color_strikes(&self) -> Option<BitmapStrikes<'a>> {
        BitmapStrikes::with_format(&self.font, BitmapFormat::Sbix)
            .or_else(|| BitmapStrikes::with_format(&self.font, BitmapFormat::Cbdt))
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::text::cosmic::glyph_face::GlyphFace;
    use skrifa::{GlyphId, MetadataProvider as _};

    impl GlyphFace<'_> {
        /// `.notdef` where the face has no glyph for `ch`.
        pub(crate) fn glyph_of(&self, ch: char) -> GlyphId {
            self.font.charmap().map(ch).unwrap_or(GlyphId::NOTDEF)
        }
    }
}
