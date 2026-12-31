//! The container widget of a stack, a wrapping stack or layers.

use std::convert::Infallible;

use crate::layouts::justify::Justify;
use crate::layouts::stack::Stack;
use crate::layouts::wrap_stack::WrapStack;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget, WidgetLayout};
use palantir_core::{Align, Axis, Chrome, Configure, Layers, Recording, Response};

/// The container widget: a stack, a wrapping stack, layers or a [layout](WidgetLayout) of your own,
/// chosen by constructor, with optional chrome ([`Self::chrome`]) and clip. Both default to `None`; `theme.panel_chrome`
/// and `theme.panel_clip` supply fallbacks.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Panel<L = Stack> {
    widget: Widget,
    layout: L,
    chrome: Option<Chrome>,
}

impl Panel<Stack> {
    /// Children left to right on one line.
    #[track_caller]
    pub fn hstack() -> Self {
        Self::new(Stack::row())
    }

    /// Children top to bottom in one column.
    #[track_caller]
    pub fn vstack() -> Self {
        Self::new(Stack::col())
    }

    /// Children in one line along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn along(axis: Axis) -> Self {
        Self::new(Stack::along(axis))
    }

    /// Space between siblings.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.layout = self.layout.gap(gap);
        self
    }

    /// Where the room goes that no child takes. One that [fills](palantir_core::Sizing::fill) takes
    /// it first, so this shares out what a maximum size leaves.
    pub const fn justify(mut self, justify: Justify) -> Self {
        self.layout = self.layout.justify(justify);
        self
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.layout = self.layout.child_align(align);
        self
    }
}

impl Panel<WrapStack> {
    /// HStack that wraps to a new row when the next child won't fit. [`gap`](Self::gap) spaces
    /// siblings, [`line_gap`](Self::line_gap) rows. Main-axis `Sizing::fill` is treated as `Hug`.
    #[track_caller]
    pub fn wrap_hstack() -> Self {
        Self::new(WrapStack::row())
    }

    /// VStack that wraps into new columns; `wrap_hstack` with axes swapped.
    #[track_caller]
    pub fn wrap_vstack() -> Self {
        Self::new(WrapStack::col())
    }

    /// A wrapping stack along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn wrap_along(axis: Axis) -> Self {
        Self::new(WrapStack::along(axis))
    }

    /// Space between siblings in a line.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.layout = self.layout.gap(gap);
        self
    }

    /// Space between the lines.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn line_gap(mut self, gap: f32) -> Self {
        self.layout = self.layout.line_gap(gap);
        self
    }

    /// Where the room goes that the children of a line leave.
    pub const fn justify(mut self, justify: Justify) -> Self {
        self.layout = self.layout.justify(justify);
        self
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.layout = self.layout.child_align(align);
        self
    }
}

impl Panel<Layers> {
    /// Layered children at the parent's inner top-left; the last paints on top.
    #[track_caller]
    pub fn zstack() -> Self {
        Self::new(Layers::new())
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.layout = self.layout.child_align(align);
        self
    }
}

impl<L: WidgetLayout> Panel<L> {
    /// A panel whose children `layout` places: one of your own, or a stack set up by hand.
    #[track_caller]
    pub fn new(layout: L) -> Self {
        Self {
            widget: Widget::new(),
            layout,
            chrome: None,
        }
    }

    /// Records the panel and its `body`.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<Infallible, R> {
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, self.layout, body)
    }

    /// Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses
    /// that.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::chrome(&chrome);
        self.chrome = Some(chrome);
        self
    }
}

impl<L> Configure for Panel<L> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
