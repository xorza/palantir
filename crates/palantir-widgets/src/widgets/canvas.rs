//! The container that puts each child at a point.

use crate::layouts::canvas_layout::CanvasLayout;
use std::rc::Rc;

use crate::domain::vec2;
use crate::widgets::valid;
use glam::Vec2;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Chrome, Configure, InnerResponse, Recording};

/// Children at the points their [`CanvasScope`] puts them at, each over the one before. It hugs as
/// far as they reach.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Canvas {
    widget: Widget,
    chrome: Option<Chrome>,
}

/// Puts the children of a [`Canvas`], in the body of its [`show`](Canvas::show).
#[derive(Debug)]
pub struct CanvasScope(());

impl CanvasScope {
    /// Records `body` with each widget it records in the canvas `pos` from its inner corner. One
    /// recorded outside any `at` stands in the corner.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `pos` are [offsets](palantir_core::widget::domain::is_offset).
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "held for the call, so a body can't put what is no child of this canvas by it"
    )]
    #[track_caller]
    pub fn at<U: Recording, R>(
        &mut self,
        ui: &mut U,
        pos: impl Into<Vec2>,
        body: impl FnOnce(&mut U) -> R,
    ) -> R {
        ui.with_child_data(vec2::offset(pos.into()), body)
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
        body: impl FnOnce(&mut U, &mut CanvasScope) -> R,
    ) -> InnerResponse<R> {
        let theme = Rc::clone(ui.recorder().theme());
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, CanvasLayout, |ui| {
            body(ui, &mut CanvasScope(()))
        })
    }
}

impl Configure for Canvas {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        &mut self.widget
    }
}
