//! [`Theme`]: the base theme and the look of every stock widget, as a file holds them.

pub(crate) mod widgets_theme;

use crate::theme::widgets_theme::WidgetsTheme;
use palantir_core::{BaseTheme, ColorScheme, Metrics, Palette, ThemeSet};

/// The theme of an app on the stock widgets, as a file holds it. An app with a part of its own adds
/// it: `ThemeSet::from(theme).with(part)`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// What the window shows, whichever widgets are in it.
    pub base: BaseTheme,
    /// The look of every stock widget.
    pub widgets: WidgetsTheme,
}

impl Theme {
    /// Assemble a full theme from a [`Palette`]'s colors and a [`Metrics`]' steps. The single
    /// source of the recipes: [`Self::stock`] is `from_parts` over a built-in palette and
    /// `Metrics::DEFAULT`.
    ///
    /// # Panics
    ///
    /// When `m`'s float material does not hold its kinds or its fill alpha is no fraction.
    #[track_caller]
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            base: BaseTheme::from_parts(p, m),
            widgets: WidgetsTheme::from_parts(p, m),
        }
    }

    /// The built-in look of `scheme`: its built-in palette over [`Metrics::DEFAULT`].
    pub fn stock(scheme: ColorScheme) -> Self {
        Self::from_parts(Palette::stock(scheme), &Metrics::DEFAULT)
    }
}

impl From<Theme> for ThemeSet {
    fn from(theme: Theme) -> Self {
        Self::new(theme.base).with(theme.widgets)
    }
}

#[cfg(test)]
mod tests;
