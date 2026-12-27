//! The menu, its rows, and the rule between groups.

pub(crate) mod menu_item;
pub(crate) mod menu_separator;

use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::axis::Axis;
use crate::primitives::math::domain::vec2;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::theme::menu::MenuTheme;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::overlay_response::OverlayResponse;
use crate::widgets::popup::Popup;
use crate::widgets::popup::trigger_state::{
    Opening, Settled, TriggerFrame, TriggerRow, TriggerState,
};

use glam::Vec2;
use std::rc::Rc;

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
    /// Who keeps the open state, and what opened the menu this frame, so each `show` returns
    /// what its owner can answer.
    opener: O,
    landing: MenuLanding,
    /// The popup this menu is. Its anchor is set at `show`; a closed menu returns before
    /// recording. It owns the chrome too, so `.chrome(..)` and the theme fallback land in one
    /// place.
    popup: Popup<'a>,
    style: Option<&'a MenuTheme>,
}

/// A [`Menu`] whose open state its trigger's row keeps, as [`Menu::context`], [`Menu::below`]
/// and [`Menu::for_id`] build one: its `show` answers `None` while closed.
#[derive(Clone, Copy, Debug)]
pub struct TriggerOwned {
    trigger: TriggerSource,
    /// A right-click on the trigger this frame, which opens the menu at the pointer.
    at_pointer: bool,
}

/// What a menu knows of its trigger as it is built.
#[derive(Clone, Copy, Debug)]
enum TriggerSource {
    /// The trigger's response, read this frame.
    Response(TriggerFrame),
    /// Its id alone: its rect and whether it is disabled are read as the menu shows.
    Id(WidgetId),
}

impl TriggerOwned {
    /// The trigger's frame with what it opened this frame.
    fn opened(self, ui: &mut Recorder) -> TriggerFrame {
        let Self {
            trigger,
            at_pointer,
        } = self;
        let mut frame = match trigger {
            TriggerSource::Response(frame) => frame,
            TriggerSource::Id(id) => TriggerFrame::resting(&ui.response_for(id)),
        };
        if at_pointer {
            frame.opened = ui.pointer_pos().map(|p| Opening::At(vec2::offset(p)));
        }
        frame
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
        Self::on_trigger(trigger, TriggerSource::Id(trigger), false)
    }

    /// A context menu on the trigger whose response is `trigger`: `show` opens it at the pointer
    /// on a right-click.
    pub fn context(trigger: &Response) -> Self {
        Self::on_trigger(
            trigger.id,
            TriggerSource::Response(TriggerFrame::resting(trigger)),
            trigger.right.clicked(),
        )
    }

    /// A menu dropped below the trigger whose response is `trigger`: a click opens it and a
    /// second closes it. It hangs from the trigger's rect each frame and flips above when it does
    /// not fit below.
    pub fn below(trigger: &Response) -> Self {
        let frame = TriggerSource::Response(TriggerFrame::below(trigger));
        Self::on_trigger(trigger.id, frame, false)
    }

    fn on_trigger(id: WidgetId, trigger: TriggerSource, at_pointer: bool) -> Self {
        Self {
            opener: TriggerOwned {
                trigger,
                at_pointer,
            },
            landing: MenuLanding::First,
            popup: Popup::new().default_id(Menu::menu_id(id)),
            style: None,
        }
    }

