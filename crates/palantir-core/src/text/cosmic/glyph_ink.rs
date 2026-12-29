//! How far a shaped run's glyphs reach past the block it measured to.

use crate::primitives::geometry::spacing::{self, Spacing};
use crate::primitives::math::libm_ext::Libm;
use crate::text::cosmic::FAKE_ITALIC_SKEW_DEGREES;
use crate::text::cosmic::geometry::ShapedGeometry;
use crate::text::cosmic::glyph_face::{ColorLayer, GlyphFace};
use crate::text::cosmic::glyph_outline::GlyphOutline;
use crate::text::cosmic::stem_darkening::StemDarkening;
use cosmic_text::{Buffer, CacheKeyFlags, FontSystem, LayoutGlyph, fontdb};
use glam::Vec2;
use rustc_hash::FxHashMap;
use skrifa::GlyphId;
use skrifa::instance::Size;
use std::fmt;

/// Ink bounds of every glyph a run has shaped, read once per glyph and face. Ink can reach past
/// the measured advance block (italic overhang, negative bearing); [`Self::ink`] answers by how
/// much. Stored in ems from the unhinted outline (`attrs_named` sets `DISABLE_HINTING`), so one
/// entry serves every size, grown by [`StemDarkening::bound`], the most the rasterizer grows it.
///
/// Bounded at [`MAX_INKED_GLYPHS`]: past it the table starts over, which answers the same since
/// a glyph's bounds follow from its face alone.
#[derive(Default)]
pub(super) struct GlyphInk {
    bounds: FxHashMap<GlyphInkKey, EmBox>,
    /// Apart from the rasterizer's so shaping can read ink while holding the measurer.
    outline: GlyphOutline,
    layers: Vec<ColorLayer>,
}

impl fmt::Debug for GlyphInk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlyphInk")
            .field("bounds", &self.bounds.len())
            .finish_non_exhaustive()
    }
}

/// A CJK face's twenty thousand glyphs at three weights, about 4 MiB.
const MAX_INKED_GLYPHS: usize = 1 << 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphInkKey {
    font_id: fontdb::ID,
    glyph_id: u16,
    weight: u16,
    fake_italic: bool,
}

/// A glyph's ink in ems from its baseline pen position, y down.
#[derive(Clone, Copy, Debug, Default)]
struct EmBox {
    min: Vec2,
    max: Vec2,
}

/// How far a shaped run's ink reaches past what it measured to.
#[derive(Clone, Copy, Debug)]
pub(super) struct RunInk {
    /// Past the block per side, rounded out to whole pixels.
    pub(super) block: Spacing,
    pub(super) line: LineOverhang,
}

/// The most any line's ink passes its own box, in logical px.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LineOverhang {
    pub(crate) above: f32,
    pub(crate) below: f32,
}

