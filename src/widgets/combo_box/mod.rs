//! The drop-down selector: a trigger that opens a popup list, and the
//! open/closed flag one trigger site keeps between frames.

use std::convert::Infallible;
use std::rc::Rc;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::line_style::{LineCap, LineJoin};
use crate::primitives::paint::stroke::Stroke;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::theme::button::ButtonTheme;
use crate::theme::combo_box::ComboBoxTheme;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::menu::MenuTheme;
use crate::theme::selection::Selection;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::activation::Activation;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::popup::trigger_row::{Opening, TriggerRow};
use crate::widgets::scroll::Scroll;
use crate::widgets::text::Text;

/// A dropdown selector: a button-styled trigger showing the current choice, opening a [`Menu`]
/// list on click. A click on a row closes the list and hands that option over, as a change and a
/// commit, unless it is the one selected:
///
/// ```
/// # use palantir::{ComboBox, Ui};
/// enum Action { Unit(&'static str) }
///
/// fn unit(ui: &mut Ui<Action>, unit: &&'static str) {
///     ComboBox::new(unit, ["px", "mm", "in"]).show(ui).on_change(ui, Action::Unit);
/// }
/// ```
///
/// The option itself, not its index, which an app would look up in a list that may have changed. It
/// owns what it names: over names the app borrows, make the option an id and read the name in
/// [`labeled`](Self::labeled). A click outside or Esc dismisses. Open state lives in the state map
/// keyed off the combo's id; [`ComboBoxList::open`], [`ComboBoxList::close`] and
/// [`ComboBoxList::is_open`] drive it from outside.
///
/// A `selected` no option equals shows its own label and marks no row.
///
/// The trigger reuses [`crate::Theme::button`]; the list is a [`Menu`] of [`MenuItem`] rows
/// ([`crate::Theme::menu`]).
///
/// `options` is any collection that yields the values again when cloned: an array of `Copy`
/// values, `slice.iter().copied()`, a range. A closed combo walks it once to
/// find the pick and reads exactly one label; an open one walks it once more for the rows.
/// [`new`](Self::new) takes values that *are* text (`&str`, `&String`), [`labeled`](Self::labeled)
/// values that carry it.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ComboBox<'a, T, I, L> {
    widget: Widget,
    selected: &'a T,
    options: I,
    label: L,
    style: Option<&'a ComboBoxTheme>,
    button_style: Option<&'a ButtonTheme>,
    menu_style: Option<&'a MenuTheme>,
}

impl<'a, T, I> ComboBox<'a, T, I, fn(&T) -> T>
where
    T: PartialEq + Clone + 'static,
    I: IntoIterator<Item = T> + Clone,
{
    /// A dropdown over options that are themselves text, `selected` holding one of them.
    #[track_caller]
    pub fn new<'t>(selected: &'a T, options: I) -> Self
    where
        T: Into<TextInput<'t>>,
    {
        Self::labeled(selected, options, T::clone)
    }
}

