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

/// [`ThemeText`] to read, as [`ThemeWalk::each_text`] hands it over.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ThemeTextRef<'a> {
    Style(&'a TextStyle),
    Overrides(&'a TextStyleOverrides),
}

/// A theme part's text, press and material slots, each visited in field order: text by
/// [`Self::each_text`], [`Self::each_text_mut`] and [`Self::zip_text_mut`], press slots by
/// [`Self::each_press`], materials by [`Self::each_material`]. A part derives it, so each field's
/// type implements it, a value that holds none of the slots through `no_theme_walk!`, and a field
/// of a new type fails to compile until its type says what it holds.
pub(crate) trait ThemeWalk {
    /// Each text slot, in field order, to read.
    #[inline]
    fn each_text<F>(&self, _: &mut F)
    where
        F: FnMut(ThemeTextRef<'_>),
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

    /// Each press slot, in field order, to read
    /// ([`Theme::press_effects`](crate::Theme::press_effects)).
    #[inline]
    fn each_press<F>(&self, _: &mut F)
    where
        F: FnMut(&PressEffect),
    {
    }

    /// Each material a slot holds, in field order, to read
    /// ([`Theme::materials`](crate::Theme::materials)).
    #[inline]
    fn each_material<F>(&self, _: &mut F)
    where
        F: FnMut(&Material),
    {
    }
}

/// A walk that visits nothing, for each value type that holds no slot.
macro_rules! no_theme_walk {
    ($($ty:ty),* $(,)?) => {
        $(impl ThemeWalk for $ty {})*
    };
}

no_theme_walk!(
    f32,
    Vec2,
    [Vec2; 3],
    Size,
    Spacing,
    Duration,
    RgbaF32,
    Border,
    AnimationSpec,
    ClipMode,
    CloseShown,
    Chrome,
    Option<Chrome>,
);

impl ThemeWalk for TextStyle {
    fn each_text<F>(&self, f: &mut F)
    where
        F: FnMut(ThemeTextRef<'_>),
    {
        f(ThemeTextRef::Style(self));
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
    fn each_material<F>(&self, f: &mut F)
    where
        F: FnMut(&Material),
    {
        if let Some(material) = self {
            f(material);
        }
    }
}

/// A press slot.
impl ThemeWalk for Option<PressEffect> {
    #[inline]
    fn each_press<F>(&self, f: &mut F)
    where
        F: FnMut(&PressEffect),
    {
        if let Some(press) = self {
            f(press);
        }
    }
}

/// A look's overrides, folded onto [`Theme::text`](crate::Theme::text).
impl ThemeWalk for TextStyleOverrides {
    fn each_text<F>(&self, f: &mut F)
    where
        F: FnMut(ThemeTextRef<'_>),
    {
        f(ThemeTextRef::Overrides(self));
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
