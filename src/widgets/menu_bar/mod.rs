//! The application menu bar: a row of titles, each opening its menu, one open at a time.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::Theme;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::menu::MenuTheme;
use crate::theme::menu_bar::MenuBarTheme;
use crate::theme::selection::Selection;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::activation::Activation;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::{Configure, ConfigureDefaults};
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::overlay_response::OverlayResponse;
use crate::widget_core::overlay_scope::OverlayScope;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::popup::Popup;
use crate::widgets::popup::trigger_state::{Opening, TriggerState};
use glam::Vec2;
use std::mem;
use std::rc::Rc;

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
///         if MenuItem::new("Quit").show(ui).clicked() {
///             // …
///         }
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

/// What a [`MenuBar`] keeps between frames: the titles recorded, the one menu open, and the title
/// that held the focus and where the pointer was as the last `show` ended, so only a move of either
/// onto another title switches it.
#[derive(Debug, Default)]
struct MenuBarRow {
    /// Refilled each frame, so its buffer is reused.
    titles: Vec<WidgetId>,
    open: Option<OpenMenu>,
    focused: Option<WidgetId>,
    /// `None` with no menu open.
    pointer: Option<Vec2>,
}

impl MenuBarRow {
    /// The menu the bar `bar` has open; allocates no row.
    fn open_menu(window: &Window, bar: WidgetId) -> Option<OpenMenu> {
        window.state::<Self>(bar)?.open
    }
}

/// The bar's open menu: its title and the trigger state its popup settles.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OpenMenu {
    title: WidgetId,
    trigger: TriggerState,
}

impl OpenMenu {
    /// The menu of `title`, opening below it.
    const fn below(title: WidgetId) -> Self {
        Self {
            title,
            trigger: TriggerState::opened(Opening::Below),
        }
    }

    /// Whether the title or a row of the menu holds focus, which then goes along to the title of
    /// the menu that takes this one's place. Left behind, it would return to this title as the menu
    /// leaves, and pull the bar back.
    fn carries_focus(self, ui: &Recorder) -> bool {
        ui.focused() == Some(self.title) || ui.is_focus_within(Menu::menu_id(self.title))
    }
}

/// Where the bar sends its open menu this frame, settled before any title records.
#[derive(Clone, Copy, Debug)]
enum Switch {
    Keep,
    Close,
    Open(WidgetId),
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
        // The titles leave the row for their buffer; the open menu stays through the body, so
        // `MenuBar::open`, `close` and `is_open` called from a menu's body act on the bar as it
        // stands.
        let mut row = ui.with_state::<MenuBarRow, _>(bar, |_, row| MenuBarRow {
            titles: mem::take(&mut row.titles),
            open: row.open,
            focused: row.focused,
            pointer: row.pointer,
        });
        let mut open = row.open;
        if let Some(menu) = open {
            match switch(ui.recorder(), &row, menu.title) {
                Switch::Keep => {}
                Switch::Close => {
                    menu.trigger.release(ui.recorder());
                    open = None;
                }
                Switch::Open(next) => {
                    if menu.carries_focus(ui.recorder()) {
                        ui.recorder().set_focus(next);
                    }
                    menu.trigger.release(ui.recorder());
                    open = Some(OpenMenu::below(next));
                }
            }
        }
        if open != row.open {
            ui.with_state::<MenuBarRow, _>(bar, |_, row| row.open = open);
        }
        let mut titles = mem::take(&mut row.titles);
        titles.clear();

