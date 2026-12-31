//! What a divider rule wears. The default margin depends on use, so a menu separator names its own.

use palantir_core::{Metrics, Palette, RgbaF32, Spacing};

/// Visuals for `Separator`. Builder overrides (`.color`, `.thickness`, `.margin`) win.
///
/// Also the bundle for `MenuSeparator` via [`crate::MenuTheme::separator`].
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
pub struct SeparatorTheme {
    /// Rule color.
    pub color: RgbaF32,
    /// Rule breadth in logical px.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub thickness: f32,
    /// Margin when the builder left it unset. `ZERO` in flow; the menu slot uses a vertical gutter,
    /// since a horizontal inset would leave the rule short of the labels.
    #[serde(deserialize_with = "palantir_core::widget::file::margin")]
    pub margin: Spacing,
}

impl SeparatorTheme {
    /// A hairline rule in the palette's softest border color, no margin.
    pub const fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            color: p.border_soft(),
            thickness: m.stroke.hairline,
            margin: Spacing::ZERO,
        }
    }

    /// The `MenuSeparator` recipe: the same rule, held off the rows around it.
    pub fn menu(p: &Palette, m: &Metrics) -> Self {
        Self {
            margin: Spacing::xy(0.0, m.space.xs),
            ..Self::from_parts(p, m)
        }
    }
}
