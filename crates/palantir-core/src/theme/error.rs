//! [`ThemeError`]: why [`Assets::load_theme`](crate::Assets::load_theme) refused a theme.

use std::error;
use std::fmt;

use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::press_params::PressParams;
use crate::primitives::math::domain;
use crate::primitives::paint::material::material_effect::MaterialEffect;
use crate::theme::theme_value_error::ThemeValueError;

/// Why a theme did not load: a text slot makes a face that does not shape, or a press slot or a
/// surface's material names an effect it cannot paint. A theme file is read slot by slot, with
/// neither the ambient text nor the loaded effects at hand, so the load checks both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThemeError {
    /// A text slot over the theme's ambient text makes a face the shaper refuses.
    Face {
        /// The face's size in logical px.
        font_size: f32,
        /// The face's line height over its size.
        line_height_factor: f32,
    },
    /// Nothing is loaded under a press slot's name.
    UnloadedPress(EffectName<PressParams>),
    /// The effect under a press slot's name takes other parameters than [`PressParams`], or is a
    /// backdrop effect.
    NotPress(EffectName<PressParams>),
    /// Nothing is loaded under the name of a material's effect.
    UnloadedMaterial(MaterialEffect),
    /// The effect under a material's name is no material's: a color effect, one that binds
    /// images, or one over other than f32 lanes that fit
    /// [`MaterialEffect::MAX_LANES`](crate::MaterialEffect::MAX_LANES).
    NotMaterial(MaterialEffect),
    /// A material holds another count of parameter lanes than its effect takes.
    MaterialParams {
        /// The material's effect, with the lanes it holds.
        effect: MaterialEffect,
        /// The lanes the effect takes.
        want: u8,
        /// The lanes the material holds.
        got: u8,
    },
    /// A color or a number of the theme breaks its kind, as only a theme built in code can.
    Value(ThemeValueError),
}

impl From<ThemeValueError> for ThemeError {
    fn from(error: ThemeValueError) -> Self {
        Self::Value(error)
    }
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Face {
                font_size,
                line_height_factor,
            } => write!(
                f,
                "the theme shapes text at {font_size} px, a line {line_height_factor} times as \
                 high: {}",
                domain::FONT_LENGTH_RULE
            ),
            Self::UnloadedPress(name) => write!(
                f,
                "the theme's press effect `{}` is not loaded",
                name.name()
            ),
            Self::NotPress(name) => write!(
                f,
                "the theme's press effect `{}` is not a color effect over `PressParams`",
                name.name()
            ),
            Self::UnloadedMaterial(effect) => write!(
                f,
                "the theme's material effect `{}` is not loaded",
                effect.name()
            ),
            Self::NotMaterial(effect) => write!(
                f,
                "the theme's material effect `{}` is not a backdrop effect over at most {} f32 \
                 lanes that binds no image",
                effect.name(),
                MaterialEffect::MAX_LANES
            ),
            Self::Value(error) => write!(f, "the theme's {error}"),
            Self::MaterialParams { effect, want, got } => write!(
                f,
                "the theme's material effect `{}` takes {want} parameter lanes, and its material \
                 holds {got}",
                effect.name()
            ),
        }
    }
}

impl error::Error for ThemeError {}