        let theme = Rc::clone(ui.recorder().theme());
        let style = self.style.unwrap_or(&theme.menu_bar);
        self.widget = self.widget.default_size(SizeSpec::FILL_W);
        self.widget
            .configure()
            .default_gap(style.gap)
            .default_padding(style.bar_padding);
        let (inner, step) = self.widget.record(ui, Some(&style.bar), |ui| {
            let mut menus = MenuBarMenus {
                ui,
                bar,
                theme: &theme,
                style,
                menu_style: self.menu_style,
                titles: &mut titles,
                step: 0,
            };
            let inner = body(&mut menus);
            (inner, menus.step)
        });
        let mut open = MenuBarRow::open_menu(ui.recorder(), bar);
        // A menu whose title this frame did not record closes.
        let at = open.and_then(|menu| titles.iter().position(|&title| title == menu.title));
        if let Some(menu) = open
            && at.is_none()
        {
            menu.trigger.release(ui.recorder());
            open = None;
        }
        if step != 0
            && let (Some(menu), Some(at)) = (open, at)
        {
            let len = titles.len();
            let to = (if step > 0 { at + 1 } else { at + len - 1 }) % len;
            // Past the only title there is nowhere to go, and focus stays on its row.
            if to != at {
                if menu.carries_focus(ui.recorder()) {
                    ui.recorder().move_focus_by_key(titles[to]);
                }
                menu.trigger.release(ui.recorder());
                open = Some(OpenMenu::below(titles[to]));
            }
        }
        // Read only while a menu is open: the read wakes a frame on every pointer move.
        let pointer = open.and_then(|_| ui.recorder().pointer_pos());
        let focused = focused_title(ui.recorder(), &titles);
        ui.with_state::<MenuBarRow, _>(bar, |_, row| {
            *row = MenuBarRow {
                titles,
                open,
                focused,
                pointer,
            };
        });
        InnerResponse {
            response: ui.recorder().response_for(bar),
            inner,
        }
    }
}

/// The title holding focus among `titles`, if one does.
fn focused_title(ui: &Recorder, titles: &[WidgetId]) -> Option<WidgetId> {
    let focus = ui.focused()?;
    titles.iter().copied().find(|&title| title == focus)
}

/// Where the open menu `open` goes. Focus moved to another title opens that one's menu; one that
/// still stands on it, as after a click on a title whose menu has closed, opens nothing. Then the pointer, while it is over the open menu's barrier and nothing covers that, as a dialog the
/// menu opened does: a click on the open title closes it and one on another title opens that one;
/// a move onto another title opens it. A pointer resting where it was when the menu opened moves
/// nothing.
fn switch(ui: &mut Recorder, row: &MenuBarRow, open: WidgetId) -> Switch {
    // A modal opened after the menu closes it before its title records, so the title drops its
    // open look in the same pass.
    if OverlayScope::cancelled(ui, Menu::menu_id(open)) {
        return Switch::Close;
    }
    let focused = focused_title(ui, &row.titles);
    if let Some(title) = focused
        && title != open
        && focused != row.focused
    {
        return Switch::Open(title);
    }
    let pointer = ui.pointer_pos();
    let Some(at) = pointer else {
        return Switch::Keep;
    };
    let Some(over) = row.titles.iter().copied().find(|&title| {
        ui.response_for(title)
            .rect
            .is_some_and(|rect| rect.contains(at))
    }) else {
        return Switch::Keep;
    };
    let barrier = ui.response_for(Popup::barrier_id(Menu::menu_id(open)));
    if !barrier.pointer_over {
        return Switch::Keep;
    }
    let press = barrier.left;
    let moved = row.pointer.is_some_and(|was| was != at);
    let to = if press.clicked() && over == open {
        Switch::Close
    } else if over != open && (press.clicked() || moved) {
        Switch::Open(over)
    } else {
        return Switch::Keep;
    };
    // The barrier took the press and the focus with it, which a press on a title gives the title.
    if press.held() || press.clicked() {
        ui.set_focus(over);
    }
    to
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
    /// Left (−1) or Right (+1) pressed in the open menu, else 0.
    step: i8,
}

