//! What a scroll's bars wear, reserved beside the content or floating over it.

use palantir_core::{Metrics, Palette, RgbaF32};

/// Visuals for `Scroll` reservation-layout scrollbars. Under
/// `BarMode::Reserved` the widget takes `thickness` of padding off each panned
/// axis's far edge and paints the bar there. Track and thumb are pill-capped.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct ScrollbarTheme {
    /// Cross-axis thickness in logical px; pill radius is `thickness / 2`.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub thickness: f32,
    /// Empty strip between content and bar; reserved in addition to `thickness`.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Floor for the thumb's main-axis length.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub min_thumb: f32,
    /// Track background; `TRANSPARENT` is pure overlay (macOS-style default).
    pub track: RgbaF32,
    /// Idle thumb fill.
    pub thumb: RgbaF32,
    /// Thumb fill while the pointer is over the bar.
    pub thumb_hovered: RgbaF32,
    /// Thumb fill while drag-captured or pressed.
    pub thumb_active: RgbaF32,
}

impl ScrollbarTheme {
    /// The palette defines no scrollbar colors; derived from `text_muted` at decreasing translucency.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let thumb = |alpha: u8| p.text_muted.with_alpha8(alpha);
        Self {
            thickness: 8.0,
            gap: m.space.xs,
            min_thumb: 24.0,
            track: RgbaF32::TRANSPARENT,
            thumb: thumb(115),
            thumb_hovered: thumb(166),
            thumb_active: thumb(217),
        }
    }
}
