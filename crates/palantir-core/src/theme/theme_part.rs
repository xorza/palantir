//! [`ThemePart`]: a look a crate or an app adds to a theme.

use crate::primitives::math::lerp::Lerp;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::theme_slots::ThemeSlots;
use std::any::Any;
use std::fmt::Debug;
use std::rc::Rc;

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

/// What a set asks of a part whose type it does not know. Each `&dyn` it takes is a part of the same
/// type as `self`.
pub(crate) trait ErasedPart: Any + Debug + ThemeSlots {
    fn stock_of(&self, scheme: ColorScheme) -> Rc<dyn ErasedPart>;
    fn copy(&self) -> Rc<dyn ErasedPart>;
    /// Become `from`, in the buffers this part holds.
    fn copy_from(&mut self, from: &dyn ErasedPart);
    /// Become the blend of `from` and `to` at `t`, in the buffers this part holds.
    fn blend(&mut self, from: &dyn ErasedPart, to: &dyn ErasedPart, t: f32);
    fn equals(&self, other: &dyn ErasedPart) -> bool;
}

impl<T: ThemePart> ErasedPart for T {
    fn stock_of(&self, scheme: ColorScheme) -> Rc<dyn ErasedPart> {
        Rc::new(T::stock(scheme))
    }

    fn copy(&self) -> Rc<dyn ErasedPart> {
        Rc::new(self.clone())
    }

    fn copy_from(&mut self, from: &dyn ErasedPart) {
        self.clone_from(typed(from));
    }

    fn blend(&mut self, from: &dyn ErasedPart, to: &dyn ErasedPart, t: f32) {
        T::lerp_into(typed(from), typed(to), t, self);
    }

    fn equals(&self, other: &dyn ErasedPart) -> bool {
        *self == *typed(other)
    }
}

fn typed<T: ThemePart>(part: &dyn ErasedPart) -> &T {
    (part as &dyn Any)
        .downcast_ref()
        .expect("two sets hold a part of one type in one place")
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
