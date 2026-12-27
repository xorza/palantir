//! Where focus lands in a menu the keyboard opens or enters.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::tab_end::TabEnd;
use crate::ui::recorder::Recorder;
use crate::widget_core::overlay_response::OverlayResponse;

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
    /// Move focus onto this row of the menu `response` answers for, on the frame it opens while
    /// focus shows the ring (the keyboard opened it). Focus returns to where it was when the menu
    /// closes. A closed menu lands nothing.
    pub(crate) fn land<R>(self, ui: &mut Recorder, response: Option<&OverlayResponse<R>>) {
        let Some(response) = response else {
            return;
        };
        if !response.opened || !ui.is_focus_visible() {
            return;
        }
        match self {
            Self::First => ui.set_focus_within(response.id, TabEnd::First),
            Self::Last => ui.set_focus_within(response.id, TabEnd::Last),
            Self::Row(row) => ui.set_focus(row),
        }
    }

    /// Move focus into the menu `menu`, recording now, by the first Up or Down while it holds none,
    /// as in one the pointer opened: Down to this row, Up to this [`Self::Row`] or else to the
    /// last. Both keys are read on every such frame, as the read is what wakes the next one.
    pub(crate) fn enter_by_arrow(self, ui: &mut Recorder, menu: WidgetId) {
        if ui.is_focus_within(menu) {
            return;
        }
        let down = ui.shortcut_granted_to(menu, Key::ArrowDown);
        let up = ui.shortcut_granted_to(menu, Key::ArrowUp);
        if !down && !up {
            return;
        }
        match self {
            Self::Row(row) => ui.move_focus_by_key(row),
            Self::First if down => ui.enter_focus_by_key(menu, TabEnd::First),
            Self::First | Self::Last => ui.enter_focus_by_key(menu, TabEnd::Last),
        }
    }
}
