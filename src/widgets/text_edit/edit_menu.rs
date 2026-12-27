//! [`EditMenu`]: the context menu of a field.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit_end::EditEnd;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::text_edit::edit_action::{ActionAvailability, EditAction};
use crate::widgets::text_edit::field_edit::FieldEdit;
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::text_event::TextEvent;

/// The open menu of a field: its rows and the field's own chords act on the field, whose session goes
/// on under it. As it closes the focus goes back, but not from where the app moved it meanwhile.
#[derive(Debug)]
pub(super) struct EditMenu {
    menu: WidgetId,
    field: FieldEdit,
}

impl EditMenu {
    /// Record the menu while it is open.
    pub(super) fn show(
        ui: &mut Recorder,
        response: &Response,
        state: &TextEditState,
        field: FieldEdit,
    ) {
        let menu = Menu::context(response).show(ui, |ui| {
            for item in EditAction::MENU {
                if item.separator_before {
                    MenuSeparator::new().show(ui);
                }
                let enabled = match item.availability {
                    ActionAvailability::Always => true,
                    ActionAvailability::Selection => state.edit.selection.is_some(),
                    ActionAvailability::Text => !state.draft.is_empty(),
                };
                let mut row = MenuItem::new(item.label).disabled(!enabled);
                if let Some(shortcut) = item.action.shortcut() {
                    row = row.shortcut_hint(shortcut);
                }
                let row = row.show(ui);
                let action = item.action;
                ui.behave(row.id, field.id, EditMenuRow { action, field });
            }
        });
        if let Some(menu) = menu {
            let menu = menu.response.id;
            ui.behave(menu, field.id, Self { menu, field });
        }
    }

    /// Close the menu of the field `id` from its record.
    pub(super) fn close_now(ui: &mut Recorder, id: WidgetId) {
        Menu::close_now(ui, id);
    }

    /// Whether the menu of the field `id`, open over it, keeps its session from a blur. Mints no row.
    pub(super) fn holds_session(window: &Window, id: WidgetId) -> bool {
        Menu::is_open(window, id) && window.layout_rect(id).is_some()
    }
}

impl Behavior for EditMenu {
    type State = TextEditState;
    type Event = TextEvent;

    fn update(
        &mut self,
        state: &mut TextEditState,
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        events: &mut Vec<TextEvent>,
    ) {
        if !state.held {
            return;
        }
        match input {
            WidgetInput::Key(&press) => {
                if let Some(action) = EditAction::from_keypress(press) {
                    self.field.run(action, state, window, commands, events);
                    if EditAction::MENU.iter().any(|item| item.action == action) {
                        commands.close_overlay(self.menu, OverlayClose::Requested);
                    }
                }
            }
            WidgetInput::Commit => state.commit(events),
            WidgetInput::Close(_) => {
                let focused = window.focused();
                if focused.is_none() || window.is_focus_within(self.menu) {
                    commands.focus(self.field.id);
                } else if focused != Some(self.field.id) {
                    state.end(EditEnd::Blurred, events);
                }
            }
            _ => {}
        }
    }
}

/// One row of the menu.
#[derive(Debug)]
struct EditMenuRow {
    action: EditAction,
    field: FieldEdit,
}

impl Behavior for EditMenuRow {
    type State = TextEditState;
    type Event = TextEvent;

    fn update(
        &mut self,
        state: &mut TextEditState,
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        events: &mut Vec<TextEvent>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input
            && state.held
        {
            self.field.run(self.action, state, window, commands, events);
        }
    }
}
