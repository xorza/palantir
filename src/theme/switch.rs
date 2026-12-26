//! What a switch wears.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::color::RgbaF32;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::toggle::{ToggleGeometry, ToggleTheme};

/// Visuals for [`crate::Switch`]: a toggle's looks and the knob over them.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeWalk,
)]
#[serde(deny_unknown_fields)]
pub struct SwitchTheme {
    /// The track's looks, in both states, its height, and the knob's color when on. The track is
    /// always a pill.
    pub toggle: ToggleTheme,
    /// The knob's color when off.
    pub knob_unchecked: RgbaF32,
    /// The knob's color when off and disabled, itself or by an ancestor.
    pub knob_unchecked_disabled: RgbaF32,
    /// The gap between the knob and the track's edge.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub knob_inset: f32,
    /// Track width as a multiple of its height.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub track_aspect: f32,
}

impl SwitchTheme {
    /// The stock recipe over `p` and `m`: a 20 px-tall track, 7:4, whose knob wears `on_accent`
    /// when on, `text` when off, and `text_disabled` when off and disabled.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let mut toggle = ToggleGeometry {
            corner: 10.0,
            box_size: 20.0,
        }
        .theme(p, m);
        toggle.defaults.transition = AnimationSpec::SPRING;
        Self {
            toggle,
            knob_unchecked: p.text,
            knob_unchecked_disabled: p.text_disabled,
            knob_inset: 3.0,
            track_aspect: 1.75,
        }
    }
}
