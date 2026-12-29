//! Laying out and rasterizing glyphs for a caller that draws its own text (e.g. a
//! `GpuView`): where each glyph sits and what it looks like. The
//! atlas, pipeline and blending are the caller's; the font stack is shared.

pub(crate) mod glyph_line;

use crate::primitives::geometry::size::Size;
use crate::primitives::math::domain;
use crate::primitives::paint::raster_image::RasterImage;
use crate::primitives::paint::raster_image::RasterOutcome;
use crate::text::cosmic::CosmicMeasure;
use crate::text::glyph_font::GlyphFont;
use crate::text::glyphs::glyph_line::GlyphLine;
use crate::text::key::TextShapeKey;
use crate::text::placed_glyph::{GlyphRasterKey, PlacedGlyph};
use crate::text::raster_edge_max::RasterEdgeMax;
use crate::text::request::TextShapeRequest;
use crate::text::run_placement::RunPlacement;
use crate::text::shaping_font::ShapingFont;
use crate::text::wrap::WrapFloor;
use glam::Vec2;
use std::cell::RefMut;

/// A lease on the shaper for laying out and rasterizing glyphs directly, minted by
/// [`TextShaper::glyphs`](crate::TextShaper::glyphs). It holds the shaper's exclusive borrow until
/// dropped, so keep one for a batch and do not measure text through the same
/// [`Ui`](crate::Ui) meanwhile. Palantir's own text backend holds one too; its `extract_glyphs`
/// is the crate-facing half of [`Self::line`], adding the y-cull and run placement.
#[derive(Debug)]
pub struct TextGlyphs<'a> {
    cosmic: RefMut<'a, CosmicMeasure>,
}

impl<'a> TextGlyphs<'a> {
    pub(super) const fn new(cosmic: RefMut<'a, CosmicMeasure>) -> Self {
        Self { cosmic }
    }

    /// Resolve one run's glyphs at `placement`, restoring an evicted shaped buffer.
    /// Returns whether any line was y-culled; a partial extraction must not become
    /// a renderer cache template.
    #[doc(hidden)]
    pub fn extract_glyphs(
        &mut self,
        request: TextShapeRequest<'_>,
        placement: RunPlacement,
        out: &mut Vec<PlacedGlyph>,
    ) -> bool {
        self.cosmic.extract_glyphs(request, placement, out)
    }

    /// Mark the buffer under `key` painted, where one is resident, for a run that paints from its
    /// encoded template alone.
    #[doc(hidden)]
    pub fn keep(&mut self, key: TextShapeKey) {
        self.cosmic.keep(key);
    }

    /// Lays `line.text` out without wrapping at `line.raster_factor`, rewriting `out` with a
    /// [`PlacedGlyph`] apiece. Positions are relative to the line's origin (left edge, top of the
    /// line box), so a run laid out once can be placed every frame. Cosmic bins each glyph's own
    /// fractional `x * raster_factor` into its raster key, so an atlas can hold up to four entries
    /// per glyph per size. Empty text, and a size or line height too small to draw, clear `out`.
    ///
    /// # Panics
    ///
    /// Panics unless `font`'s size and line height are each a
    /// [length](crate::widget::domain::is_length) and `line.raster_factor` a
    /// [factor](crate::widget::domain::is_factor).
    #[track_caller]
    pub fn line(&mut self, line: GlyphLine<'_>, out: &mut Vec<PlacedGlyph>) {
        let GlyphLine {
            text,
            font,
            raster_factor,
        } = line;
        font.assert_valid();
        domain::factor(raster_factor);
        let font = ShapingFont::new(font, self.cosmic.families());
        // One of the two crate edges for a run with nothing to shape; see
        // `TextShapeRequest`.
        let Some(request) = TextShapeRequest::unbounded(text, font) else {
            out.clear();
            return;
        };
        // Placed at its own origin and culled against nothing: the caller positions
        // and clips.
        let placement = RunPlacement {
            origin: Vec2::ZERO,
            scale: raster_factor,
            bounds: None,
        };
        self.extract_glyphs(request, placement, out);
    }

    /// How far `text` reaches in `font`, in logical pixels, without laying it out. A run's
    /// advance is not the span of its bitmaps, so anchoring needs this. **Takes no raster scale,
    /// unlike [`TextGlyphs::line`]**, which rounds each glyph at the raster size, so the two
    /// disagree by that rounding above scale 1: anchor from this, position glyphs from `line`.
    /// Empty text, and a size or line height too small to draw, measure [`Size::ZERO`].
    ///
    /// # Panics
    ///
    /// Panics unless `font`'s size and line height are each a
    /// [length](crate::widget::domain::is_length).
    #[track_caller]
    pub fn measure(&mut self, text: &str, font: GlyphFont) -> Size {
        font.assert_valid();
        let font = ShapingFont::new(font, self.cosmic.families());
        TextShapeRequest::unbounded(text, font).map_or(Size::ZERO, |request| {
            self.cosmic.root(request, WrapFloor::Skip).extent.size
        })
    }

    /// The bitmap for one glyph, `None` where the face cannot produce one or it is past 8192 px an
    /// edge. Uncached here (the caller's atlas is the cache); the pixels borrow the lease's scratch,
    /// so copy them before the next glyph.
    pub fn rasterize(&mut self, glyph: GlyphRasterKey) -> Option<RasterImage<'_>> {
        match self.rasterize_within(glyph, RasterEdgeMax::FOREIGN) {
            RasterOutcome::Image(image) => Some(image),
            RasterOutcome::Nothing | RasterOutcome::Oversized(_) => None,
        }
    }

    /// [`Self::rasterize`] for an atlas whose pages hold `edge_max`, which fills no larger one.
    #[doc(hidden)]
    pub fn rasterize_within(
        &mut self,
        glyph: GlyphRasterKey,
        edge_max: RasterEdgeMax,
    ) -> RasterOutcome<'_> {
        self.cosmic.rasterize_glyph(glyph, edge_max)
    }
}

#[cfg(test)]
mod tests;
