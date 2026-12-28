//! The application menu bar: a row of titles, each opening its menu, one open at a time.

use std::convert::Infallible;
use std::mem;
use std::rc::Rc;

use glam::Vec2;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::Theme;
use crate::theme::menu::MenuTheme;
use crate::theme::menu_bar::MenuBarTheme;
use crate::theme::selection::Selection;
use crate::ui::commands::UiCommands;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recording;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::route::{KeyMatch, On, OpenEdit};
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::{Configure, ConfigureDefaults};
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::overlay_scope::OverlayScope;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::popup::Popup;

/// A row of menu titles, each opening its [`MenuItem`](crate::MenuItem) rows below it, one menu
/// open at a time, as a desktop application's menu bar.
///
/// While a menu is open the bar tracks the pointer over its titles, as Qt's `QMenuBar` maps a
/// move to a title with `actionAt`: moving onto another title opens that one's menu. Left and
/// Right walk the titles, wrapping, as the
/// [WAI-ARIA menubar](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/) asks. A menu closes as
/// a [`Menu`] does: on Esc, a click outside, or a picked row.
///
/// ```
/// # use palantir::{MenuBar, MenuItem, Ui};
/// # fn demo<A>(ui: &mut Ui<A>) {
/// MenuBar::new().show(ui, |bar| {
///     bar.menu("File", |ui| {
///         MenuItem::new("Quit").show(ui);
///     });
///     bar.menu("Edit", |ui| {
///         MenuItem::new("Undo").show(ui);
///     });
/// });
/// # }
/// ```
///
/// Implements [`Configure`]: the bar is a horizontal stack of its titles, as wide as its parent
/// and on [`MenuBarTheme::bar`] unless set otherwise.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct MenuBar<'a> {
    widget: Widget,
    style: Option<&'a MenuBarTheme>,
    menu_style: Option<&'a MenuTheme>,
}

/// What a [`MenuBar`] keeps between frames: the titles recorded and the one menu open.
#[derive(Debug, Default)]
struct MenuBarRow {
    /// Refilled each frame, so its buffer is reused.
    titles: Vec<WidgetId>,
    open: Option<OpenMenu>,
}

/// The bar's open menu.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OpenMenu {
    title: WidgetId,
    landing: MenuLanding,
    /// Where the pointer was as it opened: until it moves, it switches to no other menu.
    pointer: Option<Vec2>,
}

impl MenuBarRow {
    /// The menu the bar `bar` has open; mints no row.
    fn open_menu(window: &Window, bar: WidgetId) -> Option<OpenMenu> {
        window.state::<Self>(bar)?.open
    }

    /// Whether the menu of `title` is the open one.
    fn is_at(&self, title: WidgetId) -> bool {
        self.open.is_some_and(|open| open.title == title)
    }

    const fn open(&mut self, window: &Window, title: WidgetId, landing: MenuLanding) {
        self.open = Some(OpenMenu {
            title,
            landing,
            pointer: window.input().peek_pointer_pos(),
        });
    }

    /// The title under `at`.
    fn title_at(&self, window: &Window, at: Vec2) -> Option<WidgetId> {
        self.titles
            .iter()
            .copied()
            .find(|&title| window.rect(title).is_some_and(|rect| rect.contains(at)))
    }
}

impl OpenMenu {
    /// Whether the title or a row of the menu holds focus, which then goes along to the title of
    /// the menu that takes this one's place. Left behind, it would return to this title as the menu
    /// leaves, and pull the bar back.
    fn carries_focus(self, window: &Window) -> bool {
        window.focused() == Some(self.title) || window.is_focus_within(Menu::menu_id(self.title))
    }
}

/// A part of a [`MenuBar`], and what its input does to the bar.
#[derive(Clone, Copy, Debug)]
enum BarPart {
    /// The bar itself, which a key opens the menu of the focused title by, on this row: Down on the
    /// first and Up on the last, the
    /// [APG menubar](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/)'s title keys.
    Bar(MenuLanding),
    /// A title: its click opens its menu, and the focus that comes to it does where another is open.
    Title(WidgetId),
    /// The open menu of the title: Left and Right walk to the next one, wrapping.
    Menu(WidgetId),
    /// The barrier under the open menu, which covers the bar: a click over another title opens that
    /// one's menu, and so does a move onto it.
    Barrier(WidgetId),
}

