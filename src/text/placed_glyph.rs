//! [`PlacedGlyph`]: one glyph as the renderer draws it, in palantir's own types, so cosmic and
//! skrifa types never cross out of `src/text/`.

use cosmic_text::CacheKey;
use glam::IVec2;

/// One glyph's physical-px placement plus its opaque raster key; `physical_pos` positions the
/// image before its raster bearing ([`RasterImage::bearing`](crate::RasterImage)). Public so
/// callers drawing their own text get the backend's answer; see
/// [`TextGlyphs`](crate::TextGlyphs).
#[derive(Clone, Copy, Debug)]
pub struct PlacedGlyph {
    /// Raster identity of the glyph.
    pub raster_key: GlyphRasterKey,
    /// The glyph's origin in physical pixels.
    pub physical_pos: IVec2,
}

/// Opaque per-glyph rasterization identity: cosmic's `CacheKey` behind a newtype so no cosmic-text
/// type reaches the public surface; atlases can still hash and compare it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct GlyphRasterKey(pub(crate) CacheKey);
