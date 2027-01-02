//! The open state an overlay trigger keeps between frames, and what moves it: one protocol under
//! [`PopupTrigger`](crate::PopupTrigger) and [`Menu`](crate::Menu).

use std::any::TypeId;
use std::convert::Infallible;

use glam::Vec2;

use crate::widgets::popup;
use crate::widgets::popup::Popup;
use crate::widgets::popup::menu_landing::MenuLanding;
use palantir_core::widget::{HandlerCtx, On, Recorder, WidgetInput};
use palantir_core::{
    Anchor, OverlayClose, PointerButton, Recording, Response, Sense, UiCommands, WidgetId, Window,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opening {
    /// Below the trigger's rect, as it stands each frame.
    Below,
    /// At a surface point, fixed when it opened.
    At(Vec2),
}

/// One open popup of a trigger.
#[derive(Clone, Copy, Debug)]
struct Opened {
    kind: TriggerKind,
    popup: WidgetId,
    opening: Opening,
    /// Where focus goes in the frame it opens; `None` for where the popup says.
    landing: Option<MenuLanding>,
    /// The record that opened it for an [`Asked`], which no other popup takes then.
    asked_in: Option<u64>,
    /// The last record it is open in. Each record that shows it moves this on by one, so a popup
    /// the app stopped recording is closed, and does not open again as it comes back.
    until: u64,
}

impl Opened {
    /// Whether it is `popup` of `kind`.
    fn is(&self, kind: TriggerKind, popup: WidgetId) -> bool {
        self.kind == kind && self.popup == popup
    }
}

/// How a call by the trigger's id asked for a popup. It has a row of its own under an id no widget
/// has, which a popup reads and never lends, so it is gone after the next record whether a popup
/// took it or not, and opens nothing later.
#[derive(Debug, Default)]
struct Asked(Option<Opening>);

/// What a trigger's popup is, a const of the widget that records it: by it a call that names the
/// trigger alone finds the popup, and `Menu::open` opens no [`PopupTrigger`](crate::PopupTrigger)'s
/// panel on the same trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TriggerKind {
    /// The widget whose `open`, `close` and `is_open` reach it.
    calls: TypeId,
    /// Whether it gives way to another popup those calls reach, which takes them where both are on
    /// the trigger.
    yields: bool,
}

impl TriggerKind {
    /// The popup of `W`.
    #[expect(
        clippy::disallowed_methods,
        reason = "a name no two widgets share; nothing is erased"
    )]
    pub(crate) const fn of<W: 'static>() -> Self {
        Self {
            calls: TypeId::of::<W>(),
            yields: false,
        }
    }

    /// A popup the calls of `W` reach too, which gives way to the one of `W` itself.
    pub(crate) const fn yielding_to<W: 'static>() -> Self {
        Self {
            yields: true,
            ..Self::of::<W>()
        }
    }

    /// Whether a call to `called` reaches it.
    fn is_reached_by(self, called: Self) -> bool {
        self == called || called.is_ahead_of(self)
    }

    /// Whether it takes the calls that `other` leaves it.
    fn is_ahead_of(self, other: Self) -> bool {
        self.calls == other.calls && !self.yields && other.yields
    }

    fn asked_id(self, trigger: WidgetId) -> WidgetId {
        trigger.with(("asked", self.calls))
    }

    /// How the next record opens a popup of it on `trigger` for a call, if one asked.
    fn asked(self, window: &Window, trigger: WidgetId) -> Option<Opening> {
        window.state::<Asked>(self.asked_id(trigger))?.0
    }

    /// Whether a popup of it on `trigger` is open, or opens in the next record; one that
    /// yields not by a call, which another may take. Mints no row.
    pub(crate) fn is_open(self, window: &Window, trigger: WidgetId) -> bool {
        self.has_opened(window, trigger) || !self.yields && self.asked(window, trigger).is_some()
    }

    fn has_opened(self, window: &Window, trigger: WidgetId) -> bool {
        window
            .state::<TriggerRow>(trigger)
            .is_some_and(|row| row.is_open(self, window.record_frame_idx()))
    }

    pub(crate) fn open(self, commands: &mut UiCommands, trigger: WidgetId, opening: Opening) {
        commands.change_state::<Asked>(self.asked_id(trigger), move |asked| {
            asked.0 = Some(opening);
        });
    }

    pub(crate) fn close(self, commands: &mut UiCommands, trigger: WidgetId) {
        commands.change_state::<Asked>(self.asked_id(trigger), |asked| asked.0 = None);
        commands.change_state::<TriggerRow>(trigger, move |row| row.close_all(self));
    }

    /// Close its popups of `trigger` from its record, as one whose trigger went disabled: it is a
    /// tree of its own and would keep taking input. Mints no row.
    pub(crate) fn close_now(self, ui: &mut Recorder, trigger: WidgetId) {
        if self.has_opened(ui, trigger) {
            ui.with_state::<TriggerRow, _>(trigger, |_, row| row.close_all(self));
        }
    }
}

