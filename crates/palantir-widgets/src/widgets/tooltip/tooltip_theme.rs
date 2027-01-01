//! What a tooltip wears, and how long a hover must last before it appears.

use palantir_core::{
    Border, Chrome, Material, Metrics, Palette, Size, Spacing, TextStyle, TextStyleOverrides,
};
use std::time::Duration;

/// Visuals and timing for `Tooltip`. Bubbles paint into
/// `Layer::Tooltip` after `delay` of hover; the `warmup` window keeps later tooltips instant.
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
pub struct TooltipTheme {
    /// Bubble chrome.
    pub panel: Chrome,
    /// Material drawn under the bubble's fill ([`MaterialPaint`](palantir_core::MaterialPaint)); `None`
    /// keeps the bubble opaque.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Material>,
    /// Text axes the bubble sets over [`BaseTheme::text`](palantir_core::BaseTheme::text).
    #[serde(default, skip_serializing_if = "TextStyleOverrides::is_empty")]
    pub text: TextStyleOverrides,
    /// Padding between chrome and the text.
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub padding: Spacing,
    /// Cap on the bubble's outer size. Width gates wrap; height is usually `INF`, which
    /// round-trips because `Size`'s serde maps non-finite to `None`.
    #[serde(deserialize_with = "palantir_core::widget::file::extent2")]
    pub max_size: Size,
    /// How long the pointer rests on the trigger before the bubble shows; seconds in a file.
    #[serde(with = "palantir_core::widget::file::seconds")]
    #[animate(snap)]
    pub delay: Duration,
    /// How long after a dismissal the next tooltip shows at once; zero disables. Seconds in a file.
    #[serde(with = "palantir_core::widget::file::seconds")]
    #[animate(snap)]
    pub warmup: Duration,
    /// Gap in logical px between trigger rect and bubble.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
}

impl TooltipTheme {
    /// A small control-rounded bubble that floats as a menu does.
    ///
    /// # Panics
    ///
    /// When [`Metrics::float_material`] does not hold its kinds or its fill alpha is no fraction.
    #[track_caller]
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let mut theme = Self {
            panel: Chrome::rounded(p.element, m.radius.control)
                .with_border(Border::new(p.border_mid(), m.stroke.hairline))
                .with_shadow(p.float_shadow(m)),
            material: None,
            // The caption tier, a step under the body, as Fluent's tooltip sets its text.
            text: TextStyleOverrides::NONE.with_font_size(m.text.caption),
            // Fluent's tooltip insets its text 12 px on each side.
            padding: Spacing::xy(m.space.md, m.space.xs),
            max_size: Size::new(280.0, f32::INFINITY),
            delay: Duration::from_millis(500),
            warmup: Duration::from_secs(1),
            gap: m.space.sm,
        };
        if let Some(float) = &m.float_material {
            let ink = theme.text.apply(&TextStyle::from_parts(p, m)).color;
            float
                .try_dress(&mut theme.panel, &mut theme.material, ink)
                .ok();
        }
        theme
    }
}