impl BarPart {
    fn update(
        &mut self,
        row: &mut MenuBarRow,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Infallible>,
    ) {
        let window = ctx.window;
        match (*self, input) {
            (Self::Bar(landing), WidgetInput::Key(_)) => {
                let focused = window.focused().filter(|focus| row.titles.contains(focus));
                if let Some(title) = focused
                    && !row.is_at(title)
                    && !window.input().is_disabled(title)
                {
                    ctx.commands.acted_by_key();
                    row.open(window, title, landing);
                }
            }
            (Self::Title(title), WidgetInput::Click(PointerButton::Left, _)) => {
                if row.is_at(title) {
                    row.open = None;
                } else {
                    row.open(window, title, MenuLanding::First);
                }
            }
            (Self::Title(title), WidgetInput::Focus(true)) => {
                if row.open.is_some_and(|open| open.title != title) {
                    row.open(window, title, MenuLanding::First);
                }
            }
            (Self::Menu(title), WidgetInput::Close(_)) => {
                if row.is_at(title) {
                    row.open = None;
                }
            }
            (Self::Menu(title), WidgetInput::Key(press)) => {
                let len = row.titles.len();
                let Some(at) = row.titles.iter().position(|&id| id == title) else {
                    return;
                };
                let to = if press.key.same_key(Key::ArrowRight) {
                    (at + 1) % len
                } else if press.key.same_key(Key::ArrowLeft) {
                    (at + len - 1) % len
                } else {
                    return;
                };
                // Past the only title there is nowhere to go, and focus stays on its row.
                if to == at {
                    return;
                }
                let to = row.titles[to];
                if row.open.is_some_and(|open| open.carries_focus(window)) {
                    ctx.commands.focus_by_key(to);
                }
                row.open(window, to, MenuLanding::First);
            }
            (Self::Barrier(_), WidgetInput::Click(PointerButton::Left, click)) => {
                if let Some(over) = row.title_at(window, click.at) {
                    if !row.is_at(over) {
                        row.open(window, over, MenuLanding::First);
                    }
                    // The barrier took the press and the focus with it, which a press on a title
                    // gives the title.
                    ctx.commands.focus(over);
                }
            }
            (Self::Barrier(barrier), WidgetInput::Pointer(PointerEvent::Moved(at))) => {
                let Some(open) = row.open else {
                    return;
                };
                // Nothing covers the barrier, as a dialog the menu opened does.
                if open.pointer == Some(at) || window.input().hovered() != Some(barrier) {
                    return;
                }
                let Some(over) = row
                    .title_at(window, at)
                    .filter(|&title| title != open.title)
                else {
                    return;
                };
                if open.carries_focus(window) || window.input().is_pressed(barrier) {
                    ctx.commands.focus(over);
                }
                row.open(window, over, MenuLanding::First);
            }
            _ => {}
        }
    }
}

impl<'a> MenuBar<'a> {
    /// A menu bar.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::hstack().arrow_focus(Axis::X),
            style: None,
            menu_style: None,
        }
    }

    /// Per-instance override of [`Theme::menu_bar`](crate::Theme::menu_bar), the bar and its
    /// titles; [`Self::menu_style`] restyles the menus.
    pub fn style(mut self, s: impl Into<Option<&'a MenuBarTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu) for the menus the titles drop.
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = s.into();
        self
    }

    /// Record the bar and the menus `body` adds through [`MenuBarMenus::menu`].
    pub fn show<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut MenuBarMenus<'_, U>) -> R,
    ) -> InnerResponse<R> {
        let bar = self.widget.resolve(ui.recorder());
        let mut titles = ui.with_state::<MenuBarRow, _>(bar, |_, row| mem::take(&mut row.titles));
        titles.clear();

        let theme = Rc::clone(ui.recorder().theme());
        let style = self.style.unwrap_or(&theme.menu_bar);
        self.widget = self.widget.default_size(SizeSpec::FILL_W);
        self.widget
            .configure()
            .default_gap(style.gap)
            .default_padding(style.bar_padding);
        let inner = self.widget.record(ui, Some(&style.bar), |ui| {
            for (key, landing) in [
                (Key::ArrowDown, MenuLanding::First),
                (Key::ArrowUp, MenuLanding::Last),
            ] {
                let opens = BarPart::Bar(landing);
                ui.recorder().handle(
                    On::Key(KeyMatch::Shortcut(Shortcut::key(key), OpenEdit::Keep)),
                    bar,
                    opens,
                    BarPart::update,
                );
            }
            body(&mut MenuBarMenus {
                ui,
                bar,
                theme: &theme,
                style,
                menu_style: self.menu_style,
                titles: &mut titles,
            })
        });
        ui.with_state::<MenuBarRow, _>(bar, |_, row| {
            // A menu whose title this frame did not record closes.
            row.open = row.open.filter(|open| titles.contains(&open.title));
            row.titles = titles;
        });
        InnerResponse {
            response: ui.recorder().response_for(bar),
            inner,
        }
    }
}

