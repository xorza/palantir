//! The container that puts each child at a point.

use std::convert::Infallible;

use crate::layouts::canvas_layout::CanvasLayout;

use crate::domain::vec2;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::valid;
use glam::Vec2;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Chrome, Configure, Recording, Response};

/// Children at the points their [`CanvasScope`] puts them at, each over the one before. It hugs as
/// far as they reach.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Canvas {
    widget: Widget,
    chrome: Option<Chrome>,
}

/// The body of a [`Canvas`] being recorded, which puts the children at their points. It holds the
/// record, so nothing nested in the canvas can put a child by it, as with a
/// [`GridScope`](crate::GridScope).
#[derive(Debug)]
pub struct CanvasScope<'u, U> {
    ui: &'u mut U,
}

impl<U: Recording> CanvasScope<'_, U> {
    /// The record, for what stands between the children: a shape of the canvas's own, a text to make.
    #[inline]
    pub const fn ui(&mut self) -> &mut U {
        self.ui
    }

    /// Records `body` with each widget it records in the canvas `pos` from its inner corner. One
    /// recorded outside any `at` stands in the corner.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `pos` are [offsets](palantir_core::widget::domain::is_offset).
    #[track_caller]
    pub fn at<R>(&mut self, pos: impl Into<Vec2>, body: impl FnOnce(&mut U) -> R) -> R {
        self.ui.with_child_data(vec2::offset(pos.into()), body)
    }
}

impl Canvas {
    /// A canvas that hugs its children.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::new(),
            chrome: None,
        }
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

    /// Records the canvas and its `body`, which puts each child by the scope it gets.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut CanvasScope<'_, U>) -> R,
    ) -> Response<Infallible, R> {
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, CanvasLayout, |ui| body(&mut CanvasScope { ui }))
    }
}

impl Configure for Canvas {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        &mut self.widget
    }
}
