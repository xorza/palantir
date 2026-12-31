//! A combo box's geometry; colors come from the button and popup themes it is built from.

use palantir_core::{Metrics, Palette, Size};

/// Geometry for `ComboBox`. Colors and chrome read `WidgetsTheme::button` and `WidgetsTheme::menu`
/// (trigger as button, dropdown as context menu), so restyling either moves the combo.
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
pub struct ComboBoxTheme {
    /// Gutter between label and chevron; the trigger justifies its children apart, so this is the
    /// minimum gap.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Chevron bounding box in logical px; a polyline, so font-independent.
    #[serde(deserialize_with = "palantir_core::widget::file::size")]
    pub arrow_size: Size,
    /// Stroke width of the chevron polyline.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub arrow_width: f32,
}

impl ComboBoxTheme {
    /// Geometry only; colors come from [`ButtonTheme`](crate::ButtonTheme) and
    /// [`MenuTheme`](crate::MenuTheme).
    pub const fn from_parts(_p: &Palette, m: &Metrics) -> Self {
        Self {
            gap: m.space.md,
            arrow_size: Size::new(10.0, 6.0),
            arrow_width: m.stroke.fine,
        }
    }
}
