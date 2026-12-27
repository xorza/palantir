//! Where focus lands in a menu the keyboard opens or enters.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use std::convert::Infallible;

/// The row a menu the keyboard opens focuses, as WAI-ARIA's menu button and select-only
/// combobox move visual focus on open
/// (<https://www.w3.org/WAI/ARIA/apg/patterns/combobox/examples/combobox-select-only/>).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuLanding {
    /// The first row, as Home or Up opens a list.
    #[default]
    First,
    /// The last row, as End opens a list.
    Last,
    /// The row of this id, as Down opens a list on its current pick.
    Row(WidgetId),
}

impl MenuLanding {
    /// Move focus onto this row of the menu `menu`, which opens in this record, if focus shows the
    /// ring (the keyboard opened it). Focus returns to where it was when the menu closes.
    pub(crate) fn land(self, ui: &mut Recorder, menu: WidgetId) {
        if !ui.is_focus_visible() {
            return;
        }
        match self {
            Self::First => ui.set_focus_within(menu, TabEnd::First),
            Self::Last => ui.set_focus_within(menu, TabEnd::Last),
            Self::Row(row) => ui.set_focus(row),
        }
    }

    /// Have the first Up or Down move focus into the menu `menu`, recording now, while it holds none,
    /// as in one the pointer opened: Down to this row, Up to this [`Self::Row`] or else to the last.
    pub(crate) fn enter_by_arrow(self, ui: &mut Recorder, menu: WidgetId) {
        ui.watch_shortcut(Key::ArrowDown);
        ui.watch_shortcut(Key::ArrowUp);
        let landing = self;
        ui.behave(menu, menu, EntersByArrow { menu, landing });
    }
}

#[derive(Debug)]
struct EntersByArrow {
    menu: WidgetId,
    landing: MenuLanding,
}

impl Behavior for EntersByArrow {
    type State = ();
    type Event = Infallible;

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        let WidgetInput::Key(&press) = input else {
            return;
        };
        let down = Shortcut::key(Key::ArrowDown).matches(press);
        if !down && !Shortcut::key(Key::ArrowUp).matches(press) {
            return;
        }
        if window.is_focus_within(self.menu) {
            return;
        }
        match self.landing {
            MenuLanding::Row(row) => commands.focus_by_key(row),
            MenuLanding::First if down => commands.focus_within_by_key(self.menu, TabEnd::First),
            MenuLanding::First | MenuLanding::Last => {
                commands.focus_within_by_key(self.menu, TabEnd::Last);
            }
        }
    }
}