    /// Record the menu and return the popup's outcome: `None` while closed, as the body did not
    /// run. A menu opened while focus shows the ring (from the keyboard) takes focus on its
    /// [landing](Self::landing) row, as WAI-ARIA's menu button does. Opened by the pointer, it
    /// leaves focus where it was, and the first Up or Down enters it. Focus returns on close.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<OverlayResponse<R>> {
        self.show_as::<_, Menu<'static>, R>(ui, body)
    }

    /// [`Self::show`] with a trigger's open state in the row of `K`, the widget that wraps the
    /// menu, reached through that widget's own `open`, `close` and `is_open` alone.
    pub(crate) fn show_as<U: Recording, K: 'static, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<OverlayResponse<R>> {
        let landing = self.landing;
        let response =
            self.opener
                .opened(ui.recorder())
                .show::<_, K, R>(ui, |ui| self.dressed(ui), body);
        landing.land(ui.recorder(), response.as_ref());
        response
    }

    /// [`Self::show`] over a `state` its owner keeps rather than the trigger's row, as a menu bar
    /// does; the state to keep comes back.
    pub(crate) fn settle<U: Recording, R>(
        self,
        ui: &mut U,
        state: TriggerState,
        body: impl FnOnce(&mut U) -> R,
    ) -> Settled<R> {
        let landing = self.landing;
        let settled =
            self.opener
                .opened(ui.recorder())
                .settle(ui, state, |ui| self.dressed(ui), body);
        landing.land(ui.recorder(), settled.response.as_ref());
        settled
    }

    /// Open the menu of the trigger `trigger` below it, as a click does. Idempotent.
    pub fn open(ui: &mut Recorder, trigger: WidgetId) {
        TriggerRow::<Menu<'static>>::open(ui, trigger, Opening::Below);
    }

    /// Open the menu of the trigger `trigger` at surface-space `point`, as a right-click does.
    /// Idempotent; repeated calls move an open menu.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `point` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn open_at(ui: &mut Recorder, trigger: WidgetId, point: Vec2) {
        TriggerRow::<Menu<'static>>::open(ui, trigger, Opening::At(vec2::offset(point)));
    }

    /// The menu of the trigger `trigger`, unless its `Configure` names another.
    pub fn menu_id(trigger: WidgetId) -> WidgetId {
        trigger.with("menu")
    }

    /// Close the menu of the trigger `trigger`, giving back the input it held at once. No-op if
    /// closed.
    pub fn close(ui: &mut Recorder, trigger: WidgetId) {
        TriggerRow::<Menu<'static>>::close(ui, trigger);
    }

    /// Whether the menu of the trigger `trigger` is open. Allocates no row.
    pub fn is_open(window: &Window, trigger: WidgetId) -> bool {
        TriggerRow::<Menu<'static>>::is_open(window, trigger)
    }
}

impl Menu<'_, CallerOwned> {
    /// A menu at surface-space `point` whose open state the caller keeps: it shows on every
    /// `show`, as a [`Popup`] does, and the caller stops showing it on the frame its response
    /// reads [`closed`](OverlayResponse::closed). Held where its first frame landed it.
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

    /// Record the menu at its point and return the popup's outcome, as [`Popup::show`] does.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> OverlayResponse<R> {
        let landing = self.landing;
        let CallerOwned(point) = self.opener;
        let response = self
            .dressed(ui.recorder())
            .anchor(Anchor::at_point(point))
            .show(ui, body);
        landing.land(ui.recorder(), Some(&response));
        response
    }
}

impl<'a, O> Menu<'a, O> {
    /// Per-instance override of [`Theme::menu`](crate::Theme::menu). Restyles the panel only.
    pub fn style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// The row focus lands on when the keyboard opens the menu; [`MenuLanding::First`] by default.
    pub const fn landing(mut self, landing: MenuLanding) -> Self {
        self.landing = landing;
        self
    }

    /// The popup on [`Layer::Menu`] in the menu look: the menu theme's panel, padding, row gap and
    /// minimum width, each unless the caller set it, and arrow keys walking the rows.
    fn dressed(self, ui: &Recorder) -> Popup<'a> {
        let theme = Rc::clone(ui.theme());
        let menu = self.style.unwrap_or(&theme.menu);
        self.popup
            .layer(Layer::Menu)
            .arrow_entry(self.landing)
            .default_panel(&menu.panel, menu.material.as_ref())
            .default_padding(menu.padding)
            .default_min_size(Size::new(menu.min_width, 0.0))
            .default_gap(menu.gap)
            .arrow_focus(Axis::Y)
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
}

/// Forwards to the popup this menu wraps; the menu keeps no node of its own.
impl<O> Configure for Menu<'_, O> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.popup.configure()
    }
}

#[cfg(test)]
mod tests;
