//! The anchored floating body: the widget and the press-outside policy.

pub(crate) mod popup_theme;

pub(crate) mod menu_landing;
pub(crate) mod popup_trigger;
pub(crate) mod trigger_row;

use crate::layouts::stack::Stack;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::material_box::MaterialBox;
use crate::widgets::popup::menu_landing::MenuLanding;
use crate::widgets::popup::popup_theme::PopupTheme;
use crate::widgets::valid;
use palantir_core::widget::{
    Barrier, ConfigureDefaults, OverlayScope, OverlaySpec, Recorder, Widget,
};
use palantir_core::{
    Align, Anchor, Chrome, ClickOutside, Configure, Layer, OverlayClose, Recording, Rect, Response,
    Sense, WidgetId,
};

/// A side-layer container placed relative to a screen-space anchor, drawn above `Main`, escaping
/// ancestor clip. Placement uses the body's measured size, flipped or shifted to fit the
/// surface.
///
/// The layer is a field because this is the engine under every anchored overlay; a context menu
/// is a popup on [`Layer::Menu`].
///
/// Outside clicks follow [`ClickOutside`], [`ClickOutside::Dismiss`] by default: a full-surface
/// barrier sits under the body and the popup owns keyboard and pointer watches for everything
/// below it. Focus is unchanged. `click_outside(None)` takes neither.
///
/// A popup the caller shows is open while it records: its
/// [`on_close`](palantir_core::Response::on_close) tells the app, which then leaves it out of the
/// same frame's record.
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::{Block, Button, Popup};
/// enum Action { Close, Pick }
///
/// fn panel(ui: &mut Ui<Action>, open: bool) {
///     if open {
///         Popup::new()
///             .show(ui, |ui| {
///                 let pick = Button::new("Pick").show(ui);
///                 pick.on_click(ui, |_| Action::Pick).closes_overlay(ui);
///             })
///             .on_close(ui, |_| Action::Close);
///     }
/// }
/// ```
///
/// Implements [`Configure`].
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Popup<'a> {
    place: Option<Place>,
    click_outside: Option<ClickOutside>,
    layer: Layer,
    /// Where focus goes as the keyboard opens it; `None` leaves it where it is.
    landing: Option<MenuLanding>,
    /// Whether the first Up or Down moves the focus to [`Self::landing`] where the pointer opened it.
    arrow_entry: bool,
    widget: Widget,
    gap: f32,
    child_align: Align,
    /// The panel of the theme slot of the widget over this popup, in place of
    /// [`WidgetsTheme::popup`]'s.
    ///
    /// [`WidgetsTheme::popup`]: crate::WidgetsTheme::popup
    panel: Option<MaterialBox<'a>>,
    chrome: Option<Chrome>,
    style: Option<&'a PopupTheme>,
}

impl<'a> Popup<'a> {
    /// A popup at the surface origin, with the whole surface to fit in; [`Self::anchor`] places
    /// it.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            place: None,
            click_outside: Some(ClickOutside::Dismiss),
            layer: Layer::Popup,
            landing: None,
            arrow_entry: false,
            widget: Widget::new().sense(Sense::CLICK),
            gap: 0.0,
            child_align: Align::default(),
            panel: None,
            chrome: None,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::popup`]: the panel and
    /// padding a caller leaves unset. [`Self::chrome`] still wins.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a PopupTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Space between the children, one below another.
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

    /// Paint `chrome` behind this widget; unset falls back to
    /// [`WidgetsTheme::popup`]'s panel over its material. A chrome set here
    /// wears no material: a body that wants one draws it as a shape. [`Chrome::NONE`] suppresses
    /// the fallback.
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

    /// Record into `layer` rather than [`Layer::Popup`]; a context menu uses [`Layer::Menu`].
    /// Opened inside another overlay, the popup paints above it either way ([`Recorder::layer`]).
    ///
    /// # Panics
    ///
    /// For [`Layer::Main`], which is no overlay ([`Recorder::layer`]).
    #[track_caller]
    pub(crate) const fn layer(mut self, layer: Layer) -> Self {
        assert!(
            !matches!(layer, Layer::Main),
            "an overlay records above `Layer::Main`, which is ordinary content"
        );
        self.layer = layer;
        self
    }

    /// What a press outside the overlay does. Default [`ClickOutside::Dismiss`]; `None` lays no
    /// barrier and takes no keys, so presses and keys reach the layers below, as a toast lets
    /// them.
    pub fn click_outside(mut self, click_outside: impl Into<Option<ClickOutside>>) -> Self {
        self.click_outside = click_outside.into();
        self
    }

    pub(crate) const fn panel(mut self, panel: MaterialBox<'a>) -> Self {
        self.panel = Some(panel);
        self
    }

    /// Where the popup sits, at a point or a rect of the app's own; the surface origin when unset.
    /// [`Self::beside`] places it at a widget.
    pub const fn anchor(mut self, anchor: Anchor) -> Self {
        self.place = Some(Place {
            anchor,
            widget: None,
        });
        self
    }

    /// Place the popup at the widget whose response is `target`, where `anchor` puts it by that
    /// widget's rect. It follows the widget: a frame whose layout moves the widget records again,
    /// as does the one that first shows it, before which it has no rect:
    ///
    /// ```
    /// # use palantir_core::{Anchor, Configure, Ui};
    /// # use palantir_widgets::{Block, Popup, Text};
    /// # fn demo<A>(ui: &mut Ui<A>) {
    /// let target = Block::new().size((140.0, 48.0)).show(ui);
    /// Popup::new()
    ///     .beside(&target, |rect| Anchor::above(rect).with_gap(6.0))
    ///     .click_outside(None)
    ///     .show(ui, |ui| Text::new("…").show(ui));
    /// # }
    /// ```
    ///
    /// A [`PopupTrigger`](crate::PopupTrigger)'s popup follows its trigger by itself.
    pub fn beside<E, R>(
        mut self,
        target: &Response<E, R>,
        anchor: impl FnOnce(Rect) -> Anchor,
    ) -> Self {
        self.place = Some(Place {
            anchor: anchor(target.rect.unwrap_or_default()),
            widget: Some(target.id),
        });
        self
    }

