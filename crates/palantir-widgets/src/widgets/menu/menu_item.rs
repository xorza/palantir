//! One activatable row inside a menu.

use crate::layouts::justify::Justify;
use crate::layouts::stack::Stack;
use std::convert::Infallible;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::menu::menu_item_theme::MenuItemTheme;
use crate::widgets::text::Text;
use crate::widgets::tick;
use crate::widgets::valid;
use palantir_core::widget::{
    Activation, ConfigureDefaults, HandlerCtx, Leaf, On, Recorder, Selection, Widget, WidgetInput,
};
use palantir_core::{
    Configure, HAlign, OpenEdit, Response, Sense, Shortcut, TextInput, TextStyleOverrides, VAlign,
    WidgetId,
};

/// One row inside a [`Menu`](crate::Menu): a check-mark gutter and the label left, an optional
/// right-aligned shortcut hint. Activating it closes the overlay it sits in, a menu or any popup,
/// as egui's menu rows close their menu. A bound [`Self::shortcut`] synthesizes a click and
/// closes the menu (disabled rows don't intercept).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct MenuItem<'a> {
    widget: Widget,
    label: TextInput<'a>,
    shortcut: MenuShortcut,
    selection: Selection,
    checked: bool,
    style: Option<&'a MenuItemTheme>,
}

#[derive(Clone, Copy, Debug)]
enum MenuShortcut {
    None,
    Hint(Shortcut),
    Activate(Shortcut),
}

impl<'a> MenuItem<'a> {
    #[track_caller]
    /// An item with `label`.
    pub fn new(label: impl Into<TextInput<'a>>) -> Self {
        Self {
            widget: Widget::new().sense(Sense::CLICK).focusable(true),
            label: label.into(),
            shortcut: MenuShortcut::None,
            selection: Selection::Unselected,
            checked: false,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::menu`]'s `item`.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a MenuItemTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Whether the row is the pick, as the current choice of a combo list: it then wears
    /// [`MenuItemTheme::selected`] and ticks its check gutter, as a macOS menu ticks its picked
    /// item. Default `false`.
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selection = if selected {
            Selection::Selected
        } else {
            Selection::Unselected
        };
        self
    }

    /// Whether the row's setting is on, shown as a check mark in the gutter every row keeps left
    /// of its label so labels align, as macOS's `NSMenuItem.state`, WPF's `MenuItem.IsChecked`
    /// and Qt's checkable `QAction` show it. A [pick](Self::selected) ticks too and also wears
    /// the picked look. The caller flips its value on a click. Default `false`.
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Attach a keyboard shortcut: renders the platform-native hint (`⌘C` / `Ctrl+C`) and
    /// intercepts that keypress while the menu is open.
    pub const fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = MenuShortcut::Activate(shortcut);
        self
    }

    /// Show `shortcut` as the hint without binding it, for a chord something else already handles.
    pub const fn shortcut_hint(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = MenuShortcut::Hint(shortcut);
        self
    }

    /// Record the row; activating it closes the innermost overlay recording it.
    #[track_caller]
    pub fn show(mut self, ui: &mut Recorder) -> Response {
        // Single `response_for` probe: the body is decorative, so the response is identical
        // before and after the node records.
        let response = self.widget.activation_response(ui, Activation::Button);
        let id = response.id;
        let disabled = response.disabled;
        // A lit row, under the pointer or pressed, sits on a fill its resting hint ink may not
        // clear, so its hint takes the label's ink.
        let lit = response.is_hovered() || response.is_pressed();

        let theme = ui.theme_part::<WidgetsTheme>();
        let item = self.style.unwrap_or(&theme.menu.item);
        let shortcut_text = item.shortcut;
        let gap = item.gap;
        let check_gap = item.check_gap;
        let check_side = domain::length_at_least(item.check_size, 1.0);
        let ticked = self.checked || self.selection == Selection::Selected;
        let check = ticked.then_some(item.check_points);
        let check_width = item.check_width;
        let plan = item.plan(&response, self.selection, ui.theme().text);
        let look = self.widget.wear(ui, plan);
        let text_style = look.text;

        // Hug+Stretch+SpaceBetween: the row hugs content, arrange stretches it to the widest row,
        // and the lead stack and shortcut pin to opposite edges (Fill would leak INF).
        self.widget.configure().default_align(HAlign::Stretch);
        let row = Stack::row()
            .gap(gap)
            .justify(Justify::SpaceBetween)
            .child_align(VAlign::Center);

        let label = ui.intern(self.label);
        let shortcut = match self.shortcut {
            MenuShortcut::None => None,
            MenuShortcut::Hint(shortcut) => Some(shortcut),
            MenuShortcut::Activate(shortcut) => {
                let struck = On::Shortcut(shortcut, OpenEdit::Commit);
                response.handle(ui, struck, id, click_by_chord);
                Some(shortcut)
            }
        };
        let shortcut_label = shortcut.map(|s| ui.intern_fmt(format_args!("{s}")));

        let body = |ui: &mut Recorder| {
            let row = Stack::row().gap(check_gap).child_align(VAlign::Center);
            Widget::new()
                .id(id.with("lead"))
                .record(ui, None, row, |ui| {
                    Widget::new()
                        .id(id.with("check"))
                        .size((check_side, check_side))
                        .record(ui, None, Leaf, |ui| {
                            if let Some(points) = check {
                                tick::paint(ui, points, check_side, check_width, text_style.color);
                            }
                        });
                    Text::new(label)
                        .id(id.with("label"))
                        .style(&text_style)
                        .show(ui);
                });
            if let Some(s) = shortcut_label {
                // A disabled row's hint dims with its label, else it would be the brightest text.
                let overrides = if disabled || lit {
                    TextStyleOverrides {
                        color: None,
                        ..shortcut_text
                    }
                } else {
                    shortcut_text
                };
                Text::new(s)
                    .id(id.with("shortcut"))
                    .style(&overrides.apply(&text_style))
                    .show(ui);
            }
        };
        self.widget.record(ui, Some(&look.chrome), row, body);

        response.closes_overlay(ui)
    }
}

/// Click the row `id`, whose chord was struck.
fn click_by_chord(
    id: &mut WidgetId,
    (): &mut (),
    _: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, Infallible>,
) {
    ctx.commands.click(*id);
}

impl Configure for MenuItem<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}
