//! [`DockFocus`]: what keeps the keyboard focus and a dock's focused group together, whichever
//! moved.

use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_tab::{self, DockTab};
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::dock::tab_group::TabGroupId;
use palantir_core::widget::{HandlerCtx, On, Recorder, WidgetInput};
use palantir_core::{Recording, Response, WidgetId};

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
        // A move of a tab takes its body to another pane than the one it was last arranged in.
        let body = state
            .groups()
            .find(|group| ui.is_focus_within(dock_tab::body_id(dock, group.active_tab())))
            .map(|group| group.id);
        // A body this frame no longer shows takes the focus in it along, so its pane keeps it.
        if body.is_none()
            && let Some(group) = state
                .groups()
                .find(|group| ui.is_focus_within(DockView::content_id(dock, group.id)))
        {
            ui.focus(DockView::pane_id(dock, group.id));
        }
        let held = body.or_else(|| {
            state
                .groups()
                .map(|group| group.id)
                .find(|&group| ui.is_focus_within(DockView::pane_id(dock, group)))
        });
        let closed = last
            .held
            .filter(|&group| held.is_none() && state.group(group).is_none());
        let left_behind = closed.is_some_and(|group| {
            ui.focused().is_none() || ui.is_focus_within(DockView::pane_id(dock, group))
        });
        // One an operation moved, and not the focus, which tells its group itself.
        let moved = last.focused != Some(focused);
        let elsewhere = held.is_some_and(|group| group != focused);
        let away = ui.is_focus_lent(dock);
        let held = if left_behind || (moved && elsewhere) {
            ui.focus(DockView::pane_id(dock, focused));
            Some(focused)
        } else if !elsewhere && !away {
            held
        } else {
            last.held
        };
        // Kept while the focus is away, so an operation of that time still takes it along.
        let focused = last.focused.filter(|_| away).or(Some(focused));
        ui.with_state::<Self, _>(dock, |_, row| *row = Self { held, focused });
    }
}

/// Focus `group` of `dock` as the keyboard focus comes into its pane.
pub(super) fn follow_into_pane<T: DockTab>(
    ui: &mut Recorder,
    dock: Response<DockOperation<T>>,
    group: TabGroupId,
) {
    dock.handle(
        ui,
        On::FocusIn(DockView::pane_id(dock.id, group)),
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
