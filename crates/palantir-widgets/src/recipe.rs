//! What several stock recipes derive alike from a palette and its metrics.

use palantir_core::{Metrics, Palette, RgbaF32, Spacing};

/// WCAG 1.4.3's contrast of text.
const TEXT_CONTRAST: f32 = 4.5;

/// The inset of a row a pointer picks from: a menu item, a menu-bar title, a tab and the
/// ghost a dragged tab leaves.
pub(crate) fn row_padding(m: &Metrics) -> Spacing {
    Spacing::xy(m.space.md, m.space.sm)
}

/// The accent of `p` washed over each of `grounds` under [`Palette::text`]: at the most, in 255ths
/// and at most `most`, that keeps the text at WCAG 4.5:1 on every one, blended in linear light as
/// the composite blends. A light accent under light ink takes less, as more of it would lift
/// the wash toward the ink; it is clear where no share of it holds the text.
pub(crate) fn accent_wash(p: &Palette, grounds: &[RgbaF32], most: u8) -> RgbaF32 {
    let reads = |a8: u8| {
        let a = p.accent.with_alpha8(a8).a;
        grounds
            .iter()
            .all(|ground| p.text.contrast_ratio(ground.mix(p.accent, a)) >= TEXT_CONTRAST)
    };
    let a8 = (0..=most).rev().find(|&a8| reads(a8)).unwrap_or(0);
    p.accent.with_alpha8(a8)
}