    /// Record the overlay and its `body`.
    ///
    /// # Panics
    ///
    /// Unless the panel holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, R> {
        let Self {
            place,
            click_outside,
            layer,
            landing,
            arrow_entry,
            mut widget,
            gap,
            child_align,
            panel,
            chrome,
            style,
        } = self;
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let slot = style.unwrap_or(&theme.popup);
        let panel = panel
            .unwrap_or(MaterialBox {
                chrome: &slot.panel,
                material: slot.material.as_ref(),
            })
            .unless(chrome.as_ref());
        // Resolved before the layer switch so the body and barrier ids are scoped to the
        // trigger's site, not the side layer's root.
        let id = widget.resolve(ui.recorder());
        let anchor = place.map(|place| {
            if let Some(widget) = place.widget {
                track_anchor(ui.recorder(), widget);
            }
            place.anchor
        });
        let barrier_id = Self::barrier_id(id);
        // Takes the pointer and the keys from lower layers together, or neither.
        let barrier = match click_outside {
            Some(click_outside) => Barrier::Surface(barrier_id, click_outside),
            None => Barrier::None,
        };
        let spec = OverlaySpec {
            layer,
            anchor,
            barrier,
        };
        let scope = OverlayScope::claim(ui.recorder(), spec, &mut widget);

        widget
            .configure()
            .default_clip(theme.panel_clip)
            .default_padding(slot.padding);
        let opened = scope.is_opening();
        let shown = scope.record(ui, |ui| {
            let layout = Stack::col().gap(gap).child_align(child_align);
            widget.record_material(ui, Some(panel.chrome), panel.material, layout, body)
        });
        if let Some(landing) = landing {
            if arrow_entry {
                landing.enter_by_arrow(ui.recorder(), shown.making());
            }
            if opened {
                landing.land(ui.recorder(), id);
            }
        }
        shown
    }
}

/// Where a popup was asked to sit, and the widget it was asked to follow there.
#[derive(Clone, Copy, Debug)]
struct Place {
    anchor: Anchor,
    widget: Option<WidgetId>,
}

/// Record this frame again if its layout moves `widget`, which an overlay hangs from.
pub(crate) fn track_anchor(ui: &mut Recorder, widget: WidgetId) {
    ui.tracked(widget, |&widget, window| window.rect(widget));
}

impl Popup<'_> {
    pub(crate) const fn landing(mut self, landing: MenuLanding) -> Self {
        self.landing = Some(landing);
        self
    }

    pub(crate) const fn arrow_entry(mut self) -> Self {
        self.arrow_entry = true;
        self
    }

    pub(crate) fn barrier_id(id: WidgetId) -> WidgetId {
        id.with("barrier")
    }
}

impl Configure for Popup<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::widgets::popup::Popup;
    use palantir_core::Layer;

    impl Popup<'_> {
        /// `Popup::layer`, for a scene outside this crate.
        #[track_caller]
        pub const fn on_layer(self, layer: Layer) -> Self {
            self.layer(layer)
        }
    }
}

#[cfg(test)]
mod tests;
