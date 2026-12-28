//! The anchored floating body: the widget and the press-outside policy.

pub(crate) mod popup_trigger;
pub(crate) mod trigger_row;

use std::rc::Rc;

use glam::Vec2;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::theme::popup::PopupTheme;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::overlay_scope::{Barrier, OverlayScope, OverlaySpec};
use crate::widget_core::widget::{MaterialBox, Widget};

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
/// A popup the caller shows is open while it records: its [`on_close`](crate::Response::on_close) tells the
/// app, which then leaves it out of the same frame's record.
///
/// ```
/// # use palantir::{Block, Button, Popup, Ui};
/// enum Action { Close, Pick }
///
/// fn panel(ui: &mut Ui<Action>, open: bool) {
///     if open {
///         Popup::new()
///             .show(ui, |ui| {
///                 let pick = Button::new().label("Pick").show(ui);
///                 pick.on_click(ui, |_| Action::Pick).closes_overlay(ui);
///             })
///             .response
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
    /// The panel of the theme slot of the widget over this popup, in place of [`Theme::popup`]'s.
    ///
    /// [`Theme::popup`]: crate::Theme::popup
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
            widget: Widget::vstack().sense(Sense::CLICK),
            panel: None,
            chrome: None,
            style: None,
        }
    }

    /// Per-instance override of [`Theme::popup`](crate::Theme::popup): the panel and padding a
    /// caller leaves unset. [`Self::chrome`] still wins.
    pub fn style(mut self, s: impl Into<Option<&'a PopupTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Paint `chrome` behind this widget; unset falls back to [`Theme::popup`](crate::Theme::popup)'s
    /// panel over its material. A chrome set here wears no material: a body that wants one draws it
    /// as a shape. [`Chrome::NONE`] suppresses the fallback.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
        chrome.validate();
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
            "{}",
            Layer::MAIN_IS_NO_OVERLAY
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
    /// # use palantir::{Anchor, Block, Configure, Popup, Text, Ui};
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
    pub fn beside<E>(mut self, target: &Response<E>, anchor: impl FnOnce(Rect) -> Anchor) -> Self {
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
    ) -> InnerResponse<R, OverlayClose> {
        let Self {
            place,
            click_outside,
            layer,
            landing,
            arrow_entry,
            mut widget,
            panel,
            chrome,
            style,
        } = self;
        let theme = Rc::clone(ui.recorder().theme());
        let slot = style.unwrap_or(&theme.popup);
        let panel = panel
            .unwrap_or(MaterialBox {
                chrome: &slot.panel,
                material: slot.material.as_ref(),
            })
            .unless(chrome.as_ref());
        panel.validate();
        // Resolved before the layer switch so the body and barrier ids are scoped to the
        // trigger's site, not the side layer's root.
        let id = widget.resolve(ui.recorder());
        let margin = widget.authored().margin().unwrap_or(Spacing::ZERO);
        let anchor = place.map(|place| {
            if let Some(widget) = place.widget {
                ui.recorder().hold_widget(widget);
            }
            Self::landed(ui.recorder(), id, place.anchor, margin)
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
        let opened = scope.opened();
        let shown = scope.record(ui, |ui| widget.record_box(ui, panel, body));
        if let Some(landing) = landing {
            if arrow_entry {
                landing.enter_by_arrow(ui.recorder(), id);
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

/// Where an open popup asked to sit, and where its first frame landed it.
#[derive(Clone, Copy, Debug)]
struct Landing {
    asked: Anchor,
    landed: Option<Vec2>,
}

impl Popup<'_> {
    /// The anchor the popup `id` records at. A point anchor (a context menu at the pointer) sits
    /// at `asked` on its first frame, then at the point that frame landed it
    /// ([`Anchor::held_at`]): the window shifts
    /// an anchored body to fit each frame, so a body that grows or shrinks would move under the
    /// pointer. Held there, it moves only when it stops fitting or is asked elsewhere. Win32's
    /// `TrackPopupMenu` places a menu at a point once
    /// (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-trackpopupmenu>). A
    /// rect anchor (a list under its button) is placed each frame, flipping to the other side if
    /// the body outgrows one. The anchor places the body's `margin` box, so the landed point is
    /// the body's rect grown by it.
    fn landed(ui: &mut Recorder, id: WidgetId, asked: Anchor, margin: Spacing) -> Anchor {
        if !asked.is_point() {
            return asked;
        }
        let held = ui
            .state::<Landing>(id)
            .copied()
            .filter(|landing| landing.asked == asked);
        let landed = match held {
            Some(Landing {
                landed: Some(point),
                ..
            }) => Some(point),
            // The popup recorded at `asked` last frame, so its rect is where it landed.
            Some(Landing { landed: None, .. }) => ui
                .response_for(id)
                .rect
                .map(|rect| rect.inflated_by(margin).min),
            None => None,
        };
        ui.set_state(id, Landing { asked, landed });
        landed.map_or(asked, |point| asked.held_at(point))
    }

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

#[cfg(test)]
mod tests;
