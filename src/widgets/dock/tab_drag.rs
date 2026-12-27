//! The tab a pointer is carrying, and where the last frame showed it would land.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::window::Window;
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_tab::DockTab;
use crate::widgets::dock::pane_geometry::DropTarget;
use crate::widgets::tabs::tab_carry::{HoldsCarry, TabCarry};

/// A tab mid-drag, kept on the dock's own id since only the widget can act on a half-finished drag.
///
/// The tab is an identity, so an undo that rearranges the strip keeps the gesture; one that moves
/// the tab to another group ends it, as the chip that held the pointer is gone. `target` is the
/// drop the last frame classified under the view's split policy and showed: a release lands the tab
/// there.
#[derive(Clone, Copy, Debug)]
pub(super) struct TabDrag<T> {
    pub(super) carry: TabCarry<T>,
    pub(super) target: Option<DropTarget>,
}

impl<T> Default for TabDrag<T> {
    fn default() -> Self {
        Self {
            carry: TabCarry::default(),
            target: None,
        }
    }
}

impl<T: DockTab> HoldsCarry for TabDrag<T> {
    fn give_up(&mut self) {
        *self = Self::default();
    }
}

/// Carries `tab`, by a drag of its chip `chip`, to the drop shown as it lets go.
#[derive(Debug)]
pub(super) struct CarriesTab<T> {
    pub(super) chip: WidgetId,
    pub(super) tab: T,
}

impl<T: DockTab> Behavior for CarriesTab<T> {
    type State = TabDrag<T>;
    type Event = DockOperation<T>;

    fn update(
        &mut self,
        held: &mut TabDrag<T>,
        input: WidgetInput<'_>,
        window: &Window,
        _: &mut UiCommands,
        operations: &mut Vec<DockOperation<T>>,
    ) {
        let WidgetInput::Drag(PointerButton::Left, drag) = input else {
            return;
        };
        let let_go = held.carry.follow(self.tab, drag, self.chip, window);
        if held.carry.carried().is_some() {
            return;
        }
        if let Some(target) = held.target.take().filter(|_| let_go) {
            operations.push(DockOperation::MoveTab {
                tab: self.tab,
                to: target.drop(),
            });
        }
    }
}
