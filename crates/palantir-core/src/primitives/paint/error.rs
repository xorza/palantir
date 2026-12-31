//! [`PaintError`]: why a [`Chrome`](crate::Chrome) or a [`Material`](crate::Material) cannot paint,
//! and [`InkError`]: why a material cannot hold an ink.

use std::error;
use std::fmt;

use crate::primitives::brush::Brush;
use crate::primitives::brush::gradient::conic_geometry::ConicGeometry;
use crate::primitives::brush::gradient::gradient_geometry::GradientGeometry;
use crate::primitives::brush::gradient::radial_geometry::RadialGeometry;
use crate::primitives::color::CHANNEL_RULE;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::math::domain::vec2;

/// The first rule a [`Chrome`](crate::Chrome) or a [`Material`](crate::Material) breaks, by the
/// field that breaks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintError {
    /// A corner's radius.
    Corners,
    /// The color of a fill, a border, a shadow or a material's fallback.
    Color,
    /// The center of a radial or a conic gradient.
    GradientCenter,
    /// The radius of a radial gradient.
    GradientRadius,
    /// The angle of a linear gradient, or a conic one's start.
    GradientAngle,
    /// The width of a border.
    BorderWidth,
    /// The offset of a shadow.
    ShadowOffset,
    /// The blur of a shadow.
    ShadowBlur,
    /// The spread of a shadow.
    ShadowSpread,
    /// The backdrop blur of a material.
    BackdropBlur,
    /// The least or the most luminance of a material.
    Luminance,
    /// A parameter of a material's effect.
    EffectParams,
}

impl PaintError {
    pub(crate) const fn check_brush(brush: &Brush) -> Result<(), Self> {
        if brush.is_valid() {
            Ok(())
        } else {
            Err(Self::of_brush(brush))
        }
    }

    /// The rule `brush`, which [`Brush::is_valid`] refuses, breaks.
    pub(crate) const fn of_brush(brush: &Brush) -> Self {
        let gradient = match brush {
            Brush::Solid(_) => return Self::Color,
            Brush::Gradient(gradient) => gradient,
        };
        match &gradient.geometry {
            GradientGeometry::Radial(RadialGeometry { center, .. })
            | GradientGeometry::Conic(ConicGeometry { center, .. })
                if !vec2::is_lane(*center) =>
            {
                Self::GradientCenter
            }
            GradientGeometry::Radial(_) => Self::GradientRadius,
            GradientGeometry::Linear(_) | GradientGeometry::Conic(_) => Self::GradientAngle,
        }
    }

    const fn rule(self) -> &'static str {
        match self {
            Self::Corners => Corners::LANES.rule,
            Self::Color => CHANNEL_RULE,
            Self::GradientCenter => "a gradient's center must round to within ±65504 in f16",
            Self::GradientRadius => {
                "a gradient's radius must be finite, not negative, and round to at most 65504 in f16"
            }
            Self::GradientAngle => "a gradient's angle must be finite",
            Self::BorderWidth => "a border's width must be finite and not negative",
            Self::ShadowOffset => "a shadow's offset must round to within ±65504 in f16",
            Self::ShadowBlur => {
                "a shadow's blur must be finite, not negative, and round to at most 65504 in f16"
            }
            Self::ShadowSpread => "a shadow's spread must round to within ±65504 in f16",
            Self::BackdropBlur => {
                "a material's blur must be finite, not negative, and round to at most 65504 in f16"
            }
            Self::Luminance => {
                "a material's luminance bound must be finite, not negative, and round to at most \
                 65504 in f16"
            }
            Self::EffectParams => "a material's parameters must be finite",
        }
    }
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rule())
    }
}

impl error::Error for PaintError {}

/// Why no luminance bound of a material under a fill holds an ink at 4.5:1 over any backdrop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InkError {
    /// The fill is a gradient, with no one color to hold the ink over.
    FillNotSolid,
    /// The fill is opaque or not a fraction: nothing shows through it to bound.
    FillNotTranslucent {
        /// The fill's alpha.
        alpha: f32,
    },
    /// The ground the ink needs lies where a colored pixel can store brighter than a neutral one.
    InkTooDark {
        /// The relative luminance the ink needs under it.
        ground: f32,
    },
    /// The ink misses its contrast on the fill made opaque, so no bound reaches it.
    InkFailsOnFill,
}

impl fmt::Display for InkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FillNotSolid => f.write_str("a surface to dress must have a solid fill"),
            Self::FillNotTranslucent { alpha } => {
                write!(f, "a fill's alpha must be a fraction under 1, got {alpha}")
            }
            Self::InkTooDark { ground } => write!(
                f,
                "the ink is too dark for a ceiling: its ground {ground} lies where a colored \
                 pixel can store brighter than a neutral one"
            ),
            Self::InkFailsOnFill => {
                f.write_str("the ink must hold its contrast on the fill made opaque")
            }
        }
    }
}

impl error::Error for InkError {}

/// Panics at the caller with the rule `check` found broken.
#[inline]
#[track_caller]
pub(crate) const fn assert_paint(check: Result<(), PaintError>) {
    if let Err(error) = check {
        panic!("{}", error.rule());
    }
}
