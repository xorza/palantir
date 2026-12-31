//! [`BaseTheme`]: the part of a theme palantir's core reads itself.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::color::RgbaF32;
use crate::primitives::paint::material::ink_bound::fallback_alpha;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::focus_ring::FocusRingTheme;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::text_style::TextStyle;

/// What every window shows, whichever widgets are in it. Every other look is a
/// [`ThemePart`](crate::widget::ThemePart) of the [`ThemeSet`](crate::ThemeSet) beside it.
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
pub struct BaseTheme {
    /// Ambient text style every `Text` falls back to; the other text slots of a theme are
    /// [`TextStyleOverrides`](crate::TextStyleOverrides) over this.
    pub text: TextStyle,
    /// Ring around the keyboard-focused widget.
    pub focus_ring: FocusRingTheme,
    /// The window's background, which each frame clears to.
    pub window_bg: RgbaF32,
    /// What a [`Material`](crate::Material) that names no fallback paints in place of its fill while
    /// transparency is reduced
    /// ([`BackdropFallback::ThemeSurface`](crate::BackdropFallback::ThemeSurface)). From parts: the
    /// popup panel's fill at the least alpha that holds [`Palette::text`] at 4.5:1 over any page,
    /// opaque where none does.
    pub material_fallback: RgbaF32,
    /// The spec a change to this theme runs under, whether [`Assets::load_theme`](crate::Assets::load_theme)
    /// or a scheme turn brought it, as CSS reads the new values of `transition-*`
    /// (<https://www.w3.org/TR/css-transitions-1/>). A blend holds one end's.
    #[animate(snap)]
    pub transition: AnimationSpec,
}

impl BaseTheme {
    /// Assemble the base from a [`Palette`]'s colors and a [`Metrics`]' steps.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            text: TextStyle::from_parts(p, m),
            focus_ring: FocusRingTheme::from_parts(p, m),
            window_bg: p.window_bg,
            material_fallback: material_fallback(p, m),
            transition: AnimationSpec::THEME,
        }
    }

    /// The built-in base of `scheme`: its built-in palette over [`Metrics::DEFAULT`].
    pub fn stock(scheme: ColorScheme) -> Self {
        Self::from_parts(Palette::stock(scheme), &Metrics::DEFAULT)
    }
}

/// The popup panel's fill at the least alpha that holds the palette's text at 4.5:1 over any page,
/// opaque where none does.
fn material_fallback(p: &Palette, m: &Metrics) -> RgbaF32 {
    let surface = p
        .popup_panel(m)
        .paint
        .fill
        .as_solid()
        .expect("the popup panel's fill is a color");
    surface.with_alpha(fallback_alpha(p.text, surface))
}
