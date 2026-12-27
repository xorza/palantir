//! [`DockFocus`]: what keeps the keyboard focus and a dock's focused group together, whichever
//! moved.

use std::marker::PhantomData;

use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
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

/// Focuses `group` as the keyboard focus comes into its pane.
#[derive(Debug)]
pub(super) struct FollowsFocus<T> {
    group: TabGroupId,
    tab: PhantomData<fn(T)>,
}

impl<T: DockTab> FollowsFocus<T> {
    pub(super) fn into_pane_of(ui: &mut Recorder, dock: WidgetId, group: TabGroupId) {
        let follows = Self {
            group,
            tab: PhantomData,
        };
        ui.behave_on_focus_in(group.pane_id(dock), dock, follows);
    }
}

impl<T: DockTab> Behavior for FollowsFocus<T> {
    type State = DockFocus;
    type Event = DockOperation<T>;

    fn update(
        &mut self,
        focus: &mut DockFocus,
        _: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        operations: &mut Vec<DockOperation<T>>,
    ) {
        let group = Some(self.group);
        // One given back by an overlay came from here: an operation may have moved the group since.
        if focus.held != group && focus.focused != group {
            focus.focused = group;
            operations.push(DockOperation::FocusGroup { group: self.group });
        }
        focus.held = group;
    }
}
