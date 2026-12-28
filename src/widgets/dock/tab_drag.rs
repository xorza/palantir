//! The tab a pointer is carrying, and where the last frame showed it would land.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::widget_input::WidgetInput;
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_tab::DockTab;
use crate::widgets::dock::pane_geometry::DropTarget;
use crate::widgets::tabs::tab_carry::TabCarry;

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

impl<T: DockTab> TabDrag<T> {
    pub(super) fn give_up(&mut self) {
        *self = Self::default();
    }
}

/// The chip `chip` of `tab`, which a drag carries to the drop shown as it lets go.
#[derive(Debug)]
pub(super) struct DragChip<T> {
    pub(super) tab: T,
    pub(super) chip: WidgetId,
}

impl<T: DockTab> DragChip<T> {
    pub(super) fn update(
        &mut self,
        held: &mut TabDrag<T>,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, DockOperation<T>>,
    ) {
        let Self { tab, chip } = *self;
        let WidgetInput::Drag(PointerButton::Left, drag) = input else {
            return;
        };
        let let_go = held.carry.follow(tab, drag, chip, ctx.window);
        if held.carry.carried().is_some() {
            return;
        }
        if let Some(target) = held.target.take().filter(|_| let_go) {
            ctx.events.push(DockOperation::MoveTab {
                tab,
                to: target.drop(),
            });
        }
    }
}
