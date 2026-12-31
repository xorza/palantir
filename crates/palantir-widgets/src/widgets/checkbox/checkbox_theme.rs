//! What a checkbox wears.

use crate::widgets::toggle_row::toggle_theme::ToggleGeometry;
use crate::widgets::toggle_row::toggle_theme::ToggleTheme;
use glam::Vec2;
use palantir_core::{Metrics, Palette};

/// Visuals for `Checkbox`: a toggle's looks and the tick over them.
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
pub struct CheckboxTheme {
    /// The box's looks, in both states, and the tick's color.
    pub toggle: ToggleTheme,
    /// Stroke width of the tick.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub check_width: f32,
    /// The tick's three points as fractions of [`ToggleTheme::box_size`].
    #[serde(deserialize_with = "palantir_core::widget::file::offset_points3")]
    pub check_points: [Vec2; 3],
}

impl CheckboxTheme {
    /// The stock recipe over `p` and `m`: a 16 px box, control-rounded.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            toggle: ToggleGeometry {
                corner: m.radius.control,
                box_size: 16.0,
            }
            .theme(p, m),
            check_width: m.stroke.line,
            check_points: [
                Vec2::new(3.5 / 16.0, 8.5 / 16.0),
                Vec2::new(7.0 / 16.0, 12.0 / 16.0),
                Vec2::new(12.5 / 16.0, 4.5 / 16.0),
            ],
        }
    }
}
