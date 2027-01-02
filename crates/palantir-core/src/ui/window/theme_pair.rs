//! [`ThemePair`]: a window's theme for each color scheme.

use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
use crate::theme::part_slot::PartSlot;
use crate::theme::theme_set::ThemeSet;

/// What a window shows of its theme for each [`ColorScheme`]; the resolved scheme picks the one its
/// widgets read. Each holds every part the window knows, the stock one where the app's theme lacks
/// it.
#[derive(Debug)]
pub(crate) struct ThemePair {
    light: ThemeSet,
    dark: ThemeSet,
}

impl ThemePair {
    /// The stock theme of each scheme, with no part known yet.
    pub(crate) fn stock() -> Self {
        Self {
            light: ThemeSet::new(BaseTheme::stock(ColorScheme::Light)),
            dark: ThemeSet::new(BaseTheme::stock(ColorScheme::Dark)),
        }
    }

    pub(crate) const fn get(&self, scheme: ColorScheme) -> &ThemeSet {
        match scheme {
            ColorScheme::Light => &self.light,
            ColorScheme::Dark => &self.dark,
        }
    }

    pub(crate) const fn get_mut(&mut self, scheme: ColorScheme) -> &mut ThemeSet {
        match scheme {
            ColorScheme::Light => &mut self.light,
            ColorScheme::Dark => &mut self.dark,
        }
    }

    /// Write into `shown` what the window shows of `theme` for `scheme`: the parts the one shown now
    /// holds, in its order. A part equal to the shown one stays the shown one.
    pub(crate) fn resolve(&self, scheme: ColorScheme, theme: &LoadedTheme, shown: &mut ThemeSet) {
        let given = theme.get();
        match given {
            Some(given) => shown.restart(given.base()),
            None => shown.restart(&BaseTheme::stock(scheme)),
        }
        for held in self.get(scheme).slots() {
            let part = given
                .and_then(|given| given.slot_like(held))
                .cloned()
                .unwrap_or_else(|| held.stock_of(scheme));
            shown.push(if part == *held { held.clone() } else { part });
        }
    }

    /// Hold a part of the type `slot` does from now on: the stock one, as a theme that brings a part
    /// is shown only once the window knows it.
    pub(crate) fn learn(&mut self, slot: &PartSlot) {
        for scheme in ColorScheme::ALL {
            self.get_mut(scheme).push(slot.stock_of(scheme));
        }
    }
}