impl GlyphInk {
    /// How far the ink of `buffer`'s glyphs reaches past the measured block and past each line.
    pub(super) fn ink(
        &mut self,
        buffer: &Buffer,
        font_system: &mut FontSystem,
        geometry: &ShapedGeometry,
    ) -> RunInk {
        let ShapedGeometry { size, left, .. } = *geometry;
        let mut min = Vec2::INFINITY;
        let mut max = Vec2::NEG_INFINITY;
        let mut line = LineOverhang::default();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let em = self.em_box(font_system, glyph);
                if em.min.x >= em.max.x || em.min.y >= em.max.y {
                    continue;
                }
                let pen = Vec2::new(
                    glyph.x + glyph.x_offset * glyph.font_size,
                    run.line_y + glyph.y - glyph.y_offset * glyph.font_size,
                );
                let lo = pen + em.min * glyph.font_size;
                let hi = pen + em.max * glyph.font_size;
                min = min.min(lo);
                max = max.max(hi);
                line.above = line.above.max(run.line_top - lo.y);
                line.below = line.below.max(hi.y - (run.line_top + run.line_height));
            }
        }
        let past = |reach: f32| reach.max(0.0).ceil();
        let block = if min.x > max.x {
            Spacing::ZERO
        } else {
            spacing::saturating([
                past(left - min.x),
                past(-min.y),
                past(max.x - (left + size.w)),
                past(max.y - size.h),
            ])
        };
        RunInk { block, line }
    }

    fn em_box(&mut self, font_system: &mut FontSystem, glyph: &LayoutGlyph) -> EmBox {
        let key = GlyphInkKey {
            font_id: glyph.font_id,
            glyph_id: glyph.glyph_id,
            weight: glyph.font_weight.0,
            fake_italic: glyph.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC),
        };
        if let Some(&em) = self.bounds.get(&key) {
            return em;
        }
        let em = self.read_em_box(font_system, key);
        self.remember(key, em);
        em
    }

    /// Holds `em` for `key`, starting the table over at [`MAX_INKED_GLYPHS`]; `clear` keeps the
    /// allocation.
    fn remember(&mut self, key: GlyphInkKey, em: EmBox) {
        if self.bounds.len() >= MAX_INKED_GLYPHS {
            self.bounds.clear();
        }
        self.bounds.insert(key, em);
    }

    /// The glyph's bounds from each source the rasterizer can draw it from: its color outline,
    /// else its plain outline grown as the raster darkens it and, for a face with bitmap strikes,
    /// the face's box. Skewed as a synthetic italic is, from y-up font units.
    fn read_em_box(&mut self, font_system: &mut FontSystem, key: GlyphInkKey) -> EmBox {
        let weight = fontdb::Weight(key.weight);
        let Some(font) = font_system.get_font(key.font_id, weight) else {
            return EmBox::default();
        };
        let Some(face) = font_system
            .db()
            .face(key.font_id)
            .and_then(|info| GlyphFace::new(font.data(), info.index, weight))
        else {
            return EmBox::default();
        };
        let units_per_em = face.units_per_em();
        if units_per_em == 0 {
            return EmBox::default();
        }
        let units_per_em = f32::from(units_per_em);
        let glyph = GlyphId::from(key.glyph_id);
        let mut lo = Vec2::INFINITY;
        let mut hi = Vec2::NEG_INFINITY;
        let mut take = |outline: &GlyphOutline| {
            if let Some(b) = outline.bounds() {
                lo = lo.min(b.min);
                hi = hi.max(b.max);
            }
        };
        if face.color_layers_into(glyph, &mut self.layers) {
            for layer in &self.layers {
                if face.outline_into(layer.glyph, Size::unscaled(), &mut self.outline) {
                    take(&self.outline);
                }
            }
        } else {
            let outlined = face.outline_into(glyph, Size::unscaled(), &mut self.outline);
            if outlined {
                StemDarkening::bound(units_per_em).dilate(&mut self.outline);
                take(&self.outline);
            }
            // A bitmap strike draws in place of the outline where it holds the glyph, and only the
            // face's box bounds it, so the box joins the darkened outline the raster falls back to.
            if (face.has_color_bitmaps() || !outlined)
                && let Some(b) = font.metrics().bounds
            {
                lo = lo.min(Vec2::new(b.x_min, b.y_min));
                hi = hi.max(Vec2::new(b.x_max, b.y_max));
            }
        }
        if lo.x > hi.x {
            return EmBox::default();
        }
        let skew = if key.fake_italic {
            FAKE_ITALIC_SKEW_DEGREES.to_radians().libm_tan()
        } else {
            0.0
        };
        EmBox {
            min: Vec2::new(lo.x + skew * lo.y, -hi.y) / units_per_em,
            max: Vec2::new(hi.x + skew * hi.y, -lo.y) / units_per_em,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::text::cosmic::glyph_ink::{EmBox, GlyphInk, GlyphInkKey, MAX_INKED_GLYPHS};
    use crate::text::cosmic::tests::two_layer_color_font;
    use cosmic_text::{FontSystem, fontdb};
    use glam::Vec2;
    use std::sync::Arc;

    /// A color glyph's ink is its layers' union, undarkened: the em square, `0..1` across and
    /// `−1..0` down in ems. A plain glyph's is its outline grown by the darkening's bound, 12.1
    /// and 15.125 units of the 1000-unit em: the left half `−0.0121..0.5121` across and
    /// `−1.015125..0.015125` down.
    #[test]
    fn a_color_glyph_inks_its_layers_and_a_plain_one_its_darkened_outline() {
        let mut font_system =
            FontSystem::new_with_locale_and_db(String::from("en-US"), fontdb::Database::new());
        let id = font_system
            .db_mut()
            .load_font_source(fontdb::Source::Binary(Arc::new(two_layer_color_font())))[0];
        let mut ink = GlyphInk::default();
        let key = |glyph_id| GlyphInkKey {
            font_id: id,
            glyph_id,
            weight: 400,
            fake_italic: false,
        };
        let near = |a: Vec2, b: Vec2| (a - b).abs().max_element() < 1e-5;
        let color = ink.read_em_box(&mut font_system, key(0));
        assert!(near(color.min, Vec2::new(0.0, -1.0)), "{color:?}");
        assert!(near(color.max, Vec2::new(1.0, 0.0)), "{color:?}");
        let plain = ink.read_em_box(&mut font_system, key(1));
        assert!(near(plain.min, Vec2::new(-0.0121, -1.015_125)), "{plain:?}");
        assert!(near(plain.max, Vec2::new(0.5121, 0.015_125)), "{plain:?}");
    }

    /// The next glyph past [`MAX_INKED_GLYPHS`] starts the table over, holding it alone.
    #[test]
    fn the_ink_table_starts_over_at_its_bound() {
        let mut ink = GlyphInk::default();
        let key = |i: usize| GlyphInkKey {
            font_id: fontdb::ID::dummy(),
            glyph_id: (i % (1 << 16)) as u16,
            weight: (i / (1 << 16)) as u16,
            fake_italic: false,
        };
        for i in 0..MAX_INKED_GLYPHS {
            ink.remember(key(i), EmBox::default());
        }
        assert_eq!(ink.bounds.len(), MAX_INKED_GLYPHS);
        ink.remember(key(MAX_INKED_GLYPHS), EmBox::default());
        assert_eq!(ink.bounds.len(), 1);
        assert!(ink.bounds.contains_key(&key(MAX_INKED_GLYPHS)));
    }
}
