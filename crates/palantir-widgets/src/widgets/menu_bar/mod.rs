//! The application menu bar: a row of titles, each opening its menu, one open at a time.

pub(crate) mod menu_bar_theme;

use crate::layouts::stack::Stack;
use std::convert::Infallible;
use std::mem;

use glam::Vec2;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::menu_bar::menu_bar_theme::MenuBarTheme;
use crate::widgets::popup::Popup;
use crate::widgets::popup::menu_landing::MenuLanding;
use crate::widgets::valid;
use palantir_core::widget::{
    Activation, ConfigureDefaults, HandlerCtx, Leaf, On, OverlayScope, Selection, Widget,
    WidgetInput,
};
use palantir_core::{
    Axis, Configure, Key, OpenEdit, OverlayClose, PointerButton, PointerEvent, PointerWake,
    Recording, Response, Sense, Shape, Shortcut, Sizing, TextInput, UiCommands, VAlign, WidgetId,
    Window,
};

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
/// # use palantir_core::Ui;
/// # use palantir_widgets::{MenuBar, MenuItem};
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
    /// The title whose menu [`MenuBar::open`] asked for, until the bar records.
    asked: Option<WidgetId>,
}

/// The bar's open menu.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OpenMenu {
    title: WidgetId,
    landing: MenuLanding,
    /// Where the pointer was in the title as it opened: until it moves, it switches to no other
    /// menu.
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

    fn open(&mut self, window: &Window, title: WidgetId, landing: MenuLanding) {
        self.open = Some(OpenMenu {
            title,
            landing,
            pointer: window.response_for(title).pointer_local,
        });
    }

    /// Open the menu asked for, over what `window` shows as the bar records. Gives the title the
    /// focus goes along to.
    fn open_asked(&mut self, window: &Window) -> Option<WidgetId> {
        let next = self.asked.take()?;
        let carries = self.open.is_some_and(|open| open.carries_focus(window));
        if !self.is_at(next) {
            self.open(window, next, MenuLanding::First);
        }
        (carries && window.rect(next).is_some()).then_some(next)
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
                    && !window.response_for(title).disabled
                {
                    ctx.commands.focus(title);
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
                let to = if press.key == Key::ArrowRight {
                    (at + 1) % len
                } else if press.key == Key::ArrowLeft {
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
                    ctx.commands.focus(to);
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
                let still = open.pointer == window.response_for(open.title).pointer_local;
                // Nothing covers the barrier, as a dialog the menu opened does.
                if still || !window.response_for(barrier).pointer_over {
                    return;
                }
                let Some(over) = row
                    .title_at(window, at)
                    .filter(|&title| title != open.title)
                else {
                    return;
                };
                if open.carries_focus(window) || window.response_for(barrier).left.is_held() {
                    ctx.commands.focus(over);
                }
                row.open(window, over, MenuLanding::First);
            }
            _ => {}
        }
    }
}

