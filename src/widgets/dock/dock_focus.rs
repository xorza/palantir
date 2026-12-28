//! [`DockFocus`]: what keeps the keyboard focus and a dock's focused group together, whichever
//! moved.

use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::recorder::Recorder;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::route::On;
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_tab::{self, DockTab};
use crate::widgets::dock::tab_group::TabGroupId;

/// Kept on the dock's own id. The focus that comes into another pane focuses its group, ahead of
/// the record; a record that finds the focus in another pane than the focused group's so shows an
/// operation that moved the group, and takes the focus along.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DockFocus {
    /// The group whose pane holds the focus, or held it as an overlay over the dock took it, whose
    /// close gives it back.
    held: Option<TabGroupId>,
    /// The focused group, as recorded or as asked for since.
    focused: Option<TabGroupId>,
}

impl DockFocus {
    /// Move the focus where the operations since the last record left it: into the focused group's
    /// pane, if it is in the dock.
    pub(super) fn settle<T: DockTab>(ui: &mut Recorder, dock: WidgetId, state: &DockState<T>) {
        let last = ui.state::<Self>(dock).copied().unwrap_or_default();
        let focused = state.focused();
        // One moved in this record, ahead of the dock, focuses its group first.
        let told = ui.focus_is_told();
        // A move of a tab takes its body to another pane than the one it was last arranged in.
        let body = state
            .groups()
            .find(|group| ui.is_focus_within(dock_tab::body_id(dock, group.active_tab())))
            .map(|group| group.id);
        // A body this frame no longer shows takes the focus in it along, so its pane keeps it.
        if body.is_none()
            && let Some(group) = state
                .groups()
                .find(|group| ui.is_focus_within(group.id.content_id(dock)))
        {
            ui.set_focus(group.id.pane_id(dock));
        }
        let held = body.or_else(|| {
            state
                .groups()
                .map(|group| group.id)
                .find(|group| ui.is_focus_within(group.pane_id(dock)))
        });
        let closed = last
            .held
            .filter(|&group| held.is_none() && state.group(group).is_none());
        let left_behind = closed
            .is_some_and(|group| ui.focused().is_none() || ui.is_focus_within(group.pane_id(dock)));
        let passed_by = told && held.is_some_and(|group| group != focused);
        let held = if left_behind || passed_by {
            ui.set_focus(focused.pane_id(dock));
            Some(focused)
        } else if told && !Self::is_away(ui, dock) {
            held
        } else {
            last.held
        };
        let focused = Some(focused);
        ui.set_state(dock, Self { held, focused });
    }

    /// Whether an overlay over the dock has the focus, or is about to: it is on a widget the last
    /// pass did not record, or on none while a close gives it back. It says nothing yet of which
    /// pane holds it.
    fn is_away(window: &Window, dock: WidgetId) -> bool {
        let cascade = window.cascade();
        match window.focused() {
            Some(focus) => {
                !cascade.contains(focus)
                    || cascade.overlay_root_of(focus) != cascade.overlay_root_of(dock)
            }
            None => window.focus_returns_into(dock),
        }
    }
}

/// Focus `group` of the dock `dock` as the keyboard focus comes into its pane.
pub(super) fn follow_into_pane<T: DockTab>(ui: &mut Recorder, dock: WidgetId, group: TabGroupId) {
    ui.handle(
        On::FocusIn(group.pane_id(dock)),
        dock,
        group,
        focus_group::<T>,
    );
}

fn focus_group<T: DockTab>(
    group: &mut TabGroupId,
    focus: &mut DockFocus,
    _: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, DockOperation<T>>,
) {
    let group = *group;
    // One given back by an overlay came from here: an operation may have moved the group since.
    if focus.held != Some(group) && focus.focused != Some(group) {
        focus.focused = Some(group);
        ctx.events.push(DockOperation::FocusGroup { group });
    }
    focus.held = Some(group);
}
