//! A popup a trigger widget opens and closes by clicking.

use crate::widgets::popup::Popup;
use crate::widgets::popup::menu_landing::MenuLanding;
use crate::widgets::popup::popup_theme::PopupTheme;
use crate::widgets::popup::trigger_row::{Opening, OpensOn, Trigger, TriggerKind};
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{
    Align, Chrome, Configure, OverlayClose, Recording, Response, UiCommands, WidgetId, Window,
};

const KIND: TriggerKind = TriggerKind::of::<PopupTrigger<'static>>();

/// A [`Popup`] dropped below a trigger: a click opens it; a second click, an outside press,
/// Escape or a widget in the body that [closes it](Response::closes_overlay) closes it. The whole
/// protocol of a dropdown control ([`ComboBox`](crate::ComboBox), [`ColorButton`](crate::ColorButton), or an app's own
/// panel):
///
/// ```
/// # use palantir_core::{Configure, Ui};
/// # use palantir_widgets::{Button, PopupTrigger, Text};
/// # fn demo<A>(ui: &mut Ui<A>) {
/// let trigger = Button::new("Filters").show(ui);
/// PopupTrigger::on(&trigger).show(ui, |ui| {
///     Text::new("…").show(ui);
/// });
/// # }
/// ```
///
/// Open state lives in the state map under the trigger's id, as [`Menu`](crate::Menu)'s does, one
/// for each popup's own id, so two on one trigger open and close apart. A popup the app stops
/// recording is closed. A disabled trigger closes its popup, since the popup is a tree of its own
/// and would keep taking input.
///
/// Implements [`Configure`], forwarding to the popup; its id defaults to [`Self::popup_id`] of
/// the trigger's.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct PopupTrigger<'a> {
    trigger: Trigger,
    popup: Popup<'a>,
}

impl<'a> PopupTrigger<'a> {
    /// Attach a popup to the trigger whose response is `trigger`.
    pub fn on<E, R>(trigger: &Response<E, R>) -> Self {
        Self {
            trigger: Trigger::of(trigger),
            popup: Popup::new()
                .default_id(PopupTrigger::popup_id(trigger.id))
                .landing(MenuLanding::First),
        }
    }

    /// Per-instance override of [`WidgetsTheme::popup`](crate::WidgetsTheme::popup). See
    /// [`Popup::style`].
    ///
    /// # Panics
    ///
    /// As [`Popup::style`].
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a PopupTheme>>) -> Self {
        self.popup = self.popup.style(s);
        self
    }

    /// Space between the children, one below another.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.popup = self.popup.gap(gap);
        self
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.popup = self.popup.child_align(align);
        self
    }

    /// Paint `chrome` behind the popup. See [`Popup::chrome`].
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        self.popup = self.popup.chrome(chrome);
        self
    }

    /// Have a click of the trigger open the popup, and record it below the trigger while it is open:
    /// `inner` is what the body returned, `None` while the popup is closed.
    ///
    /// A popup opened from the keyboard (Space or Enter on the focused trigger, or
    /// [`Self::open`] with keyboard focus) takes focus on its first stop, as WAI-ARIA's menu
    /// button does; a click leaves focus on the trigger. Focus returns to the trigger on close.
    ///
    /// # Panics
    ///
    /// As [`Popup::show`].
    #[track_caller]
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, Option<R>> {
        self.show_as(ui, KIND, body)
    }

    /// [`Self::show`] with the open state kept for `kind`, that of the widget that wraps the trigger,
    /// reached through that widget's own `open`, `close` and `is_open` alone.
    #[track_caller]
    pub(crate) fn show_as<U: Recording, R>(
        mut self,
        ui: &mut U,
        kind: TriggerKind,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, Option<R>> {
        let closed = self.popup.configure().idle(ui.recorder());
        let body = |ui: &mut U| Some(body(ui));
        self.trigger
            .show(
                ui,
                kind,
                closed.id,
                Some(OpensOn::Click),
                || self.popup,
                body,
            )
            .unwrap_or_else(|| closed.making().with_inner(None))
    }
}

/// Driving a trigger's popup from outside, by the trigger's id.
impl PopupTrigger<'_> {
    /// The popup of the trigger `trigger`, unless its `Configure` names another.
    pub fn popup_id(trigger: WidgetId) -> WidgetId {
        trigger.with("popup")
    }

    /// Open the popup of the trigger `trigger`, e.g. from a keyboard shortcut: the first recorded
    /// of several on it. Nothing opens later where the next record shows none.
    pub fn open(commands: &mut UiCommands, trigger: WidgetId) {
        KIND.open(commands, trigger, Opening::Below);
    }

    /// Close the popup of the trigger `trigger`.
    pub fn close(commands: &mut UiCommands, trigger: WidgetId) {
        KIND.close(commands, trigger);
    }

    /// `true` while the popup of the trigger `trigger` is open; allocates no row.
    pub fn is_open(window: &Window, trigger: WidgetId) -> bool {
        KIND.is_open(window, trigger)
    }
}

/// Forwards to the popup this trigger drops.
impl Configure for PopupTrigger<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.popup.configure()
    }
}

#[cfg(test)]
mod tests;
