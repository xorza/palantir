//! The menu, its rows, and the rule between groups.

pub(crate) mod menu_item;
pub(crate) mod menu_separator;

use std::rc::Rc;

use glam::Vec2;

use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::axis::Axis;
use crate::primitives::math::domain::vec2;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::theme::Theme;
use crate::theme::menu::MenuTheme;
use crate::ui::commands::UiCommands;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::widget::{MaterialBox, Widget};
use crate::widgets::popup::Popup;
use crate::widgets::popup::trigger_row::{Opening, OpensOn, Trigger, TriggerOwner};

/// A menu: a popup of [`MenuItem`](crate::MenuItem) rows on [`Layer::Menu`], in the menu
/// look, whose rows the arrow keys walk. One type with two placements, as egui's
/// `Popup::context_menu` and `Popup::menu` are
/// (<https://docs.rs/egui/latest/egui/containers/struct.Popup.html>):
///
/// - [`Self::context`] opens it at the pointer on a right-click of its trigger;
/// - [`Self::below`] drops it below its trigger, which a click toggles, as a menu button's menu.
///
/// A trigger has one menu, so the two placements on one trigger share its open state and its id.
///
/// ```
/// # use palantir::{Button, Menu, Configure, MenuItem, Scroll, Sizing, Ui};
/// # fn demo<A>(ui: &mut Ui<A>, files: &[String]) {
/// let trigger = Button::new().label("…").show(ui);
/// Menu::context(&trigger)
///     .max_size((280.0, 400.0))
///     .show(ui, |ui| {
///         MenuItem::new("New file").show(ui);
///         Scroll::vertical()
///             .size((Sizing::FILL, Sizing::HUG))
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
/// The open state lives in the state map keyed off the trigger's id; [`Self::open`],
/// [`Self::open_at`], [`Self::close`] and [`Self::is_open`] drive it from outside, and
/// [`Self::for_id`] shows a menu only they open. [`Menu::at`] is a menu whose open state the
/// caller keeps, as a [`Popup`]'s is. Who keeps it is in the type, [`TriggerOwned`] or
/// [`CallerOwned`], so a trigger's menu answers `None` while closed and a caller's answers its
/// response outright.
///
/// Closes on outside-click, Esc, a clicked row, or a row's matching
/// [`Shortcut`](crate::Shortcut). A disabled trigger closes it.
///
/// [`Self::style`] restyles the panel only; pass sub-themes to the rows.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Menu<'a, O = TriggerOwned> {
    /// Who keeps the open state, so each `show` returns what its owner can answer.
    opener: O,
    landing: MenuLanding,
    /// The popup this menu is. Its anchor is set at `show`; a closed menu returns before
    /// recording.
    popup: Popup<'a>,
    style: Option<&'a MenuTheme>,
}

/// A [`Menu`] whose open state its trigger's row keeps, as [`Menu::context`], [`Menu::below`]
/// and [`Menu::for_id`] build one: its `show` answers `None` while closed.
#[derive(Clone, Copy, Debug)]
pub struct TriggerOwned {
    trigger: TriggerSource,
    opens: Option<OpensOn>,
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

/// A [`Menu`] whose open state the caller keeps, as [`Menu::at`] builds one: it shows at this
/// point on every `show`, which answers its response outright.
#[derive(Clone, Copy, Debug)]
pub struct CallerOwned(Vec2);

impl Menu<'_, TriggerOwned> {
    /// A menu on the trigger `trigger` that only [`Self::open`] or [`Self::open_at`] opens. Its id
    /// is [`Self::menu_id`] of the trigger's unless its `Configure` names another, settled here
    /// because the popup's `#[track_caller]` id would resolve to this line for every menu.
    pub fn for_id(trigger: WidgetId) -> Self {
        Self::on_trigger(trigger, TriggerSource::Id(trigger), None)
    }

    /// A context menu on the trigger whose response is `trigger`, which a right-click of it opens at
    /// the pointer.
    pub fn context<E>(trigger: &Response<E>) -> Self {
        let source = TriggerSource::Response(Trigger::of(trigger));
        Self::on_trigger(trigger.id, source, Some(OpensOn::SecondaryClick))
    }