/// What [`MenuBar::show`] hands its body: the bar's titles, added by [`Self::menu`].
#[derive(Debug)]
pub struct MenuBarMenus<'u, U> {
    ui: &'u mut U,
    bar: WidgetId,
    theme: &'u Theme,
    style: &'u MenuBarTheme,
    menu_style: Option<&'u MenuTheme>,
    titles: &'u mut Vec<WidgetId>,
}

impl<U: Recording> MenuBarMenus<'_, U> {
    /// Add a title reading `label`, and while its menu is open record `body` in it; `None` while it
    /// is closed. The label names the menu, so it is one of a kind in its bar.
    pub fn menu<'l, R>(
        &mut self,
        label: impl Into<TextInput<'l>>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let ui = &mut *self.ui;
        let bar = self.bar;
        let label = ui.recorder().intern(label.into());
        let title = MenuBar::title_id(bar, ui.recorder().text(label));
        self.titles.push(title);
        let mut widget = Widget::leaf().id(title).sense(Sense::CLICK).focusable(true);
        let response = widget.activation_response(ui.recorder(), Activation::Button);
        ui.recorder().handle(
            On::Input(title),
            bar,
            BarPart::Title(title),
            BarPart::update,
        );
        let open = MenuBarRow::open_menu(ui.recorder(), bar).filter(|open| open.title == title);
        let menu = Menu::menu_id(title);
        // A modal opened after the menu closes it in this pass, so the title drops its open look too.
        let looks_open = open.is_some() && !OverlayScope::cancelled(ui.recorder(), menu);
        let plan = self
            .style
            .title
            .plan(&response, Selection::from(looks_open), self.theme.text);
        let look = widget.wear(ui.recorder(), plan);
        widget.record(ui, Some(&look.chrome), |ui| {
            ui.recorder()
                .add_shape(Shape::text(label, look.text.font()), look.text.color);
        });

        let open = open?;
        if response.disabled {
            ui.with_state::<MenuBarRow, _>(bar, |_, row| row.open = None);
            return None;
        }
        let barrier = BarPart::Barrier(Popup::barrier_id(menu));
        let shown = Menu::below(&response)
            .id(menu)
            .style(self.menu_style)
            .landing(open.landing)
            .show_open(ui, |ui| {
                let inner = body(ui);
                // Taken from the menu's own layer, as the menu cuts the bar's off.
                ui.recorder().handle(
                    On::Pointer(PointerWake::MOVE),
                    bar,
                    barrier,
                    BarPart::update,
                );
                inner
            })?;
        let ui = ui.recorder();
        ui.handle(On::Input(menu), bar, BarPart::Menu(title), BarPart::update);
        ui.handle(
            On::Input(Popup::barrier_id(menu)),
            bar,
            barrier,
            BarPart::update,
        );
        Some(shown)
    }
}

/// Driving a menu bar from outside, by the bar's id.
impl MenuBar<'static> {
    /// Open the menu of the bar `bar` whose title reads `label`, closing the one open. A label the bar
    /// does not show opens nothing.
    pub fn open(commands: &mut UiCommands, bar: WidgetId, label: &str) {
        let next = Self::title_id(bar, label);
        commands.change_state_in::<MenuBarRow>(bar, move |row, window, commands| {
            let carries = row.open.is_some_and(|open| open.carries_focus(window));
            if carries && window.rect(next).is_some() {
                commands.focus(next);
            }
            if !row.is_at(next) {
                row.open(window, next, MenuLanding::First);
            }
        });
    }

    /// Close the open menu of the bar `bar`.
    pub fn close(commands: &mut UiCommands, bar: WidgetId) {
        commands.change_state::<MenuBarRow>(bar, |row| row.open = None);
    }

    /// Whether the bar `bar` has a menu open. Allocates no row.
    pub fn is_open(window: &Window, bar: WidgetId) -> bool {
        MenuBarRow::open_menu(window, bar).is_some()
    }

    /// The title of the bar `bar`'s menu reading `label`. Keyed by its text, so a menu added or
    /// dropped before it leaves its hover, animation and open menu in place.
    pub fn title_id(bar: WidgetId, label: &str) -> WidgetId {
        bar.with(("menu-title", label))
    }
}

impl Configure for MenuBar<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
