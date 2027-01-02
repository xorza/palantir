//! The menu, its rows, and the rule between groups.

pub(crate) mod menu_theme;

pub(crate) mod menu_item_theme;

pub(crate) mod menu_item;
pub(crate) mod menu_separator;

use glam::Vec2;

use crate::domain::vec2;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::material_box::MaterialBox;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::popup::Popup;
use crate::widgets::popup::menu_landing::MenuLanding;
use crate::widgets::popup::trigger_row::{Opening, OpensOn, Trigger, TriggerOwner};
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Recorder, Widget};
use palantir_core::{
    Axis, Chrome, Configure, Layer, OverlayClose, Recording, Response, UiCommands, WidgetId, Window,
};

/// A menu: a popup of [`MenuItem`](crate::MenuItem) rows on [`Layer::Menu`], in the menu
/// look, whose rows the arrow keys walk. One type with two placements, as egui's
/// `Popup::context_menu` and `Popup::menu` are
/// (<https://docs.rs/egui/latest/egui/containers/struct.Popup.html>):
///
/// - [`Self::context`] opens it at the pointer on a right-click of its trigger;
/// - [`Self::below`] drops it below its trigger, which a click toggles, as a menu button's menu.
///
/// A trigger has one menu, so the two placements on one trigger share its open state and its id. A
/// widget that raises a menu of its own on a right click, as a [`TextEdit`](crate::TextEdit), gives
/// way to one put on it by [`Self::context`].
///
/// ```
/// # use palantir_core::{Configure, Sizing, Ui};
/// # use palantir_widgets::{Button, Menu, MenuItem, Scroll};
/// # fn demo<A>(ui: &mut Ui<A>, files: &[String]) {
/// let trigger = Button::new("…").show(ui);
/// Menu::context(&trigger)
///     .max_size((280.0, 400.0))
///     .show(ui, |ui| {
///         MenuItem::new("New file").show(ui);
///         Scroll::vertical()
///             .width(Sizing::FILL)
///             .show(ui, |ui| {
///                 for file in files {
///                     MenuItem::new(file).id_salt(file).show(ui);
///                 }
///             });
///     });
/// # }
/// ```
///
/// A menu that may outgrow the window wraps its rows in a [`Scroll`](crate::Scroll) of its own, as
/// above: which rows scroll and which stay is the body's to say.
///
/// The open state lives in the state map under the trigger's id, until the app stops recording the
/// menu; [`Self::open`], [`Self::open_at`], [`Self::close`] and [`Self::is_open`] drive it from
/// outside, and [`Self::for_id`] shows a menu only they open. A float whose open state the caller
/// keeps is a [`Popup`].
///
/// Closes on outside-click, Esc, a clicked row, or a row's matching
/// [`Shortcut`](palantir_core::Shortcut). A disabled trigger closes it.
///
/// [`Self::style`] restyles the panel only; pass sub-themes to the rows.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Menu<'a> {
    trigger: TriggerSource,
    /// Which click of the trigger opens it; `None` for one that only a call opens.
    opens: Option<OpensOn>,
    landing: MenuLanding,
    /// The popup this menu is. Its anchor is set at `show`; a closed menu returns before
    /// recording.
    popup: Popup<'a>,
    style: Option<&'a MenuTheme>,
}

/// What a menu knows of its trigger as it is built.
#[derive(Clone, Copy, Debug)]
enum TriggerSource {
    /// The trigger's response, read this frame.
    Response(Trigger),
    /// Its id alone: its rect and whether it is disabled are read as the menu shows.
    Id(WidgetId),
}

impl TriggerSource {
    fn read(self, ui: &Recorder) -> Trigger {
        match self {
            Self::Response(trigger) => trigger,
            Self::Id(id) => Trigger::of(&ui.response_for(id)),
        }
    }
}

impl<'a> Menu<'a> {
    /// A menu on the trigger `trigger` that only [`Self::open`] or [`Self::open_at`] opens. Its id
    /// is [`Self::menu_id`] of the trigger's unless its `Configure` names another, settled here
    /// because the popup's `#[track_caller]` id would resolve to this line for every menu.
    pub fn for_id(trigger: WidgetId) -> Self {
        Self::on_trigger(trigger, TriggerSource::Id(trigger), None)
    }

    /// A context menu on the trigger whose response is `trigger`, which a right-click of it opens at
    /// the pointer.
    pub fn context<E, R>(trigger: &Response<E, R>) -> Self {
        let source = TriggerSource::Response(Trigger::of(trigger));
        Self::on_trigger(trigger.id, source, Some(OpensOn::SecondaryClick))
    }

    /// A menu dropped below the trigger whose response is `trigger`: a click opens it and a
    /// second closes it. It hangs from the trigger's rect each frame and flips above when it does
    /// not fit below.
    pub fn below<E, R>(trigger: &Response<E, R>) -> Self {
        let source = TriggerSource::Response(Trigger::of(trigger));
        Self::on_trigger(trigger.id, source, Some(OpensOn::Click))
    }

    fn on_trigger(id: WidgetId, trigger: TriggerSource, opens: Option<OpensOn>) -> Self {
        Self {
            trigger,
            opens,
            landing: MenuLanding::First,
            popup: Popup::new().default_id(Menu::menu_id(id)),
            style: None,
        }
    }

