//! [`ThemeWalk`]: the visit of every text, press and material slot of a theme part.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::theme::close_shown::CloseShown;
use crate::theme::look::press_effect::PressEffect;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use glam::Vec2;
use std::time::Duration;

/// One text-bearing slot of a theme, as [`ThemeWalk::each_text_mut`] hands it over: a whole
/// style, or a look's overrides folded onto [`Theme::text`](crate::Theme::text).
#[derive(Debug)]
pub(crate) enum ThemeText<'a> {
    Style(&'a mut TextStyle),
    Overrides(&'a mut TextStyleOverrides),
}

/// One slot of a theme to read, as [`ThemeWalk::each`] hands it over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SlotRef<'a> {
    Style(&'a TextStyle),
    Overrides(&'a TextStyleOverrides),
    Press(&'a PressEffect),
    Material(&'a Material),
}

/// A theme part's text, press and material slots, each visited in field order: all of them to read
/// by [`Self::each`], the text ones to write by [`Self::each_text_mut`] and [`Self::zip_text_mut`].
/// A part derives it, so each field's type implements it, a value that holds none of the slots with
/// an empty body, and a field of a new type fails to compile until its type says what it holds.
pub(crate) trait ThemeWalk {
    /// Each slot that holds something, in field order, to read.
    #[inline]
    fn each<F>(&self, _: &mut F)
    where
        F: FnMut(SlotRef<'_>),
    {
    }

    /// Each text slot, in field order, to write.
    #[inline]
    fn each_text_mut<F>(&mut self, _: &mut F)
    where
        F: FnMut(ThemeText<'_>),
    {
    }

    /// Each text slot, in field order, to write beside the same slot of `other`.
    #[inline]
    fn zip_text_mut<F>(&mut self, _: &mut Self, _: &mut F)
    where
        F: FnMut(ThemeText<'_>, ThemeText<'_>),
    {
    }
}

impl ThemeWalk for f32 {}
impl ThemeWalk for Vec2 {}
impl ThemeWalk for [Vec2; 3] {}
impl ThemeWalk for Size {}
impl ThemeWalk for Spacing {}
impl ThemeWalk for Duration {}
impl ThemeWalk for RgbaF32 {}
impl ThemeWalk for Border {}
impl ThemeWalk for AnimationSpec {}
impl ThemeWalk for ClipMode {}
impl ThemeWalk for CloseShown {}
impl ThemeWalk for Chrome {}
impl ThemeWalk for Option<Chrome> {}

impl ThemeWalk for TextStyle {
    fn each<F>(&self, f: &mut F)
    where
        F: FnMut(SlotRef<'_>),
    {
        f(SlotRef::Style(self));
    }

    fn each_text_mut<F>(&mut self, f: &mut F)
    where
        F: FnMut(ThemeText<'_>),
    {
        f(ThemeText::Style(self));
    }

    fn zip_text_mut<F>(&mut self, other: &mut Self, f: &mut F)
    where
        F: FnMut(ThemeText<'_>, ThemeText<'_>),
    {
        f(ThemeText::Style(self), ThemeText::Style(other));
    }
}

/// A material a slot may leave out.
impl ThemeWalk for Option<Material> {
    #[inline]
    fn each<F>(&self, f: &mut F)
    where
        F: FnMut(SlotRef<'_>),
    {
        if let Some(material) = self {
            f(SlotRef::Material(material));
        }
    }
}

/// A press slot.
impl ThemeWalk for Option<PressEffect> {
    #[inline]
    fn each<F>(&self, f: &mut F)
    where
        F: FnMut(SlotRef<'_>),
    {
        if let Some(press) = self {
            f(SlotRef::Press(press));
        }
    }
}

/// A look's overrides, folded onto [`Theme::text`](crate::Theme::text).
impl ThemeWalk for TextStyleOverrides {
    fn each<F>(&self, f: &mut F)
    where
        F: FnMut(SlotRef<'_>),
    {
        f(SlotRef::Overrides(self));
    }

    fn each_text_mut<F>(&mut self, f: &mut F)
    where
        F: FnMut(ThemeText<'_>),
    {
        f(ThemeText::Overrides(self));
    }

    fn zip_text_mut<F>(&mut self, other: &mut Self, f: &mut F)
    where
        F: FnMut(ThemeText<'_>, ThemeText<'_>),
    {
        f(ThemeText::Overrides(self), ThemeText::Overrides(other));
    }
}
