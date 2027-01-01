//! [`ThemePart`]: a look a crate or an app adds to a theme.

use crate::primitives::math::lerp::Lerp;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::theme_slots::ThemeSlots;
use std::fmt::Debug;

/// One type's look in a [`ThemeSet`](crate::ThemeSet), read by
/// [`Recorder::theme_part`](crate::widget::Recorder::theme_part). The stock widgets have one, and an
/// app's own widgets another, which blends with a change of the theme as the stock one does.
pub trait ThemePart: Clone + Debug + PartialEq + Lerp + ThemeSlots + 'static {
    /// What stands in for this part under `scheme` where the theme a window shows holds none.
    ///
    /// No load checks it: the frame a widget first reads the part in panics where it names an effect
    /// or a material that is not loaded.
    fn stock(scheme: ColorScheme) -> Self;
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::metrics::{Metrics, TextSteps};
    use crate::theme::text_style::TextStyle;
    use crate::theme::text_style_overrides::TextStyleOverrides;
    use crate::theme::theme_part::ThemePart;

    /// A part no crate ships: 1 px wide in light, 2 px in dark.
    #[derive(Clone, Debug, PartialEq, palantir_derive::Lerp, palantir_derive::ThemeSlots)]
    pub(crate) struct Badge {
        pub(crate) width: f32,
        pub(crate) label: TextStyleOverrides,
        pub(crate) caption: TextStyle,
        pub(crate) steps: TextSteps,
    }

    impl ThemePart for Badge {
        fn stock(scheme: ColorScheme) -> Self {
            Self {
                width: match scheme {
                    ColorScheme::Light => 1.0,
                    ColorScheme::Dark => 2.0,
                },
                label: TextStyleOverrides::NONE,
                caption: TextStyle::stock(scheme),
                steps: Metrics::DEFAULT.text,
            }
        }
    }

    /// Another one, as wide in both schemes.
    #[derive(Clone, Debug, PartialEq, palantir_derive::Lerp, palantir_derive::ThemeSlots)]
    pub(crate) struct Hinge {
        pub(crate) width: f32,
    }

    impl ThemePart for Hinge {
        fn stock(_: ColorScheme) -> Self {
            Self { width: 3.0 }
        }
    }
}
