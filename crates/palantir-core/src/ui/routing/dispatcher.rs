//! [`Dispatcher`]: what a frame does with its edges ahead of the record: each goes to the rows and
//! the handlers of the frame on the screen.

use std::fmt;
use std::mem;

use crate::input::Input;
use crate::input::focus::FocusCause;
use crate::input::frame_edges::{Edge, PointerInput};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_scope::Keystroke;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::commands::{Command, UiCommands};
use crate::ui::overlay_close::OverlayClose;
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::routing::came::Came;
use crate::ui::routing::route::{Awaited, KeyMatch, KeyReaders, OpenEdit, Route, Taker};
use crate::ui::routing::routes::Routes;
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;
use crate::window::window_outbox::WindowOutbox;

/// How many commands one edge or one command may bring in turn, each of a widget whose handler
/// answers the one before, as a focus that moves on: past it two widgets answer each other without
/// end, a logic error.
const MAX_ANSWERS: usize = 256;

/// How many wholes, one in another, an event goes out through: past it a widget takes its own
/// events, or two each other's, a logic error.
const MAX_WHOLES: u32 = 64;

/// What the end of a record has the next frame hand on, the actions among it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndsTold {
    /// Of a hover or a pointer's place, which the record's own layout moved.
    pub hover: bool,
    /// Of anything else.
    pub others: bool,
}

/// Hands each edge of a frame to the routes of the frame on the screen, and carries out what the
/// handlers ask for.
pub struct Dispatcher<A> {
    /// What the record on the screen left.
    shown: Routes,
    /// What the rows and the commands gave that no `update` took yet.
    pub actions: Vec<A>,
    /// What the widgets' handlers ask for, empty between edges.
    commands: UiCommands,
    pub outbox: WindowOutbox<A>,
    /// A widget's handler ran this frame, which may have changed what it shows.
    pub handled: bool,
    /// How many wholes the event on its way has gone out through, 0 between edges.
    wholes: u32,
}

impl<A> Default for Dispatcher<A> {
    fn default() -> Self {
        Self {
            shown: Routes::default(),
            actions: Vec::new(),
            commands: UiCommands::default(),
            outbox: WindowOutbox::default(),
            handled: false,
            wholes: 0,
        }
    }
}

impl<A> fmt::Debug for Dispatcher<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dispatcher")
            .field("shown", &self.shown)
            .field("actions", &self.actions.len())
            .field("commands", &self.commands)
            .field("outbox", &self.outbox)
            .finish_non_exhaustive()
    }
}

