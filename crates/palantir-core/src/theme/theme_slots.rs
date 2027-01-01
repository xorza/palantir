//! [`ThemeSlots`]: the visit of every text, press and material slot of a theme part.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::brush::Brush;
use crate::primitives::color::{self, RgbaF32};
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::error::PaintError;
use crate::primitives::paint::line_style::Dash;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::value_check;
use crate::theme::look::press_effect::PressEffect;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::theme::theme_value_error::ThemeValueError;
use glam::Vec2;
use std::time::Duration;

/// One slot of a theme to read, as [`ThemeSlots::each_slot`] hands it over.
#[derive(Clone, Copy, Debug)]
pub enum ThemeSlot<'a> {
    /// A whole text style.
    Style(&'a TextStyle),
    /// A look's overrides, folded onto [`BaseTheme::text`](crate::BaseTheme::text).
    Overrides(&'a TextStyleOverrides),
    /// A font size alone, as a step of a type ramp.
    Size(f32),
    /// What a press draws.
    Press(&'a PressEffect),
    /// What a surface wears under its fill.
    Material(&'a Material),
}

/// One text slot of a theme to write, as [`ThemeSlots::each_text_mut`] hands it over.
#[derive(Debug)]
pub enum ThemeText<'a> {
    /// A whole text style.
    Style(&'a mut TextStyle),
    /// A look's overrides, folded onto [`BaseTheme::text`](crate::BaseTheme::text).
    Overrides(&'a mut TextStyleOverrides),
    /// A font size alone, as a step of a type ramp.
    Size(&'a mut f32),
}

/// A theme part's text, press and material slots, by which
/// [`Assets::load_theme`](crate::Assets::load_theme) checks a part it does not know,
/// [`ThemeSet::scale_text`](crate::ThemeSet::scale_text) scales it, and a blend moves its text from
/// what each end shows.
///
/// `#[derive(ThemeSlots)]` visits every field in field order, so each field's type implements it,
/// one that holds none of the slots with an empty body, and a field of a new type fails to compile
/// until its type says what it holds or the field is marked `#[slots(skip)]`.
pub trait ThemeSlots {
    /// Visits each slot that holds something.
    #[inline]
    fn each_slot(&self, _: &mut dyn FnMut(ThemeSlot<'_>)) {}

    /// Visits each text slot of [`Self::each_slot`], in the same order. Every value of a type has
    /// as many, as a blend walks two side by side.
    #[inline]
    fn each_text_mut(&mut self, _: &mut dyn FnMut(ThemeText<'_>)) {}

    /// Checks every color and every number that names its kind, for a style built in code, which no
    /// file reader checked: a widget where it is given one, and
    /// [`Assets::load_theme`](crate::Assets::load_theme) for a whole theme. A field of a derived
    /// part names its kind by a reader of [`mod@crate::widget::file`], by that path:
    /// `#[serde(deserialize_with = "palantir::widget::file::length")]`. A number with none is not
    /// checked.
    ///
    /// # Errors
    ///
    /// The first value that breaks its kind.
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(())
    }
}

impl ThemeSlots for bool {}
impl ThemeSlots for f32 {}
impl ThemeSlots for Vec2 {}
impl ThemeSlots for Size {}
impl ThemeSlots for Spacing {}
impl ThemeSlots for Duration {}
impl ThemeSlots for AnimationSpec {}
impl ThemeSlots for ClipMode {}

impl ThemeSlots for RgbaF32 {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        if color::is_color(*self) {
            Ok(())
        } else {
            Err(PaintError::Color.into())
        }
    }
}

impl ThemeSlots for Corners {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(value_check::corners(*self)?)
    }
}

impl ThemeSlots for Brush {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(PaintError::check_brush(self)?)
    }
}

impl ThemeSlots for Border {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(self.validate()?)
    }
}

impl ThemeSlots for Dash {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        value_check::length(self.on)?;
        Ok(value_check::length(self.off)?)
    }
}

impl ThemeSlots for Shadow {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        if self.is_valid() {
            Ok(())
        } else {
            Err(self.broken().into())
        }
    }
}

impl ThemeSlots for Paint {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(self.validate()?)
    }
}

impl ThemeSlots for Chrome {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(self.validate()?)
    }
}

impl ThemeSlots for Option<Chrome> {
    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.as_ref().map_or(Ok(()), ThemeSlots::check_values)
    }
}

