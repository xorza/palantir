//! Where focus lands in a menu the keyboard opens or enters.

use std::convert::Infallible;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::ui::handler::HandlerCtx;
use crate::ui::recorder::Recorder;
use crate::ui::widget_input::WidgetInput;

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
        ui.handle_input(
            menu,
            menu,
            move |(): &mut (), input, ctx: &mut HandlerCtx<'_, Infallible>| {
                let WidgetInput::Key(&press) = input else {
                    return;
                };
                let down = Shortcut::key(Key::ArrowDown).matches(press);
                if !down && !Shortcut::key(Key::ArrowUp).matches(press) {
                    return;
                }
                if ctx.window.is_focus_within(menu) {
                    return;
                }
                match self {
                    Self::Row(row) => ctx.commands.focus_by_key(row),
                    Self::First if down => ctx.commands.focus_within_by_key(menu, TabEnd::First),
                    Self::First | Self::Last => {
                        ctx.commands.focus_within_by_key(menu, TabEnd::Last);
                    }
                }
            },
        );
    }
}