impl<U: Recording> MenuBarMenus<'_, U> {
    /// Add a title reading `label`, and while its menu is open record `body` in it, where
    /// [`Recorder::close_overlay`] closes the menu, as an activated [`MenuItem`](crate::MenuItem) does.
    /// Returns the menu's [`OverlayResponse`], `None` while closed. The label names the menu, so
    /// it is one of a kind in its bar.
    pub fn menu<'l, R>(
        &mut self,
        label: impl Into<TextInput<'l>>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<OverlayResponse<R>> {
        let ui = &mut *self.ui;
        let label = ui.recorder().intern(label.into());
        let title = MenuBar::title_id(self.bar, ui.recorder().text(label));
        self.titles.push(title);
        let mut widget = Widget::leaf().id(title).sense(Sense::CLICK).focusable(true);
        let mut response = widget.activation_response(ui.recorder(), Activation::Button);
        let before = MenuBarRow::open_menu(ui.recorder(), self.bar);
        let here = before.filter(|open| open.title == title);
        // The APG menubar's title keys: Down opens the menu on its first item, Up on its last
        // (https://www.w3.org/WAI/ARIA/apg/patterns/menubar/). Read as the bar, whose arrow scope
        // takes the arrows.
        let mut landing = MenuLanding::First;
        if !response.disabled && here.is_none() && ui.recorder().holds_keys(title) {
            let down = ui
                .recorder()
                .shortcut_pressed(Shortcut::key(Key::ArrowDown));
            let up = ui.recorder().shortcut_pressed(Shortcut::key(Key::ArrowUp));
            if up {
                landing = MenuLanding::Last;
            }
            if (down || up) && !response.clicked() {
                ui.recorder().activate_by_key(&mut response);
            }
        }
        let plan =
            self.style
                .title
                .plan(&response, Selection::from(here.is_some()), self.theme.text);
        let look = widget.wear(ui.recorder(), plan);
        widget.record(ui, Some(&look.chrome), |ui| {
            ui.recorder()
                .add_shape(Shape::text(label, look.text.font()), look.text.color);
        });

        let mut step = 0;
        let settled = Menu::below(&response)
            .id(Menu::menu_id(title))
            .style(self.menu_style)
            .landing(landing)
            .settle(
                ui,
                here.map_or_else(TriggerState::default, |open| open.trigger),
                |ui| {
                    let inner = body(ui);
                    if ui.recorder().key_pressed(Key::ArrowLeft) {
                        step = -1;
                    } else if ui.recorder().key_pressed(Key::ArrowRight) {
                        step = 1;
                    }
                    inner
                },
            );
        // The menu's body may have driven the bar through `MenuBar::open` or `close`: what it
        // left stands; this title's outcome lands only on a slot the body left alone.
        if MenuBarRow::open_menu(ui.recorder(), self.bar) == before {
            let after = if settled.state.is_open() {
                // A title opening while another menu is open takes the bar's one slot.
                if let Some(other) = before.filter(|open| open.title != title) {
                    other.trigger.release(ui.recorder());
                }
                self.step = step;
                Some(OpenMenu {
                    title,
                    trigger: settled.state,
                })
            } else if here.is_some() {
                None
            } else {
                before
            };
            // Written only on a change, so a closed bar's titles write nothing.
            if after != before {
                ui.with_state::<MenuBarRow, _>(self.bar, |_, row| row.open = after);
            }
        }
        settled.response
    }
}

/// Driving a menu bar from outside, by the bar's id.
impl MenuBar<'static> {
    /// Open the menu of the bar `bar` whose title reads `label`, closing the one open; it
    /// records on the bar's next `show`. A label the bar does not show opens nothing.
    pub fn open(ui: &mut Recorder, bar: WidgetId, label: &str) {
        let next = Self::title_id(bar, label);
        ui.with_state::<MenuBarRow, _>(bar, |ui, row| {
            if let Some(open) = row.open.filter(|open| open.title != next) {
                if open.carries_focus(ui) && ui.response_for(next).rect.is_some() {
                    ui.set_focus(next);
                }
                open.trigger.release(ui);
            }
            if row.open.is_none_or(|open| open.title != next) {
                row.open = Some(OpenMenu::below(next));
            }
        });
    }

    /// Close the open menu of the bar `bar`, giving back the input it held at once. No-op if
    /// none is open.
    pub fn close(ui: &mut Recorder, bar: WidgetId) {
        if !Self::is_open(ui, bar) {
            return;
        }
        ui.with_state::<MenuBarRow, _>(bar, |ui, row| {
            if let Some(open) = row.open.take() {
                open.trigger.release(ui);
            }
        });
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
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
