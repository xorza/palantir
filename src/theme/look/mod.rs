//! The per-state look a themed widget paints with:
//!
//! - [`WidgetLook`]: one state, as authored in a theme file.
//! - [`stateful_look::StatefulLook`]: the four-state pack a theme bundle stores, with
//!   [`engagement::Engagement`] naming the state that wears `active`.
//! - [`animated_look::AnimatedLook`]: one state with text overrides folded onto the ambient
//!   style, which `Ui::animate` interpolates.
//! - [`look_plan::LookPlan`]: that target plus box defaults, owned so the theme borrow can end.
//!
//! [`theme_slot::ThemeSlot`] names a bundle's pick and defaults once.

pub(crate) mod animated_look;
pub(crate) mod engagement;
pub(crate) mod look_plan;
pub(crate) mod press_edge;
pub(crate) mod press_effect;
pub(crate) mod slot_defaults;
pub(crate) mod stateful_look;
pub(crate) mod theme_slot;

use crate::primitives::paint::chrome::Chrome;
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;

/// Paint settings for one widget state, four to a [`StatefulLook`](stateful_look::StatefulLook);
/// the engaged state is `active` on all (pressed for Button, focused for TextEdit). `text`
/// overrides [`crate::Theme::text`] axis by axis.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeWalk,
)]
#[serde(deny_unknown_fields)]
pub struct WidgetLook {
    /// Fill, stroke, corners and shadow.
    pub chrome: Chrome,
    /// Text axes this look sets over [`Theme::text`](crate::Theme); [`TextStyleOverrides::NONE`]
    /// inherits all.
    #[serde(default, skip_serializing_if = "TextStyleOverrides::is_empty")]
    pub text: TextStyleOverrides,
}

/// [`WidgetLook::new`]: a look of `chrome` that inherits every text axis.
impl From<Chrome> for WidgetLook {
    fn from(chrome: Chrome) -> Self {
        Self::new(chrome)
    }
}

impl WidgetLook {
    /// A look of `chrome` that inherits every text axis from [`Theme::text`](crate::Theme).
    pub const fn new(chrome: Chrome) -> Self {
        Self {
            chrome,
            text: TextStyleOverrides::NONE,
        }
    }

    /// This look with `text` over [`Theme::text`](crate::Theme) in place of its own overrides.
    #[must_use]
    pub const fn with_text(mut self, text: TextStyleOverrides) -> Self {
        self.text = text;
        self
    }

    /// Resolves the look into the target `Ui::animate` interpolates toward, folding overrides onto
    /// `ambient_text` first so a color-only look cross-fades against the ambient color. Separate
    /// from `Ui::animate` because the `ui.theme` borrow must end before `ui` is reborrowed.
    #[inline(always)]
    pub fn to_animated(&self, ambient_text: TextStyle) -> AnimatedLook {
        AnimatedLook {
            chrome: self.chrome.clone(),
            text: self.text.apply(&ambient_text),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::paint::chrome::Chrome;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::look::WidgetLook;
    use crate::theme::look::animated_look::AnimatedLook;
    use crate::theme::text_style::TextStyle;
    use crate::theme::text_style_overrides::TextStyleOverrides;

    /// `new` and `From<Chrome>` give the chrome with every text axis inherited; `with_text` sets
    /// the overrides alone, the chrome kept.
    #[test]
    fn a_look_builds_from_its_chrome_and_takes_text_alone() {
        let chrome = Chrome::rounded(RgbaF32::hex(0x336699), 4.0);
        let plain = WidgetLook::new(chrome.clone());
        assert_eq!(
            plain,
            WidgetLook {
                chrome: chrome.clone(),
                text: TextStyleOverrides::NONE,
            }
        );
        assert_eq!(WidgetLook::from(chrome.clone()), plain);
        let ink = TextStyleOverrides::NONE.with_color(RgbaF32::WHITE);
        assert_eq!(plain.with_text(ink), WidgetLook { chrome, text: ink });
    }

    /// The target a look animates toward is its chrome and the ambient text style, each axis the
    /// look names in place of the ambient one: two named, the leading and the rest ambient.
    #[test]
    fn an_animated_look_folds_its_text_onto_the_ambient_style() {
        let chrome = Chrome::rounded(RgbaF32::hex(0x336699), 4.0);
        let ambient = TextStyle::stock(ColorScheme::Dark);
        let look = WidgetLook::new(chrome.clone());
        assert_eq!(
            look.to_animated(ambient),
            AnimatedLook {
                chrome: chrome.clone(),
                text: ambient,
            }
        );
        let color = RgbaF32::hex(0x00ff00);
        let font_size = ambient.font_size + 7.0;
        assert_ne!(color, ambient.color);
        let named = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_color(color);
        assert_eq!(
            look.with_text(named).to_animated(ambient),
            AnimatedLook {
                chrome,
                text: TextStyle {
                    font_size,
                    color,
                    ..ambient
                },
            }
        );
    }
}
