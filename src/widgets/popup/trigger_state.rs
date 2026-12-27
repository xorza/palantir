//! The open state an overlay trigger keeps between frames, and the frame that drives it: one
//! protocol under [`PopupTrigger`](crate::PopupTrigger) and [`Menu`](crate::Menu).

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::layout::anchor::Anchor;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::overlay_response::OverlayResponse;
use crate::widgets::popup::Popup;
use glam::Vec2;
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opening {
    /// Below the trigger's rect, as it stands each frame.
    Below,
    /// At a surface point, fixed when it opened.
    At(Vec2),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TriggerState {
    open: Option<Opening>,
    /// The popup recorded for it last frame: its input scope is what a close gives back, since a
    /// popup that merely stops recording would own input one frame more.
    shown: Option<WidgetId>,
}

impl TriggerState {
    pub(crate) const fn opened(opening: Opening) -> Self {
        Self {
            open: Some(opening),
            shown: None,
        }
    }

    pub(crate) const fn is_open(self) -> bool {
        self.open.is_some()
    }

    pub(crate) fn release(self, ui: &mut Recorder) {
        if let Some(popup) = self.shown {
            ui.withdraw_input_scope(popup);
        }
    }
}

/// A trigger's [`TriggerState`] in the state map, keyed off the trigger's id. `K` is the widget
/// that owns the row, so a trigger a [`PopupTrigger`](crate::PopupTrigger) drops a panel from and
/// a [`Menu`](crate::Menu) raises a context menu on keeps two. A trigger has one menu row:
/// [`Menu::context`](crate::Menu::context) and [`Menu::below`](crate::Menu::below) share it.
#[derive(Debug)]
pub(crate) struct TriggerRow<K>(TriggerState, PhantomData<fn() -> K>);

impl<K> Default for TriggerRow<K> {
    fn default() -> Self {
        Self(TriggerState::default(), PhantomData)
    }
}

impl<K: 'static> TriggerRow<K> {
    /// The state of `for_id`, a closed one when there is no row; allocates nothing.
    fn of(window: &Window, for_id: WidgetId) -> TriggerState {
        window
            .state::<Self>(for_id)
            .map_or_else(TriggerState::default, |row| row.0)
    }

    pub(crate) fn is_open(window: &Window, for_id: WidgetId) -> bool {
        Self::of(window, for_id).is_open()
    }

    fn set(ui: &mut Recorder, for_id: WidgetId, state: TriggerState) {
        ui.with_state::<Self, _>(for_id, |_, row| row.0 = state);
    }

    pub(crate) fn open(ui: &mut Recorder, for_id: WidgetId, opening: Opening) {
        ui.with_state::<Self, _>(for_id, |_, row| row.0.open = Some(opening));
    }

    /// Close the popup of `for_id` and give back the input scope it held; a closed one stores
    /// nothing.
    pub(crate) fn close(ui: &mut Recorder, for_id: WidgetId) {
        let state = Self::of(ui, for_id);
        if !state.is_open() {
            return;
        }
        state.release(ui);
        Self::set(ui, for_id, TriggerState::default());
    }
}

/// What [`TriggerFrame::settle`] leaves: the popup's outcome, `None` while closed, and the state
/// to keep.
#[derive(Debug)]
pub(crate) struct Settled<R> {
    pub(crate) response: Option<OverlayResponse<R>>,
    pub(crate) state: TriggerState,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TriggerFrame {
    pub(crate) for_id: WidgetId,
    pub(crate) toggled: bool,
    pub(crate) opened: Option<Opening>,
    pub(crate) disabled: bool,
    pub(crate) rect: Option<Rect>,
}

impl TriggerFrame {
    /// What this frame's trigger makes of `open`: its click toggles, an opening it was handed wins
    /// over that, and a disabled one closes.
    const fn opening(&self, open: Option<Opening>) -> Option<Opening> {
        if self.disabled {
            return None;
        }
        match (self.opened, self.toggled, open) {
            (Some(opening), _, _) => Some(opening),
            (None, true, Some(_)) => None,
            (None, true, None) => Some(Opening::Below),
            (None, false, open) => open,
        }
    }

    /// The frame of a popup dropped below `trigger`: its click toggles it and its rect anchors
    /// it.
    pub(crate) const fn below(trigger: &Response) -> Self {
        Self {
            toggled: trigger.clicked(),
            ..Self::resting(trigger)
        }
    }

    /// The frame of a popup `trigger` neither opens nor closes by a click.
    pub(crate) const fn resting(trigger: &Response) -> Self {
        Self {
            for_id: trigger.id,
            toggled: false,
            opened: None,
            disabled: trigger.disabled,
            rect: trigger.rect,
        }
    }

    /// Settle the open state, record `popup` with `body` while open, and keep the row. Every close
    /// gives the popup's input scope back: one from inside withdraws it there, one by the trigger
    /// here.
    ///
    /// The row holds the settled opening while `body` runs, so a call from inside it reads the
    /// state as it stands, and a change the call makes wins over the popup's own outcome.
    pub(crate) fn show<'p, U: Recording, K: 'static, R>(
        self,
        ui: &mut U,
        popup: impl FnOnce(&Recorder) -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<OverlayResponse<R>> {
        let for_id = self.for_id;
        let state = TriggerRow::<K>::of(ui.recorder(), for_id);
        let entered = TriggerState {
            open: self.opening(state.open),
            ..state
        };
        // Each written only on a change, so a trigger never opened mints no row.
        if entered != state {
            TriggerRow::<K>::set(ui.recorder(), for_id, entered);
        }
        let settled = self.settle(ui, state, popup, body);
        let left = TriggerRow::<K>::of(ui.recorder(), for_id);
        let mut kept = settled.state;
        if left != entered {
            kept.open = left.open;
            if !left.is_open() {
                // The close found no popup to release on the frame it opened.
                kept.release(ui.recorder());
                kept.shown = None;
            }
        }
        if kept != left {
            TriggerRow::<K>::set(ui.recorder(), for_id, kept);
        }
        settled.response
    }

    /// [`Self::show`] over a `state` its owner keeps rather than the trigger's row; the state to
    /// keep comes back.
    pub(crate) fn settle<'p, U: Recording, R>(
        self,
        ui: &mut U,
        state: TriggerState,
        popup: impl FnOnce(&Recorder) -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Settled<R> {
        let mut open = self.opening(state.open);
        if open == Some(Opening::Below) {
            ui.recorder().hold_anchor(self.for_id, self.rect);
        }
        let anchor = match open {
            Some(Opening::Below) => self.rect.map(Anchor::below),
            Some(Opening::At(point)) => Some(Anchor::at_point(point)),
            None => None,
        };
        let mut response = None;
        let mut shown = None;
        if let Some(anchor) = anchor {
            // Built only while open, so a closed trigger dresses no popup.
            let shown_now = popup(ui.recorder()).anchor(anchor).show(ui, body);
            if shown_now.closed() {
                open = None;
            } else {
                shown = Some(shown_now.id);
                // The trigger opens it now, so a withdrawal this frame was of the showing before.
                if state.shown.is_none() {
                    ui.recorder().reclaim_input_scope(shown_now.id);
                }
            }
            response = Some(shown_now);
        } else if let Some(popup) = state.shown {
            ui.recorder().withdraw_input_scope(popup);
        }
        Settled {
            response,
            state: TriggerState { open, shown },
        }
    }
}