/// A trigger's open popups, in the state map under the trigger's id, each by its own id: two popups
/// on one trigger open and close apart.
#[derive(Debug, Default)]
pub(crate) struct TriggerRow(Vec<Opened>);

impl TriggerRow {
    /// Whether a popup of `kind` is open in `frame`, the record that runs or the next one.
    pub(crate) fn is_open(&self, kind: TriggerKind, frame: u64) -> bool {
        self.0
            .iter()
            .any(|opened| opened.kind.is_reached_by(kind) && opened.until >= frame)
    }

    fn is_shown(&self, kind: TriggerKind, popup: WidgetId, frame: u64) -> bool {
        self.0
            .iter()
            .any(|opened| opened.is(kind, popup) && opened.until >= frame)
    }

    /// Open `popup` in the record `frame`, or move it where it is open already.
    pub(crate) fn open(
        &mut self,
        kind: TriggerKind,
        popup: WidgetId,
        frame: u64,
        opening: Opening,
        landing: Option<MenuLanding>,
    ) {
        self.close(kind, popup);
        self.0.push(Opened {
            kind,
            popup,
            opening,
            landing,
            asked_in: None,
            until: frame,
        });
    }

    /// Open `popup` in the record `frame` for a call by the trigger's id, in place of each popup
    /// the call reaches, unless one took the call ahead of it. One that yields moves where it is
    /// open, and as it opens leaves the call to any recorded after it.
    fn take(&mut self, kind: TriggerKind, popup: WidgetId, frame: u64, opening: Opening) {
        let took = |opened: &Opened| opened.kind == kind || opened.kind.is_ahead_of(kind);
        let mut taken = self.0.iter().filter(|opened| took(opened));
        if taken.any(|opened| opened.asked_in == Some(frame)) {
            return;
        }
        if kind.yields
            && let Some(opened) = self.0.iter_mut().find(|opened| opened.is(kind, popup))
            && opened.until >= frame
        {
            opened.opening = opening;
            return;
        }
        self.close_all(kind);
        self.0.push(Opened {
            kind,
            popup,
            opening,
            landing: None,
            asked_in: Some(frame),
            until: frame,
        });
    }

    /// Keep `popup` open past the record `frame`, which shows it; how it opened, `None` while it is
    /// closed.
    fn keep(&mut self, kind: TriggerKind, popup: WidgetId, frame: u64) -> Option<Opened> {
        self.0.retain(|opened| opened.until >= frame);
        let opened = self.0.iter_mut().find(|opened| opened.is(kind, popup))?;
        opened.until = frame + 1;
        Some(*opened)
    }

    fn close(&mut self, kind: TriggerKind, popup: WidgetId) {
        self.0.retain(|opened| !opened.is(kind, popup));
    }

    fn close_all(&mut self, kind: TriggerKind) {
        self.0.retain(|opened| !opened.kind.is_reached_by(kind));
    }