impl<'a, 't, T, I, L, S> ComboBox<'a, T, I, L>
where
    T: PartialEq + Clone + 'static,
    I: IntoIterator<Item = T> + Clone,
    L: Fn(&T) -> S,
    S: Into<TextInput<'t>>,
{
    /// A dropdown over options that *carry* a label: `label` gives each one's text, from the option
    /// or from a table of the app's.
    #[track_caller]
    pub fn labeled(selected: &'a T, options: I, label: L) -> Self {
        Self {
            // Alt+Down, the arrows, Home and End are `CARET`; the activation keys add `SPACE` and
            // `ENTER` in `show`.
            widget: Widget::hstack()
                .sense(Sense::CLICK)
                .focusable(true)
                .input_scope(KeyFilter::CARET),
            selected,
            options,
            label,
            style: None,
            button_style: None,
            menu_style: None,
        }
    }

    /// Per-instance override of [`Theme::combo_box`](crate::Theme::combo_box), the widget's own
    /// geometry. [`Self::button_style`] restyles the trigger chrome, [`Self::menu_style`] the list.
    pub fn style(mut self, s: impl Into<Option<&'a ComboBoxTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Per-instance override of [`Theme::button`](crate::Theme::button), which the trigger paints as.
    pub fn button_style(mut self, s: impl Into<Option<&'a ButtonTheme>>) -> Self {
        self.button_style = s.into();
        self
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu), which the list is a menu in.
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = s.into();
        self
    }

    /// Record the trigger, whose response this is, and the list while it is open. The list marks
    /// the pick, and one longer than the room beside the trigger scrolls, opening at the pick.
    /// Focused, it takes the keys of the WAI-ARIA APG's select-only combobox: Space, Enter,
    /// Alt+Down and Down open the list on the pick, Up and Home on its first row, and End on its
    /// last. No key changes the pick while the list is closed, so the value never changes where the
    /// user cannot see the list
    /// ([APG](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-select-only/)).
    #[track_caller]
    pub fn show(mut self, ui: &mut Recorder) -> Response<Edit<T>> {
        let response = self.widget.activation_response(ui, Activation::Button);
        let id = response.id;
        let list = ComboBoxList::menu_id(id);
        let shown = self
            .options
            .clone()
            .into_iter()
            .position(|option| option == *self.selected);
        let landing = shown.map_or(MenuLanding::First, |pick| {
            MenuLanding::Row(option_id(list, pick))
        });
        ui.behave(id, id, OpensByKey);

        // Trigger chrome from the button theme, as in `Button`; one handle, as `record` owns `ui`.
        let theme = Rc::clone(ui.theme());
        let slot = self.button_style.unwrap_or(&theme.button);
        let plan = slot.plan(&response, Selection::Unselected, theme.text);
        let look = self.widget.wear(ui, plan);

        let geometry = self.style.unwrap_or(&theme.combo_box);
        self.widget
            .configure()
            .default_justify(Justify::SpaceBetween)
            .default_child_align(VAlign::Center)
            .default_gap(geometry.gap);

        let arrow_color = look.text.color;
        let text_style = look.text;
        // Interned: the label borrows from the caller's value, not `'static`.
        let label = ui.intern((self.label)(self.selected));

        self.widget.record(ui, Some(&look.chrome), |ui| {
            Text::new(label)
                .id(id.with("label"))
                .style(&text_style)
                .show(ui);

            let arrow = Widget::leaf()
                .id(id.with("arrow"))
                .size(geometry.arrow_size);
            arrow.record(ui, None, |ui| {
                let points = geometry.chevron_points();
                ui.add_shape(
                    Shape::polyline(&points),
                    Stroke::new(arrow_color, geometry.arrow_width)
                        .with_cap(LineCap::Round)
                        .with_join(LineJoin::Round),
                );
            });
        });

        let options = self.options;
        let label = self.label;
        let menu_gap = self.menu_style.unwrap_or(&theme.menu).gap;
        let row_style = self.menu_style.map(|menu| &menu.item);
        let pick = shown.map(|pick| option_id(list, pick));
        // A dropdown is at least as wide as its trigger, whole where a clip cuts it, an explicit set
        // that outranks `MenuTheme::min_width`, and no wider than the window.
        let trigger_w = response
            .layout_rect
            .map_or(0.0, |rect| rect.size.w * response.transform.scale())
            .min(ui.display().logical_rect().size.w);
        Menu::below(&response)
            .id(list)
            .style(self.menu_style)
            .landing(landing)
            .min_size((trigger_w, 0.0))
            .show_as::<_, ComboBoxList, _>(ui, |ui| {
                Scroll::vertical()
                    .id(list.with("rows"))
                    .size((Sizing::FILL, Sizing::HUG))
                    .gap(menu_gap)
                    .overlay_bars()
                    .reveal_first(pick)
                    .show(ui, |ui| {
                        for (idx, option) in options.into_iter().enumerate() {
                            let label = ui.intern(label(&option));
                            let row = option_id(list, idx);
                            let selected = shown == Some(idx);
                            if !selected {
                                ui.behave(row, id, PicksOption(option));
                            }
                            MenuItem::new(label)
                                .id(row)
                                .style(row_style)
                                .selected(selected)
                                .show(ui);
                        }
                    });
            });

        response.making()
    }
}

/// Hands over the option of the row it is of.
#[derive(Debug)]
struct PicksOption<T>(T);

impl<T: Clone + 'static> Behavior for PicksOption<T> {
    type State = ();
    type Event = Edit<T>;

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<T>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            Edit::step(self.0.clone(), edits);
        }
    }
}

/// Opens the list on the key of a closed combo box, each on its row.
#[derive(Debug)]
struct OpensByKey;

impl Behavior for OpensByKey {
    type State = TriggerRow<ComboBoxList>;
    type Event = Infallible;

    fn update(
        &mut self,
        row: &mut TriggerRow<ComboBoxList>,
        input: WidgetInput<'_>,
        _: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        let WidgetInput::Key(&press) = input else {
            return;
        };
        let struck = |shortcut: Shortcut| shortcut.matches(press);
        let landing = if struck(Shortcut::key(Key::ArrowDown))
            || struck(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown))
        {
            None
        } else if struck(Shortcut::key(Key::ArrowUp)) || struck(Shortcut::key(Key::Home)) {
            Some(MenuLanding::First)
        } else if struck(Shortcut::key(Key::End)) {
            Some(MenuLanding::Last)
        } else {
            return;
        };
        if !row.is_shown() {
            commands.acted_by_key();
            row.put(Opening::Below, landing);
        }
    }
}

/// The list of a [`ComboBox`], driven from outside by the combo's id. Not generic over the
/// combo's options, so a call names no option type. The list records under [`Self::menu_id`] of
/// the combo's.
#[derive(Debug)]
pub struct ComboBoxList;

impl ComboBoxList {
    /// The list of the combo box `combo`. Its own derivation, not [`Menu::menu_id`] of the combo's,
    /// which a context menu an app puts on the combo takes: the two overlays open together and
    /// record under two ids.
    pub fn menu_id(combo: WidgetId) -> WidgetId {
        combo.with("combo-list")
    }

    /// Open the list of the combo box `id`.
    pub fn open(commands: &mut UiCommands, id: WidgetId) {
        TriggerRow::<Self>::open(commands, id, Opening::Below);
    }

    /// Close the list of the combo box `id`.
    pub fn close(commands: &mut UiCommands, id: WidgetId) {
        TriggerRow::<Self>::close(commands, id);
    }

    /// `true` while the list of the combo box `id` is open.
    pub fn is_open(window: &Window, id: WidgetId) -> bool {
        TriggerRow::<Self>::is_open(window, id)
    }
}

/// The row of option `idx` in the list `list`. Keyed by index, so a keyboard open can land on
/// the pick before the row records.
fn option_id(list: WidgetId, idx: usize) -> WidgetId {
    list.with(("option", idx))
}

impl<T, I, L> Configure for ComboBox<'_, T, I, L> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
