//! The open state an overlay trigger keeps between frames, and what moves it: one protocol under
//! [`PopupTrigger`](crate::PopupTrigger) and [`Menu`](crate::Menu).

use std::convert::Infallible;
use std::fmt;
use std::marker::PhantomData;

use glam::Vec2;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::anchor::Anchor;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widgets::popup::Popup;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opening {
    /// Below the trigger's rect, as it stands each frame.
    Below,
    /// At a surface point, fixed when it opened.
    At(Vec2),
}

/// How a popup opened.
#[derive(Clone, Copy, Debug)]
struct Opened {
    opening: Opening,
    /// Where focus goes in the frame it opens; `None` for where the popup says.
    landing: Option<MenuLanding>,
}

/// How a trigger's popup is open, in the state map under the trigger's id. `K` is the widget that
/// owns the row, so a trigger a [`PopupTrigger`](crate::PopupTrigger) drops a panel from and a
/// [`Menu`](crate::Menu) raises a context menu on keeps two. A trigger has one menu row:
/// [`Menu::context`](crate::Menu::context) and [`Menu::below`](crate::Menu::below) share it.
pub(crate) struct TriggerRow<K> {
    /// `None` while it is closed.
    open: Option<Opened>,
    of: PhantomData<fn() -> K>,
}

impl<K> Default for TriggerRow<K> {
    fn default() -> Self {
        Self {
            open: None,
            of: PhantomData,
        }
    }
}

impl<K> fmt::Debug for TriggerRow<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("TriggerRow").field(&self.open).finish()
    }
}

impl<K: 'static> TriggerRow<K> {
    pub(crate) const fn is_shown(&self) -> bool {
        self.open.is_some()
    }

    pub(crate) const fn put(&mut self, opening: Opening, landing: Option<MenuLanding>) {
        self.open = Some(Opened { opening, landing });
    }

    /// Mints no row.
    pub(crate) fn is_open(window: &Window, trigger: WidgetId) -> bool {
        window.state::<Self>(trigger).is_some_and(Self::is_shown)
    }

    pub(crate) fn open(commands: &mut UiCommands, trigger: WidgetId, opening: Opening) {
        commands.change_state::<Self>(trigger, move |row| row.put(opening, None));
    }

    pub(crate) fn close(commands: &mut UiCommands, trigger: WidgetId) {
        commands.change_state::<Self>(trigger, |row| row.open = None);
    }

    /// Close the popup of `trigger` from its record, as one whose trigger went disabled: it is a tree
    /// of its own and would keep taking input. Mints no row.
    pub(crate) fn close_now(ui: &mut Recorder, trigger: WidgetId) {
        if Self::is_open(ui, trigger) {
            ui.with_state::<Self, _>(trigger, |_, row| row.open = None);
        }
    }
}

/// Which click of a trigger opens its popup.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OpensOn {
    /// A click, below the trigger; a second one closes it.
    Click,
    /// A right click, at the pointer.
    SecondaryClick,
}

/// Opens the popup of the trigger it is given to.
struct Opens<K> {
    on: OpensOn,
    of: PhantomData<fn() -> K>,
}

impl<K: 'static> Behavior for Opens<K> {
    type State = TriggerRow<K>;
    type Event = Infallible;

    fn update(
        &mut self,
        row: &mut TriggerRow<K>,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        match (self.on, input) {
            (OpensOn::Click, WidgetInput::Click(PointerButton::Left, _)) => {
                if row.is_shown() {
                    row.open = None;
                } else {
                    row.put(Opening::Below, None);
                }
            }
            (OpensOn::SecondaryClick, WidgetInput::Click(PointerButton::Right, click)) => {
                row.put(Opening::At(click.at), None);
            }
            _ => {}
        }
    }
}

/// Closes the trigger's row as the popup it is given to closes.
struct ClosesRow<K>(PhantomData<fn() -> K>);

impl<K: 'static> Behavior for ClosesRow<K> {
    type State = TriggerRow<K>;
    type Event = Infallible;

    fn update(
        &mut self,
        row: &mut TriggerRow<K>,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let WidgetInput::Close(_) = input {
            row.open = None;
        }
    }
}

/// What a popup reads of its trigger.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Trigger {
    pub(crate) id: WidgetId,
    disabled: bool,
    rect: Option<Rect>,
}

impl Trigger {
    pub(crate) const fn of<E>(response: &Response<E>) -> Self {
        Self {
            id: response.id,
            disabled: response.disabled,
            rect: response.rect,
        }
    }

    /// Record `popup` with `body` while the trigger's row is open. `opens` says which click of the
    /// trigger opens it, `None` for one that only a call opens.
    pub(crate) fn show<'p, U: Recording, K: 'static, R>(
        self,
        ui: &mut U,
        opens: Option<OpensOn>,
        popup: impl FnOnce(&Recorder) -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let recorder = ui.recorder();
        if let Some(on) = opens {
            let of = PhantomData;
            recorder.behave(self.id, self.id, Opens::<K> { on, of });
        }
        if self.disabled {
            TriggerRow::<K>::close_now(recorder, self.id);
            return None;
        }
        let Opened { opening, landing } = recorder.state::<TriggerRow<K>>(self.id)?.open?;
        let popup = |ui: &Recorder| {
            let popup = popup(ui);
            match landing {
                Some(landing) => popup.landing(landing),
                None => popup,
            }
        };
        let shown = self.show_open(ui, opening, popup, body)?;
        ui.recorder()
            .behave(shown.response.id, self.id, ClosesRow::<K>(PhantomData));
        Some(shown)
    }

    /// Record `popup` with `body`, open as `opening` says; `None` below a trigger with no rect.
    pub(crate) fn show_open<'p, U: Recording, R>(
        self,
        ui: &mut U,
        opening: Opening,
        popup: impl FnOnce(&Recorder) -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let anchor = match opening {
            Opening::Below => {
                ui.recorder().hold_anchor(self.id, self.rect);
                Anchor::below(self.rect?)
            }
            Opening::At(point) => Anchor::at_point(point),
        };
        Some(popup(ui.recorder()).anchor(anchor).show(ui, body))
    }
}
