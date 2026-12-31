//! [`ThemeSlots`]: the visit of every text, press and material slot of a theme part.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::brush::Brush;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::line_style::Dash;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::theme::look::press_effect::PressEffect;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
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
}

impl ThemeSlots for bool {}
impl ThemeSlots for f32 {}
impl ThemeSlots for Vec2 {}
impl ThemeSlots for Size {}
impl ThemeSlots for Spacing {}
impl ThemeSlots for Corners {}
impl ThemeSlots for Duration {}
impl ThemeSlots for RgbaF32 {}
impl ThemeSlots for Brush {}
impl ThemeSlots for Border {}
impl ThemeSlots for Dash {}
impl ThemeSlots for Shadow {}
impl ThemeSlots for Paint {}
impl ThemeSlots for Chrome {}
impl ThemeSlots for Option<Chrome> {}
impl ThemeSlots for AnimationSpec {}
impl ThemeSlots for ClipMode {}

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
}

impl ThemeSlots for TextStyle {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Style(self));
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        visit(ThemeText::Style(self));
    }
}

impl ThemeSlots for TextStyleOverrides {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Overrides(self));
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        visit(ThemeText::Overrides(self));
    }
}

impl ThemeSlots for Material {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Material(self));
    }
}

impl ThemeSlots for Option<Material> {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        if let Some(material) = self {
            material.each_slot(visit);
        }
    }
}

impl ThemeSlots for PressEffect {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        visit(ThemeSlot::Press(self));
    }
}

impl ThemeSlots for Option<PressEffect> {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        if let Some(press) = self {
            press.each_slot(visit);
        }
    }
}