    /// A menu dropped below the trigger whose response is `trigger`: a click opens it and a
    /// second closes it. It hangs from the trigger's rect each frame and flips above when it does
    /// not fit below.
    pub fn below<E>(trigger: &Response<E>) -> Self {
        let source = TriggerSource::Response(Trigger::of(trigger));
        Self::on_trigger(trigger.id, source, Some(OpensOn::Click))
    }

    fn on_trigger(id: WidgetId, trigger: TriggerSource, opens: Option<OpensOn>) -> Self {
        Self {
            opener: TriggerOwned { trigger, opens },
            landing: MenuLanding::First,
            popup: Popup::new().default_id(Menu::menu_id(id)),
            style: None,
        }
    }

    /// Record the menu while it is open; `None` while it is closed, as the body did not run. A menu
    /// opened while focus shows the ring (from the keyboard) takes focus on its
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
    ) -> Option<InnerResponse<R, OverlayClose>> {
        self.show_as(ui, TriggerOwner::Menu, body)
    }

    /// [`Self::show`] with a trigger's open state kept for `owner`, the widget that wraps the menu,
    /// reached through that widget's own `open`, `close` and `is_open` alone.
    #[track_caller]
    pub(crate) fn show_as<U: Recording, R>(
        self,
        ui: &mut U,
        owner: TriggerOwner,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let TriggerOwned { trigger, opens } = self.opener;
        let trigger = trigger.read(ui.recorder());
        let theme = Rc::clone(ui.recorder().theme());
        trigger.show(ui, owner, opens, || self.dressed(&theme), body)
    }

    /// Record the menu open below its trigger, for a widget that keeps the open state elsewhere, as a
    /// menu bar does; `None` while the trigger has no rect.
    #[track_caller]
    pub(crate) fn show_open<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let trigger = self.opener.trigger.read(ui.recorder());
        let theme = Rc::clone(ui.recorder().theme());
        trigger.show_open(ui, Opening::Below, || self.dressed(&theme), body)
    }

    /// Open the menu of the trigger `trigger` below it, as a click does.
    pub fn open(commands: &mut UiCommands, trigger: WidgetId) {
        TriggerOwner::Menu.open(commands, trigger, Opening::Below);
    }

    /// Open the menu of the trigger `trigger` at surface-space `point`, as a right-click does, or move
    /// the open one there.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `point` are [offsets](crate::widget::domain::is_offset).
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
}

impl Menu<'_, CallerOwned> {
    /// A menu at surface-space `point` whose open state the caller keeps: it shows on every
    /// `show`, as a [`Popup`] does, until its [`on_close`](Response::on_close) tells the app. Held
    /// where its first frame landed it.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `point` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn at(point: Vec2) -> Self {
        Self {
            opener: CallerOwned(vec2::offset(point)),
            landing: MenuLanding::First,
            popup: Popup::new(),
            style: None,
        }
    }

    /// Record the menu at its point.
    ///
    /// # Panics
    ///
    /// As [`Popup::show`].
    #[track_caller]
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R, OverlayClose> {
        let CallerOwned(point) = self.opener;
        let theme = Rc::clone(ui.recorder().theme());
        self.dressed(&theme)
            .anchor(Anchor::at_point(point))
            .show(ui, body)
    }
}

impl<'a, O> Menu<'a, O> {
    /// Per-instance override of [`Theme::menu`](crate::Theme::menu). Restyles the panel only.
    pub fn style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Paint `chrome` as the menu panel's chrome, which wears no material; the theme's `panel`
    /// over its `material` fills it when unset. [`Chrome::NONE`] suppresses it.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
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
    fn dressed<'t>(self, theme: &'t Theme) -> Popup<'t>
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
            .default_padding(menu.padding)
            .default_min_size(Size::new(menu.min_width, 0.0))
            .default_gap(menu.gap)
            .arrow_focus(Axis::Y)
    }
}

/// Forwards to the popup this menu wraps; the menu keeps no node of its own.
impl<O> Configure for Menu<'_, O> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.popup.configure()
    }
}

#[cfg(test)]
mod tests;
