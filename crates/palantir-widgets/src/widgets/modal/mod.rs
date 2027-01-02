//! The centered dialog and its input-blocking barrier.

pub(crate) mod modal_theme;

use crate::layouts::stack::Stack;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::material_box::MaterialBox;
use crate::widgets::modal::modal_theme::ModalTheme;
use crate::widgets::valid;
use palantir_core::widget::{Barrier, ConfigureDefaults, OverlayScope, OverlaySpec, Widget};
use palantir_core::{
    Align, Chrome, ClickOutside, Configure, Layer, Layers, OverlayClose, Recording, Response,
    Sense, Sizing,
};

/// A centered dialog over a dimming, input-blocking barrier in [`Layer::Modal`].
/// The barrier or Esc closes it as [`OverlayClose::Dismissed`]
/// unless [`Self::click_outside`] blocks them; a widget in the body that
/// [closes it](palantir_core::Response::closes_overlay) does so from inside.
///
/// On the frame it opens, focus moves to its first Tab stop, however it was opened, as
/// WAI-ARIA's dialog pattern asks (<https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/>),
/// and returns to the widget that held it when the modal closes.
///
/// In the frame it opens, every light-dismiss overlay open before it closes as
/// [`OverlayClose::Dismissed`], except those it records inside:
/// such an overlay records collapsed, so the frame paints it gone. A menu on [`Layer::Menu`]
/// would otherwise sit above the scrim and take the first press; Windows ends a menu's mode as
/// a dialog activates. Record a modal before the overlays it may open over: one that already
/// recorded in the pass costs the frame a second pass.
///
/// A modal is open while it records: its [`on_close`](palantir_core::Response::on_close) tells the
/// app, which then leaves it out of the same frame's record.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Modal<'a> {
    widget: Widget,
    gap: f32,
    child_align: Align,
    chrome: Option<Chrome>,
    scrim: Option<Chrome>,
    click_outside: ClickOutside,
    style: Option<&'a ModalTheme>,
}

impl<'a> Modal<'a> {
    #[track_caller]
    /// A modal.
    pub fn new() -> Self {
        Self {
            widget: Widget::new().sense(Sense::ABSORB_POINTER),
            gap: 0.0,
            child_align: Align::default(),
            chrome: None,
            scrim: None,
            click_outside: ClickOutside::Dismiss,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::modal`]; [`Self::chrome`] and
    /// [`Self::scrim`] still win.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ModalTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Space between the children of the panel, one below another.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = domain::length(gap);
        self
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.child_align = align.into();
        self
    }

    /// Paints `chrome` as the panel chrome, which wears no material, in place of the theme's panel
    /// over its material; [`Chrome::NONE`] suppresses the themed chrome.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::style(&chrome);
        self.chrome = Some(chrome);
        self
    }

    /// The box the modal lays over the window behind its panel, defaulting to
    /// [`crate::WidgetsTheme::modal`]'s ([`ModalTheme::scrim`]) over its material; a scrim
    /// set here wears no material, and a color makes one that only dims.
    ///
    /// # Panics
    ///
    /// Panics unless `scrim` passes its checks, as a widget's `chrome` does.
    #[track_caller]
    pub fn scrim(mut self, scrim: Chrome) -> Self {
        valid::style(&scrim);
        self.scrim = Some(scrim);
        self
    }

    /// What a press on the barrier and Esc do: [`ClickOutside::Dismiss`], the default, closes it
    /// as [`OverlayClose::Dismissed`]; [`ClickOutside::Block`]
    /// swallows both and stays open, for a dialog the user must answer. A modal always blocks the
    /// layers below it; a [`Popup`](crate::Popup) is the overlay presses pass through.
    pub const fn click_outside(mut self, click_outside: ClickOutside) -> Self {
        self.click_outside = click_outside;
        self
    }

    /// Records the barrier and the panel with `body` inside.
    ///
    /// # Panics
    ///
    /// Unless the scrim and the panel hold the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn show<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, R> {
        let root_id = self.widget.resolve(ui.recorder());

        // `theme.panel` is still borrowed at `scope.record`, which owns `ui` mutably.
        let ui_theme = ui.recorder().theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&ui_theme.modal);
        let dim = MaterialBox {
            chrome: &theme.scrim,
            material: theme.scrim_material.as_ref(),
        }
        .unless(self.scrim.as_ref());
        let panel_box = MaterialBox {
            chrome: &theme.panel,
            material: theme.material.as_ref(),
        }
        .unless(self.chrome.as_ref());
        let theme_padding = theme.padding;
        let theme_min_width = theme.min_width;

        let panel = self
            .widget
            .id(root_id.with("panel"))
            .default_padding(theme_padding)
            .default_min_width(theme_min_width);

        // The root dims the surface and takes the press outside the panel.
        let mut root = Widget::new()
            .id(root_id)
            .size(Sizing::FILL)
            .visibility(panel.authored().visibility());
        let spec = OverlaySpec {
            layer: Layer::Modal,
            anchor: None,
            barrier: Barrier::Root(self.click_outside),
        };
        let scope = OverlayScope::claim(ui.recorder(), spec, &mut root);
        scope.record(ui, |ui| {
            let centered = Layers::new().child_align(Align::CENTER);
            root.record_material(ui, Some(dim.chrome), dim.material, centered, |ui| {
                let layout = Stack::col().gap(self.gap).child_align(self.child_align);
                panel.record_material(ui, Some(panel_box.chrome), panel_box.material, layout, body)
            })
        })
    }
}

impl Configure for Modal<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