    /// Close what opened at a point, which another opens at now: one right click raises one menu,
    /// of those on its trigger the one recorded last, as an app's on a field after the field's own.
    fn close_pointed(&mut self) {
        self.0
            .retain(|opened| !matches!(opened.opening, Opening::At(_)));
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

/// The widget a popup hangs from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Trigger(Response);

impl Trigger {
    pub(crate) const fn of<E, R>(response: &Response<E, R>) -> Self {
        Self(response.making())
    }

    /// Record `popup`, whose id is `id`, with `body` while `kind`'s popup of that id is open on
    /// the trigger. `opens` says which click of the trigger opens it, `None` for one that only a
    /// call opens.
    #[track_caller]
    pub(crate) fn show<'p, U: Recording, R>(
        self,
        ui: &mut U,
        kind: TriggerKind,
        id: WidgetId,
        opens: Option<OpensOn>,
        popup: impl FnOnce() -> Popup<'p>,
        body: impl FnOnce(&mut U) -> R,
    ) -> Option<Response<OverlayClose, R>> {
        let recorder = ui.recorder();
        if let Some(on) = opens {
            self.open_by_click(
                recorder,
                ByClick {
                    kind,
                    popup: id,
                    on,
                },
            );
        }
        if self.0.disabled {
            kind.close_now(recorder, self.0.id);
            return None;
        }
        let asked = kind.asked(recorder, self.0.id);
        if asked.is_none() && !kind.has_opened(recorder, self.0.id) {
            return None;
        }
        let frame = recorder.record_frame_idx();
        let Opened {
            opening,
            landing,
            asked_in,
            ..
        } = recorder.with_state::<TriggerRow, _>(self.0.id, |_, row| {
            if let Some(opening) = asked {
                row.take(kind, id, frame, opening);
            }
            row.keep(kind, id, frame)
        })?;
        if kind.yields && asked_in == Some(frame) {
            // It opens in the next record, where no popup after it took the call in this one.
            recorder.request_repaint();
            return None;
        }
        let popup = || {
            let popup = popup();
            match landing {
                Some(landing) => popup.landing(landing),
                None => popup,
            }
        };
        let shown = self.show_open(ui, opening, popup, body)?;
        self.close_with(ui.recorder(), kind, shown.id);
        Some(shown)
    }

    fn open_by_click(self, ui: &mut Recorder, by: ByClick) {
        ui.ask_sense(self.0.id, Sense::CLICK);
        self.0.handle(ui, On::Input(self.0.id), by, ByClick::update);
    }

    /// Close `popup` in the trigger's row as it closes on screen.
    fn close_with(self, ui: &mut Recorder, kind: TriggerKind, popup: WidgetId) {
        self.0.handle(
            ui,
            On::Input(popup),
            (kind, popup),
            |&mut (kind, popup), row: &mut TriggerRow, input, _| {
                if let WidgetInput::Close(_) = input {
                    row.close(kind, popup);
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
    ) -> Option<Response<OverlayClose, R>> {
        let anchor = match opening {
            Opening::Below => {
                // A rect that is not the trigger's own came from elsewhere, and no layout moves it.
                if ui.recorder().rect(self.0.id) == self.0.rect {
                    popup::track_anchor(ui.recorder(), self.0.id);
                }
                Anchor::below(self.0.rect?)
            }
            Opening::At(point) => Anchor::at_point(point),
        };
        Some(popup().anchor(anchor).show(ui, body))
    }
}

/// Opens `popup` on the click `on` of its trigger.
#[derive(Debug)]
struct ByClick {
    kind: TriggerKind,
    popup: WidgetId,
    on: OpensOn,
}

impl ByClick {
    fn update(
        &mut self,
        row: &mut TriggerRow,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Infallible>,
    ) {
        let Self { kind, popup, on } = *self;
        let frame = ctx.window.record_frame_idx();
        match (on, input) {
            (OpensOn::Click, WidgetInput::Click(PointerButton::Left, _)) => {
                if row.is_shown(kind, popup, frame) {
                    row.close(kind, popup);
                } else {
                    row.open(kind, popup, frame, Opening::Below, None);
                }
            }
            (OpensOn::SecondaryClick, WidgetInput::Click(PointerButton::Right, click)) => {
                row.close_pointed();
                row.open(kind, popup, frame, Opening::At(click.at), None);
            }
            _ => {}
        }
    }
}
