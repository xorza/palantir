//! [`ThemePair`]: a window's theme for each color scheme.

use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
use crate::theme::part_slot::PartSlot;
use crate::theme::theme_set::ThemeSet;

/// A window's theme for each [`ColorScheme`]; the resolved scheme picks the one its widgets read.
#[derive(Debug)]
pub(crate) struct ThemePair {
    light: HeldTheme,
    dark: HeldTheme,
}

impl ThemePair {
    /// The stock theme of each scheme, with no part known yet.
    pub(crate) fn stock() -> Self {
        Self {
            light: HeldTheme::stock(ColorScheme::Light),
            dark: HeldTheme::stock(ColorScheme::Dark),
        }
    }

    pub(crate) const fn get(&self, scheme: ColorScheme) -> &HeldTheme {
        match scheme {
            ColorScheme::Light => &self.light,
            ColorScheme::Dark => &self.dark,
        }
    }

    pub(crate) const fn get_mut(&mut self, scheme: ColorScheme) -> &mut HeldTheme {
        match scheme {
            ColorScheme::Light => &mut self.light,
            ColorScheme::Dark => &mut self.dark,
        }
    }
}

/// The theme of one scheme: the one the app gave, and what the window shows of it, which holds each
/// part the window knows, the stock one where the app's theme lacks it.
#[derive(Debug)]
pub(crate) struct HeldTheme {
    scheme: ColorScheme,
    pub(crate) given: LoadedTheme,
    pub(crate) set: ThemeSet,
}

impl HeldTheme {
    fn stock(scheme: ColorScheme) -> Self {
        Self {
            scheme,
            given: LoadedTheme::default(),
            set: ThemeSet::new(BaseTheme::stock(scheme)),
        }
    }

    /// Write into `shown` what the window shows of `theme`: the parts [`Self::set`] holds, in its
    /// order. A part equal to the held one stays the held one.
    pub(crate) fn resolve(&self, theme: &LoadedTheme, shown: &mut ThemeSet) {
        match theme.get() {
            Some(theme) => shown.restart(theme.base()),
            None => shown.restart(&BaseTheme::stock(self.scheme)),
        }
        for held in self.set.slots() {
            shown.push(match part_like(theme, held) {
                Some(given) if given == held => held.clone(),
                Some(given) => given.clone(),
                None if part_like(&self.given, held).is_none() => held.clone(),
                None => held.stock_of(self.scheme),
            });
        }
    }

    /// Hold a part of the type `slot` does from now on: the stock one, as a theme that brings a part
    /// is given only once the window knows it.
    pub(crate) fn learn(&mut self, slot: &PartSlot) {
        self.set.push(slot.stock_of(self.scheme));
    }
}

fn part_like<'a>(theme: &'a LoadedTheme, slot: &PartSlot) -> Option<&'a PartSlot> {
    theme.get()?.slot_like(slot)
}