impl<A: 'static> Dispatcher<A> {
    /// Run `act` between two frames, as an [`App::update`](crate::App::update) runs ahead of one: it reads `window`, and
    /// what it asks for is carried out as it returns.
    pub fn between<R>(
        &mut self,
        window: &mut Window,
        act: impl FnOnce(&Window, &mut UiCommands) -> R,
    ) -> R {
        let made = act(window, &mut self.commands);
        self.answer(window);
        made
    }

    /// What input is heard by: the rows on the screen.
    pub const fn listeners(&self) -> &Routes {
        &self.shown
    }

    /// Take what the record left in `recorded` as what the screen shows, and leave there what it
    /// showed before.
    pub(crate) const fn take(&mut self, recorded: &mut Routes) {
        mem::swap(&mut self.shown, recorded);
    }

    /// Hand out each edge of the frame, in order, then the close request.
    pub fn dispatch(&mut self, window: &mut Window) {
        self.handled = false;
        window.parts.input.open_dispatch();
        self.tell_focus(window);
        self.tell_hover(window);
        self.answer(window);
        let mut idx = 0;
        while let Some(edge) = window.parts.input.edge(idx) {
            // A press routes by what the edges ahead of it left.
            window.parts.input.resolve_scopes();
            self.deliver_edge(window, edge);
            self.answer(window);
            idx += 1;
        }
        if self.outbox.is_close_asked() {
            self.deliver_close(window);
        }
    }

    /// End the frame's record, past its last pass: take its routes as those of the screen, which
    /// leaves it the ones of the frame before, settle the input on them, and tell the widgets what it
    /// changed: what it left out, where the focus and the hover are now, as it may be the first to
    /// show their widget, and that a modal closed an overlay it cancelled.
    pub(crate) fn end_record(
        &mut self,
        window: &mut Window,
        overlays: &mut OverlayStack,
        routes: &mut Routes,
    ) -> EndsTold {
        self.take(routes);
        // A modal that first recorded in the last pass cancelled an overlay past it: the next frame
        // applies it.
        let cancelled = overlays.needs_pass();
        let settled = window.parts.input.settle(&self.shown);
        let gone = self.deliver_ends(window, routes);
        // The rows of a level told change what the frame shows.
        let focused = self.tell_focus(window);
        let hovered = self.tell_hover(window);
        self.answer(window);
        let held = self.actions.len();
        self.deliver_cancels(window, overlays);
        EndsTold {
            hover: settled || gone.hover || hovered,
            others: cancelled || gone.others || focused || self.actions.len() > held,
        }
    }

    /// Tell each overlay the frame recorded cancelled that a modal closed it.
    fn deliver_cancels(&mut self, window: &mut Window, overlays: &mut OverlayStack) {
        while let Some(overlay) = overlays.next_cancelled() {
            self.deliver_input(window, overlay, WidgetInput::Close(OverlayClose::Dismissed));
            self.answer(window);
        }
    }

    /// Have what a widget had begun as the record left it out end at the rows and the handler it
    /// had `before`: a drag, the focus, the hover. This frame's record has none for it. Which of them
    /// gave actions.
    fn deliver_ends(&mut self, window: &mut Window, before: &mut Routes) -> EndsTold {
        mem::swap(&mut self.shown, before);
        let held = self.actions.len();
        let mut idx = 0;
        while let Some(edge) = window.parts.input.edge(idx) {
            if window.parts.input.is_edge_of_gone(edge) && self.deliver_edge(window, edge) {
                window.parts.input.drop_edge(idx);
            } else {
                idx += 1;
            }
            self.answer(window);
        }
        if let Some(id) = window.parts.input.take_gone_focus() {
            self.deliver_input(window, id, WidgetInput::Focus(false));
            self.answer(window);
        }
        let others = self.actions.len();
        if let Some(id) = window.parts.input.take_gone_hover() {
            self.deliver_input(window, id, WidgetInput::Hover(false));
            self.answer(window);
        }
        mem::swap(&mut self.shown, before);
        EndsTold {
            hover: self.actions.len() > others,
            others: others > held,
        }
    }

    /// Whether anything took `edge`.
    fn deliver_edge(&mut self, window: &mut Window, edge: Edge) -> bool {
        match edge {
            Edge::Pointer(id, input) => {
                let met = self.deliver_input(window, id, input.into());
                let closed = matches!(input, PointerInput::Click(..))
                    && self.deliver(
                        window,
                        Came::Bare,
                        |route, _| matches!(route.on, Awaited::Outside(barrier) if barrier == id),
                    );
                met || closed
            }
            Edge::Key(press) => self.deliver_key(window, press, KeyReaders::All),
            Edge::Piece(press) => self.deliver_key(window, press, KeyReaders::Rows),
            Edge::Text(span) => {
                let text = window.parts.input.take_typed();
                let met = self.deliver_typed(window, WidgetInput::Typed(&text[span.range()]));
                window.parts.input.put_typed(text);
                met
            }
            Edge::Compose => self.deliver_typed(window, WidgetInput::Compose),
            Edge::KeyUp(key) => self.deliver(
                window,
                Came::Bare,
                |route, _| matches!(route.on, Awaited::KeyUp(of) if of.same_key(key)),
            ),
            Edge::Watched(event) => {
                let came = Came::Input(WidgetInput::Pointer(event));
                self.deliver(window, came, |route, input| {
                    matches!(route.on, Awaited::Pointer(wake) if wake.takes(event))
                        && input.hears(route.at.plane)
                })
            }
        }
    }

    /// Give `came` to each route `takes` picks, in record order. It is asked as each route's turn
    /// comes, as a commit ahead of it may have changed what the next is granted. Whether any took
    /// it.
    fn deliver(
        &mut self,
        window: &mut Window,
        came: Came<'_>,
        takes: impl Fn(&Route, &mut Input) -> bool,
    ) -> bool {
        let mut met = false;
        let mut idx = 0;
        while let Some(route) = self.shown.get(idx) {
            idx += 1;
            if takes(&route, &mut window.parts.input) {
                met |= self.give(window, route, came);
            }
        }
        met
    }

    /// Give `came` to the taker of `route`. Whether it took it.
    fn give(&mut self, window: &mut Window, route: Route, came: Came<'_>) -> bool {
        if let Awaited::Key(KeyMatch::Shortcut(_, OpenEdit::Commit)) = route.on {
            self.commit_edit(window);
        }
        let Self { shown, actions, .. } = self;
        match route.to {
            Taker::Row(slot) => shown.rows.run(slot, came, window, actions),
            Taker::Handler(at) => {
                self.handled = true;
                let commands = &mut self.commands;
                let cause = commands.focus_cause;
                if let Came::Input(WidgetInput::Key(_)) = came {
                    commands.focus_cause = FocusCause::Keyboard;
                }
                let made = shown.handlers.run(at, came, window, commands);
                let mut idx = 0;
                while let Some(event) = made.get(idx) {
                    self.deliver_event(window, Came::Event(event), at.whole);
                    idx += 1;
                }
                self.shown.handlers.put_back(at, made);
                // After the events it made, whose handlers act for the same key.
                self.commands.focus_cause = cause;
            }
            Taker::Whole(whole) => self.deliver_event(window, came, whole),
            Taker::Close(overlay, how) => self.commands.close_overlay(overlay, how),
            Taker::Click(id) => {
                let press = came.key();
                if !window.parts.input.takes_key_click(id) {
                    return false;
                }
                window.parts.input.struck(id);
                return self.click(window, id, press.mods);
            }
        }
        true
    }

    /// Click the widget `id` by a key that acts on it, with `mods` held. Whether anything took it.
    fn click(&mut self, window: &mut Window, id: WidgetId, mods: Modifiers) -> bool {
        if !window.parts.input.takes_key_click(id) {
            return false;
        }
        let click = window.parts.input.click_by_key(id, mods);
        self.deliver_input(window, id, WidgetInput::Click(PointerButton::Left, click))
    }

    /// Give `input` to the rows of its edge on the widget `id`, then to the handlers of the widget.
    /// Whether there were any.
    fn deliver_input(&mut self, window: &mut Window, id: WidgetId, input: WidgetInput<'_>) -> bool {
        let input = match input {
            input if !window.parts.input.is_disabled(id) => input,
            WidgetInput::Click(button, _) => WidgetInput::Release(button),
            input if input.ends() => input,
            _ => return false,
        };
        let came = Came::Input(input);
        let rows = self.deliver(
            window,
            came,
            |route, _| matches!(route.on, Awaited::Edge(of, edge) if of == id && edge.takes(&input)),
        );
        let handlers = self.deliver(
            window,
            came,
            |route, _| matches!(route.on, Awaited::Input(of) if of == id),
        );
        rows || handlers
    }

    /// Give an event a handler made to those that take it as one of the widget `by`: the one whose
    /// handler it is, or a whole it is a part of.
    ///
    /// # Panics
    ///
    /// Past [`MAX_WHOLES`].
    fn deliver_event(&mut self, window: &mut Window, event: Came<'_>, by: WidgetId) {
        assert!(
            self.wholes < MAX_WHOLES,
            "widgets take each other's events without end: {by:?}"
        );
        self.wholes += 1;
        let source = event.source(by);
        self.deliver(
            window,
            event,
            |route, _| matches!(route.on, Awaited::Event(of) if of == source),
        );
        self.wholes -= 1;
    }

    fn deliver_key(&mut self, window: &mut Window, press: KeyPress, to: KeyReaders) -> bool {
        let came = Came::Input(WidgetInput::Key(&press));
        self.deliver(window, came, |route, input| {
            route.takes_press(press, to, input)
        })
    }

    /// Hand `typed`, of an input method, to the handlers a typed key would reach.
    fn deliver_typed(&mut self, window: &mut Window, typed: WidgetInput<'_>) -> bool {
        self.deliver(window, Came::Input(typed), |route, input| {
            matches!(route.on, Awaited::Input(id)
                if input.is_granted_to(Keystroke::Committed, id) && !input.is_disabled(id))
        })
    }

    /// Ask the app of the close, and keep the window where it was asked.
    fn deliver_close(&mut self, window: &mut Window) {
        let asks = |route: &Route| matches!(route.on, Awaited::CloseRequest);
        if !self.shown.iter().any(|route| asks(&route)) {
            return;
        }
        self.commit_edit(window);
        self.answer(window);
        self.deliver(window, Came::Bare, |route, _| asks(route));
        self.outbox.veto_close();
    }

    /// Have the focused field hand over what is typed in it, or the one whose menu is open.
    fn commit_edit(&mut self, window: &mut Window) {
        let focused = window.focused();
        let overlay = window.parts.input.blocking_root();
        for id in focused
            .into_iter()
            .chain(overlay.filter(|_| overlay != focused))
        {
            self.deliver_input(window, id, WidgetInput::Commit);
        }
    }

    /// Tell the widgets the focus moved between, and those around the one it came to that wait for
    /// it. Whether any took it.
    fn tell_focus(&mut self, window: &mut Window) -> bool {
        let Some(moved) = window.parts.input.take_focus_handover() else {
            return false;
        };
        let mut met = false;
        if let Some(from) = moved.from {
            met |= self.deliver_input(window, from, WidgetInput::Focus(false));
        }
        if let Some(to) = moved.to {
            met |= self.deliver_input(window, to, WidgetInput::Focus(true));
            let came = Came::Input(WidgetInput::Focus(true));
            met |= self.deliver(
                window,
                came,
                |route, input| matches!(route.on, Awaited::FocusIn(around) if input.is_focus_within(around)),
            );
        }
        met
    }

    /// Tell the widgets the hover moved between. Whether any took it.
    fn tell_hover(&mut self, window: &mut Window) -> bool {
        let Some(moved) = window.parts.input.take_hover_handover() else {
            return false;
        };
        let mut met = false;
        if let Some(from) = moved.from {
            met |= self.deliver_input(window, from, WidgetInput::Hover(false));
        }
        if let Some(to) = moved.to {
            met |= self.deliver_input(window, to, WidgetInput::Hover(true));
        }
        met
    }

    /// Carry out what the widgets' handlers asked for, and what that has them ask in turn.
    ///
    /// # Panics
    ///
    /// Past `MAX_ANSWERS`.
    pub fn answer(&mut self, window: &mut Window) {
        let mut left = MAX_ANSWERS;
        while let Some(command) = self.commands.next() {
            assert!(
                left > 0,
                "widgets answer each other's commands without end: {command:?}",
            );
            left -= 1;
            self.run_command(window, command);
        }
    }

    /// Carry out one command, of a handler or of the app.
    pub fn run_command(&mut self, window: &mut Window, command: Command) {
        match command {
            Command::CommitEdit => self.commit_edit(window),
            Command::EndEdit(id, end) => {
                self.deliver_input(window, id, WidgetInput::End(end));
            }
            Command::Change(change) => change(window),
            Command::Focus(to) => {
                to.apply(&mut window.parts.input);
                self.tell_focus(window);
            }
            Command::Click(id) => {
                self.click(window, id, Modifiers::NONE);
            }
            Command::CloseOverlay(id, how) => {
                self.deliver_input(window, id, WidgetInput::Close(how));
            }
            Command::CloseWindow(token) => {
                self.outbox.commands.close(token);
            }
            Command::CopyText(text) => window.parts.resources.clipboard().set_text(&text),
            Command::CopyImage(image) => window.parts.resources.clipboard().set_image(&image),
            Command::PasteInto(id) => {
                if let Ok(Some(text)) = window.parts.resources.clipboard().text() {
                    self.deliver_input(window, id, WidgetInput::Pasted(&text));
                }
            }
            Command::TypeInto(id, text) => {
                self.deliver_input(window, id, WidgetInput::Typed(&text));
            }
        }
    }
}
