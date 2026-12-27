//! The row of its own menu a widget that takes the pick as it records was clicked.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use std::convert::Infallible;

/// What a click of a menu's row picked, kept on the widget the menu is of until its next record: the
/// click closes the menu ahead of that record, which so shows no row to read it from.
#[derive(Debug)]
pub(crate) struct MenuPick<T>(Option<T>);

impl<T> Default for MenuPick<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Copy + 'static> MenuPick<T> {
    /// Have a click of the row `row` pick `value` for `owner`.
    pub(crate) fn offer(ui: &mut Recorder, row: WidgetId, owner: WidgetId, value: T) {
        ui.behave(row, owner, Picks(value));
    }

    /// What was picked for `owner` since its last record. Mints no row.
    pub(crate) fn take(ui: &mut Recorder, owner: WidgetId) -> Option<T> {
        ui.remove_state::<Self>(owner)?.0
    }
}

struct Picks<T>(T);

impl<T: Copy + 'static> Behavior for Picks<T> {
    type State = MenuPick<T>;
    type Event = Infallible;

    fn update(
        &mut self,
        pick: &mut MenuPick<T>,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            pick.0 = Some(self.0);
        }
    }
}