/// Each element's slots, in order.
impl<T: ThemeSlots, const N: usize> ThemeSlots for [T; N] {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        for value in self {
            value.each_slot(visit);
        }
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        for value in self {
            value.each_text_mut(visit);
        }
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.iter().try_for_each(ThemeSlots::check_values)
    }
}

impl ThemeSlots for TextStyle {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Style(self));
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        visit(ThemeText::Style(self));
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.color.check_values()?;
        value_check::length(self.font_size)?;
        Ok(value_check::line_height_factor(self.line_height_factor)?)
    }
}

impl ThemeSlots for TextStyleOverrides {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Overrides(self));
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        visit(ThemeText::Overrides(self));
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        if let Some(color) = self.color {
            color.check_values()?;
        }
        if let Some(font_size) = self.font_size {
            value_check::length(font_size)?;
        }
        let factor = self.line_height_factor.unwrap_or(0.0);
        Ok(value_check::line_height_factor(factor)?)
    }
}

impl ThemeSlots for Material {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Material(self));
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        Ok(self.validate()?)
    }
}

impl ThemeSlots for Option<Material> {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        if let Some(material) = self {
            material.each_slot(visit);
        }
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.as_ref().map_or(Ok(()), ThemeSlots::check_values)
    }
}

impl ThemeSlots for PressEffect {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Press(self));
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.color.check_values()?;
        self.highlight.check_values()
    }
}

impl ThemeSlots for Option<PressEffect> {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        if let Some(press) = self {
            press.each_slot(visit);
        }
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        self.as_ref().map_or(Ok(()), ThemeSlots::check_values)
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::paint::border::Border;
    use crate::primitives::paint::chrome::Chrome;
    use crate::primitives::paint::error::PaintError;
    use crate::primitives::paint::line_style::Dash;
    use crate::primitives::paint::material::Material;
    use crate::primitives::value_check::BrokenNumber;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::metrics::Metrics;
    use crate::theme::text_style::TextStyle;
    use crate::theme::text_style_overrides::TextStyleOverrides;
    use crate::theme::theme_slots::ThemeSlots;
    use crate::theme::theme_value_error::ThemeValueError;

    /// A type that holds its own colors and numbers checks them itself, whichever field it is in.
    #[test]
    fn a_type_checks_what_it_holds() {
        const RED: RgbaF32 = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
        let text = TextStyle::stock(ColorScheme::Dark);
        let chrome = Chrome::new(RgbaF32::WHITE);
        let blurred = Material {
            backdrop_blur: f32::NAN,
            ..Material::frosted(4.0)
        };
        let mut steps = Metrics::DEFAULT.text;
        steps.title = f32::NAN;
        let none = TextStyleOverrides::NONE;
        let length = ThemeValueError::from(BrokenNumber::Length);
        let metric = ThemeValueError::from(BrokenNumber::LineHeightFactor);
        let color = ThemeValueError::from(PaintError::Color);
        let cases: [(&str, &dyn ThemeSlots, Result<(), ThemeValueError>); 17] = [
            ("text", &text, Ok(())),
            ("text color", &text.with_color(RED), Err(color)),
            ("text size", &text.with_font_size(-1.0), Err(length)),
            (
                "text leading",
                &text.with_line_height_factor(f32::NAN),
                Err(metric),
            ),
            ("no override", &none, Ok(())),
            ("override color", &none.with_color(RED), Err(color)),
            ("override size", &none.with_font_size(f32::NAN), Err(length)),
            (
                "override leading",
                &none.with_line_height_factor(-1.0),
                Err(metric),
            ),
            ("steps", &steps, Err(BrokenNumber::FontSize.into())),
            ("chrome", &chrome, Ok(())),
            ("fill", &Chrome::new(RED), Err(color)),
            ("some fill", &Some(Chrome::new(RED)), Err(color)),
            ("array", &[RgbaF32::WHITE, RED], Err(color)),
            (
                "border",
                &Border::new(RgbaF32::WHITE, f32::NAN),
                Err(PaintError::BorderWidth.into()),
            ),
            (
                "dash",
                &Dash {
                    on: 1.0,
                    off: f32::NAN,
                },
                Err(length),
            ),
            ("material", &blurred, Err(PaintError::BackdropBlur.into())),
            (
                "some material",
                &Some(blurred.clone()),
                Err(PaintError::BackdropBlur.into()),
            ),
        ];
        for (label, value, want) in cases {
            assert_eq!(value.check_values(), want, "{label}");
        }
    }
}
