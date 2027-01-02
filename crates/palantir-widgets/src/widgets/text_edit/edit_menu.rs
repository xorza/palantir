//! [`EditMenu`]: the context menu of a field.

use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::popup::trigger_row::TriggerKind;
use crate::widgets::text_edit::edit_action::{ActionAvailability, EditAction};
use crate::widgets::text_edit::field_edit::FieldEdit;
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::text_event::TextEvent;
use palantir_core::widget::{HandlerCtx, On, Recorder, WidgetInput};
use palantir_core::{Configure, EditEnd, PointerButton, Response, WidgetId, Window};

/// A menu the field has of its own, which gives way to one an app puts on the field.
const KIND: TriggerKind = TriggerKind::yielding_to::<Menu<'static>>();

/// The open menu of a field: its rows and the field's own chords act on the field, whose session goes
/// on under it. As it closes the focus goes back, but not from where the app moved it meanwhile.
#[derive(Debug)]
pub(super) struct EditMenu {
    menu: WidgetId,
    field: FieldEdit,
}

impl EditMenu {
    /// The menu of the field `field`. Its own derivation, not [`Menu::menu_id`], which a menu an
    /// app puts on the field takes.
    pub(super) fn menu_id(field: WidgetId) -> WidgetId {
        field.with("edit-menu")
    }

    /// Record the menu while it is open.
    pub(super) fn show(
        ui: &mut Recorder,
        editor: Response<TextEvent>,
        state: &TextEditState,
        field: FieldEdit,
    ) {
        let menu = Menu::context(&editor).id(Self::menu_id(editor.id));
        let menu = menu.show_as(ui, KIND, |ui| {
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
                let act = (field, item.action);
                editor.handle(ui, On::Input(row.id), act, run_on_click);
            }
        });
        if menu.inner.is_some() {
            let menu = Self {
                menu: menu.id,
                field,
            };
            editor.handle(ui, On::Input(menu.menu), menu, Self::update);
        }
    }

    /// Close the menu of the field `id` from its record.
    pub(super) fn close_now(ui: &mut Recorder, id: WidgetId) {
        KIND.close_now(ui, id);
    }

    /// Whether the field `id`'s own menu is open. Mints no row.
    pub(super) fn is_open(window: &Window, id: WidgetId) -> bool {
        KIND.is_open(window, id)
    }

    /// Whether the field `id`'s own menu, open over it, keeps its session from a blur. Mints no
    /// row.
    pub(super) fn holds_session(window: &Window, id: WidgetId) -> bool {
        Self::is_open(window, id) && window.layout_rect(id).is_some()
    }

    fn update(
        &mut self,
        state: &mut TextEditState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        let window = ctx.window;
        if !state.in_session() {
            return;
        }
        match input {
            WidgetInput::Key(&press) => {
                if let Some(action) = EditAction::from_keypress(press) {
                    self.field.run(action, state, ctx);
                    if EditAction::MENU.iter().any(|item| item.action == action) {
                        Menu::close(ctx.commands, self.field.id);
                    }
                }
            }
            WidgetInput::Commit => state.commit(ctx.events),
            WidgetInput::Close(_) => {
                let focused = window.focused();
                if focused.is_none() || window.is_focus_within(self.menu) {
                    ctx.commands.focus(self.field.id);
                } else if focused != Some(self.field.id) {
                    state.end(EditEnd::Blurred, ctx.events);
                }
            }
            _ => {}
        }
    }
}

/// Run `action` on `field` as its row is clicked.
fn run_on_click(
    (field, action): &mut (FieldEdit, EditAction),
    state: &mut TextEditState,
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, TextEvent>,
) {
    if let WidgetInput::Click(PointerButton::Left, _) = input
        && state.in_session()
    {
        field.run(*action, state, ctx);
    }
}
