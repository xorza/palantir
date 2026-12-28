//! The open state an overlay trigger keeps between frames, and what moves it: one protocol under
//! [`PopupTrigger`](crate::PopupTrigger) and [`Menu`](crate::Menu).

use std::convert::Infallible;

use glam::Vec2;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::anchor::Anchor;
use crate::ui::commands::UiCommands;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::route::On;
use crate::ui::routing::widget_input::WidgetInput;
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

/// The widget that keeps a trigger's popup. Each has an open state of its own, so a trigger a
/// [`PopupTrigger`](crate::PopupTrigger) drops a panel from and a [`Menu`](crate::Menu) raises a
/// context menu on keeps two. [`Menu::context`](crate::Menu::context) and
/// [`Menu::below`](crate::Menu::below) share the menu's.
#[derive(Clone, Copy, Debug)]
pub(crate) enum TriggerOwner {
    Popup,
    Menu,
    ColorButton,
    ComboBox,
}

impl TriggerOwner {
    const COUNT: usize = 4;

    /// Whether its popup of `trigger` is open. Mints no row.
    pub(crate) fn is_open(self, window: &Window, trigger: WidgetId) -> bool {
        window
            .state::<TriggerRow>(trigger)
            .is_some_and(|row| row.is_shown(self))
    }

    pub(crate) fn open(self, commands: &mut UiCommands, trigger: WidgetId, opening: Opening) {
        commands.change_state::<TriggerRow>(trigger, move |row| row.put(self, opening, None));
    }

    pub(crate) fn close(self, commands: &mut UiCommands, trigger: WidgetId) {
        commands.change_state::<TriggerRow>(trigger, move |row| row.close(self));
    }

    /// Close its popup of `trigger` from its record, as one whose trigger went disabled: it is a
    /// tree of its own and would keep taking input. Mints no row.
    pub(crate) fn close_now(self, ui: &mut Recorder, trigger: WidgetId) {
        if self.is_open(ui, trigger) {
            ui.with_state::<TriggerRow, _>(trigger, |_, row| row.close(self));
        }
    }
}

/// How a trigger's popups are open, in the state map under the trigger's id: one entry a
/// [`TriggerOwner`], `None` while its popup is closed.
#[derive(Debug, Default)]
pub(crate) struct TriggerRow([Option<Opened>; TriggerOwner::COUNT]);

impl TriggerRow {
    pub(crate) const fn is_shown(&self, owner: TriggerOwner) -> bool {
        self.0[owner as usize].is_some()
    }

    pub(crate) const fn put(
        &mut self,
        owner: TriggerOwner,
        opening: Opening,
        landing: Option<MenuLanding>,
    ) {
        self.0[owner as usize] = Some(Opened { opening, landing });
    }

    const fn close(&mut self, owner: TriggerOwner) {
        self.0[owner as usize] = None;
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

    /// Record `popup` with `body` while `owner`'s popup of the trigger is open. `opens` says which
    /// click of the trigger opens it, `None` for one that only a call opens.
    #[track_caller]
    pub(crate) fn show<'p, U: Recording, R>(
        self,
        ui: &mut U,
        owner: TriggerOwner,
        opens: Option<OpensOn>,
        popup: impl FnOnce() -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let recorder = ui.recorder();
        if let Some(on) = opens {
            self.open_by_click(recorder, owner, on);
        }
        if self.disabled {
            owner.close_now(recorder, self.id);
            return None;
        }
        let Opened { opening, landing } = recorder.state::<TriggerRow>(self.id)?.0[owner as usize]?;
        let popup = || {
            let popup = popup();
            match landing {
                Some(landing) => popup.landing(landing),
                None => popup,
            }
        };
        let shown = self.show_open(ui, opening, popup, body)?;
        self.close_with(ui.recorder(), owner, shown.response.id);
        Some(shown)
    }

    /// Open `owner`'s popup on the click `on` of the trigger.
    fn open_by_click(self, ui: &mut Recorder, owner: TriggerOwner, on: OpensOn) {
        ui.handle(
            On::Input(self.id),
            self.id,
            ByClick { owner, on },
            ByClick::update,
        );
    }

    /// Close the row of `owner` as its popup `popup` closes.
    fn close_with(self, ui: &mut Recorder, owner: TriggerOwner, popup: WidgetId) {
        ui.handle(
            On::Input(popup),
            self.id,
            owner,
            |owner, row: &mut TriggerRow, input, _: &mut HandlerCtx<'_, Infallible>| {
                if let WidgetInput::Close(_) = input {
                    row.close(*owner);
                }
            },
        );
    }

    /// Record `popup` with `body`, open as `opening` says; `None` below a trigger with no rect.
    #[track_caller]
    pub(crate) fn show_open<'p, U: Recording, R>(
        self,
        ui: &mut U,
        opening: Opening,
        popup: impl FnOnce() -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<InnerResponse<R, OverlayClose>> {
        let anchor = match opening {
            Opening::Below => {
                ui.recorder().hold_anchor(self.id, self.rect);
                Anchor::below(self.rect?)
            }
            Opening::At(point) => Anchor::at_point(point),
        };
        Some(popup().anchor(anchor).show(ui, body))
    }
}

/// Opens the popup of `owner` on the click `on` of its trigger.
#[derive(Debug)]
struct ByClick {
    owner: TriggerOwner,
    on: OpensOn,
}

impl ByClick {
    const fn update(
        &mut self,
        row: &mut TriggerRow,
        input: WidgetInput<'_>,
        _: &mut HandlerCtx<'_, Infallible>,
    ) {
        match (self.on, input) {
            (OpensOn::Click, WidgetInput::Click(PointerButton::Left, _)) => {
                if row.is_shown(self.owner) {
                    row.close(self.owner);
                } else {
                    row.put(self.owner, Opening::Below, None);
                }
            }
            (OpensOn::SecondaryClick, WidgetInput::Click(PointerButton::Right, click)) => {
                row.put(self.owner, Opening::At(click.at), None);
            }
            _ => {}
        }
    }
}
