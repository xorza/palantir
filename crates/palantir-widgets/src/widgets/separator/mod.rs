//! The thin divider rule, on either axis.

pub(crate) mod separator_theme;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::separator::separator_theme::SeparatorTheme;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Leaf, Recorder, Widget};
use palantir_core::{Align, Axis, Chrome, Configure, HAlign, Response, RgbaF32, Sizing, VAlign};

/// A thin divider rule: the theme's `thickness` tall across the parent's width, or wide as a
/// column. Its long axis is `Hug` plus Stretch, so it fills the cross extent without leaking an
/// infinite size to a `Hug` ancestor. An explicit [`Configure::size`] replaces the default
/// size, and the stretch stays while its long axis is `Hug`, so
/// `.height(3.0)` is a 3 px horizontal rule across the parent. An
/// explicit [`Configure::align`] replaces the stretch on its axis only. Visuals:
/// [`crate::SeparatorTheme`].
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Separator<'a> {
    widget: Widget,
    axis: Axis,
    color: Option<RgbaF32>,
    style: Option<&'a SeparatorTheme>,
}

impl<'a> Separator<'a> {
    /// A horizontal rule.
    #[track_caller]
    pub fn horizontal() -> Self {
        Self::along(Axis::X)
    }

    /// A vertical rule.
    #[track_caller]
    pub fn vertical() -> Self {
        Self::along(Axis::Y)
    }

    /// A rule whose long axis is `axis`: [`Axis::X`] is [`Self::horizontal`]. By default it
    /// stretches along that axis and is its theme's thickness across it.
    #[track_caller]
    pub fn along(axis: Axis) -> Self {
        Self {
            widget: Widget::new(),
            axis,
            color: None,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::separator`];
    /// [`Self::color`] and [`Configure::size`] still win.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a SeparatorTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Line color, defaulting to the theme's.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        self.color = Some(domain::color(color));
        self
    }

    /// Records the rule.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response {
        let theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&theme.separator);
        let t = domain::length_at_least(theme.thickness, 0.0);
        let authored = self.widget.authored();
        let (long, stretch) = match self.axis {
            Axis::X => (authored.width(), Align::from(HAlign::Stretch)),
            Axis::Y => (authored.height(), Align::from(VAlign::Stretch)),
        };
        let mut widget = match self.axis {
            Axis::X => self.widget.default_height(t),
            Axis::Y => self.widget.default_width(t),
        };
        // The stretch serves a `Hug` long axis alone; over a sized one it would override the
        // caller's extent.
        if long.is_none_or(Sizing::is_hug) {
            widget = widget.default_align(stretch);
        }
        let chrome = Chrome::new(self.color.unwrap_or(theme.color));
        // Theme margin fills in only where the caller stayed silent.
        let widget = widget.default_margin(theme.margin);
        widget.show(ui, Some(&chrome), Leaf, |_| {})
    }
}

impl Configure for Separator<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