impl<'a> MenuBar<'a> {
    /// A menu bar. Fills the width by default.
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::new().arrow_focus(Axis::X),
            style: None,
            menu_style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::menu_bar`], the bar and
    /// its titles; [`Self::menu_style`] restyles the menus.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a MenuBarTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Per-instance override of [`WidgetsTheme::menu`] for the menus the
    /// titles drop.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = valid::style(s);
        self
    }

    /// Record the bar and the menus `body` adds through [`MenuBarMenus::menu`].
    pub fn show<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut MenuBarMenus<'_, U>) -> R,
    ) -> Response<Infallible, R> {
        let response = self.widget.response(ui.recorder());
        let bar = response.id;
        let mut titles = ui.with_state::<MenuBarRow, _>(bar, |ui, row| {
            let ui = ui.recorder();
            if let Some(title) = row.open_asked(ui) {
                ui.focus(title);
            }
            mem::take(&mut row.titles)
        });
        titles.clear();

        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let style = self.style.unwrap_or(&theme.menu_bar);
        self.widget = self.widget.default_width(Sizing::FILL);
        self.widget.configure().default_padding(style.bar_padding);
        let row = Stack::row().gap(style.gap).child_align(VAlign::Center);
        let inner = self.widget.record(ui, Some(&style.bar), row, |ui| {
            for (key, landing) in [
                (Key::ArrowDown, MenuLanding::First),
                (Key::ArrowUp, MenuLanding::Last),
            ] {
                let struck = On::Shortcut(Shortcut::key(key), OpenEdit::Keep);
                let opens = BarPart::Bar(landing);
                response.handle(ui.recorder(), struck, opens, BarPart::update);
            }
            body(&mut MenuBarMenus {
                ui,
                bar: response,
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
        ui.recorder().response_for(bar).with_inner(inner)
    }
}

/// What [`MenuBar::show`] hands its body: the bar's titles, added by [`Self::menu`].
#[derive(Debug)]
pub struct MenuBarMenus<'u, U> {
    ui: &'u mut U,
    bar: Response,
    style: &'u MenuBarTheme,
    menu_style: Option<&'u MenuTheme>,
    titles: &'u mut Vec<WidgetId>,
}

impl<U: Recording> MenuBarMenus<'_, U> {
    /// Add a title reading `label`, and while its menu is open record `body` in it: `inner` is what
    /// the body returned, `None` while the menu is closed. The label names the menu, so it is one of a kind in its bar.
    pub fn menu<'l, R>(
        &mut self,
        label: impl Into<TextInput<'l>>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, Option<R>> {
        let ui = &mut *self.ui;
        let whole = self.bar;
        let bar = whole.id;
        let label = ui.recorder().intern(label.into());
        let title = MenuBar::title_id(bar, ui.recorder().text(label));
        self.titles.push(title);
        let mut widget = Widget::new().id(title).sense(Sense::CLICK).focusable(true);
        let response = widget.activation_response(ui.recorder(), Activation::Button);
        whole.handle(
            ui.recorder(),
            On::Input(title),
            BarPart::Title(title),
            BarPart::update,
        );
        let open = MenuBarRow::open_menu(ui.recorder(), bar).filter(|open| open.title == title);
        let menu = Menu::menu_id(title);
        // A modal opened after the menu closes it in this pass, so the title drops its open look too.
        let looks_open = open.is_some() && !OverlayScope::is_cancelled(ui.recorder(), menu);
        let ambient = ui.recorder().theme().text;
        let plan = self
            .style
            .title
            .plan(&response, Selection::from(looks_open), ambient);
        let look = widget.wear(ui.recorder(), plan);
        widget.record(ui, Some(&look.chrome), Leaf, |ui| {
            ui.recorder()
                .add_shape(Shape::text(label, look.text.font()), look.text.color);
        });

        let closed = Response::idle(menu).making().with_inner(None);
        let Some(open) = open else {
            return closed;
        };
        if response.disabled {
            ui.with_state::<MenuBarRow, _>(bar, |_, row| row.open = None);
            return closed;
        }
        let barrier = BarPart::Barrier(Popup::barrier_id(menu));
        let shown = Menu::below(&response)
            .id(menu)
            .style(self.menu_style)
            .landing(open.landing)
            .show_open(ui, |ui| {
                let inner = body(ui);
                // Taken from the menu's own layer, as the menu cuts the bar's off.
                whole.handle(
                    ui.recorder(),
                    On::Pointer(PointerWake::MOVE),
                    barrier,
                    BarPart::update,
                );
                inner
            });
        let ui = ui.recorder();
        let on_barrier = On::Input(Popup::barrier_id(menu));
        whole
            .handle(ui, On::Input(menu), BarPart::Menu(title), BarPart::update)
            .handle(ui, on_barrier, barrier, BarPart::update);
        shown
    }
}

/// Driving a menu bar from outside, by the bar's id.
impl MenuBar<'static> {
    /// Open the menu of the bar `bar` whose title reads `label`, closing the one open. A label the bar
    /// does not show opens nothing.
    pub fn open(commands: &mut UiCommands, bar: WidgetId, label: &str) {
        let next = Self::title_id(bar, label);
        commands.change_state::<MenuBarRow>(bar, move |row| row.asked = Some(next));
    }

    /// Close the open menu of the bar `bar`.
    pub fn close(commands: &mut UiCommands, bar: WidgetId) {
        commands.change_state::<MenuBarRow>(bar, |row| (row.open, row.asked) = (None, None));
    }

    /// Whether the bar `bar` has a menu open. Allocates no row.
    pub fn is_open(window: &Window, bar: WidgetId) -> bool {
        window
            .state::<MenuBarRow>(bar)
            .is_some_and(|row| row.open.is_some() || row.asked.is_some())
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