    /// Record the menu while it is open: `inner` is what the body returned, `None` while the menu is
    /// closed. A menu opened while focus shows the ring (from the keyboard) takes focus on its
    /// [landing](Self::landing) row, as WAI-ARIA's menu button does. Opened by the pointer, it
    /// leaves focus where it was, and the first Up or Down enters it. Focus returns on close.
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
        self.show_as(ui, TriggerOwner::Menu, body)
    }

    /// [`Self::show`] with a trigger's open state kept for `owner`, the widget that wraps the menu,
    /// reached through that widget's own `open`, `close` and `is_open` alone.
    #[track_caller]
    pub(crate) fn show_as<U: Recording, R>(
        mut self,
        ui: &mut U,
        owner: TriggerOwner,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, Option<R>> {
        let closed = self.closed(ui.recorder());
        // An app records one by id for each of many items, so a closed one costs its two
        // lookups, open and asked for, and no theme or layout.
        if let TriggerSource::Id(id) = self.trigger
            && !owner.is_open(ui.recorder(), id)
        {
            return closed;
        }
        let trigger = self.trigger.read(ui.recorder());
        let opens = self.opens;
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let body = |ui: &mut U| Some(body(ui));
        trigger
            .show(ui, owner, closed.id, opens, || self.dressed(&theme), body)
            .unwrap_or(closed)
    }

    /// Record the menu open below its trigger, for a widget that keeps the open state elsewhere, as a
    /// menu bar does; closed while the trigger has no rect.
    #[track_caller]
    pub(crate) fn show_open<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, Option<R>> {
        let closed = self.closed(ui.recorder());
        let trigger = self.trigger.read(ui.recorder());
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let body = |ui: &mut U| Some(body(ui));
        trigger
            .show_open(ui, Opening::Below, || self.dressed(&theme), body)
            .unwrap_or(closed)
    }

    /// What a closed menu answers.
    fn closed<R>(&mut self, ui: &mut Recorder) -> Response<OverlayClose, Option<R>> {
        self.popup.configure().idle(ui).making().with_inner(None)
    }

    /// Open the menu of the trigger `trigger` below it, as a click does: the first recorded of
    /// several, a field's own only where the app puts none on it. Nothing opens later where the next
    /// record shows none.
    pub fn open(commands: &mut UiCommands, trigger: WidgetId) {
        TriggerOwner::Menu.open(commands, trigger, Opening::Below);
    }

    /// Open the menu of the trigger `trigger` at surface-space `point`, as a right-click does, or move
    /// the open one there.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `point` are [offsets](palantir_core::widget::domain::is_offset).
    #[track_caller]
    pub fn open_at(commands: &mut UiCommands, trigger: WidgetId, point: Vec2) {
        let opening = Opening::At(vec2::offset(point));
        TriggerOwner::Menu.open(commands, trigger, opening);
    }

    /// The menu of the trigger `trigger`, unless its `Configure` names another.
    pub fn menu_id(trigger: WidgetId) -> WidgetId {
        trigger.with("menu")
    }

    /// Close the menu of the trigger `trigger`.
    pub fn close(commands: &mut UiCommands, trigger: WidgetId) {
        TriggerOwner::Menu.close(commands, trigger);
    }

    /// Close the menu of the trigger `trigger` from its record, which then shows none.
    pub(crate) fn close_now(ui: &mut Recorder, trigger: WidgetId) {
        TriggerOwner::Menu.close_now(ui, trigger);
    }

    /// Whether the menu of the trigger `trigger` is open. Allocates no row.
    pub fn is_open(window: &Window, trigger: WidgetId) -> bool {
        TriggerOwner::Menu.is_open(window, trigger)
    }

    /// Per-instance override of [`WidgetsTheme::menu`]. Restyles the panel
    /// only.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Paint `chrome` as the menu panel's chrome, which wears no material; the theme's `panel`
    /// over its `material` fills it when unset. [`Chrome::NONE`] suppresses it.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        self.popup = self.popup.chrome(chrome);
        self
    }

    /// The row focus lands on when the keyboard opens the menu; [`MenuLanding::First`] by default.
    pub const fn landing(mut self, landing: MenuLanding) -> Self {
        self.landing = landing;
        self
    }

    /// The popup on [`Layer::Menu`] in the menu look: the menu theme's panel, padding, row gap and
    /// minimum width, each unless the caller set it, and arrow keys walking the rows.
    fn dressed<'t>(self, theme: &'t WidgetsTheme) -> Popup<'t>
    where
        'a: 't,
    {
        let menu = self.style.unwrap_or(&theme.menu);
        self.popup
            .layer(Layer::Menu)
            .landing(self.landing)
            .arrow_entry()
            .panel(MaterialBox {
                chrome: &menu.panel,
                material: menu.material.as_ref(),
            })
            .gap(menu.gap)
            .default_padding(menu.padding)
            .default_min_width(menu.min_width)
            .arrow_focus(Axis::Y)
    }
}

/// Forwards to the popup this menu wraps; the menu keeps no node of its own.
impl Configure for Menu<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.popup.configure()
    }
}

#[cfg(test)]
mod tests;
