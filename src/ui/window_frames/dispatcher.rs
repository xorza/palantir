//! [`Dispatcher`]: what a frame does ahead of its record: each edge to the rows and the behaviors of
//! the frame on the screen, the actions to the app's `update`, and what that asks for.

use std::fmt;
use std::mem;

use crate::common::tracy;
use crate::common::type_slots::Slot;
use crate::input::Input;
use crate::input::frame_edges::{Edge, PointerAround, PointerStep, ScrollStep, StepKind};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::primitives::input::shortcut::Shortcut;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::behavior::WidgetInput;
use crate::ui::commands::{Answer, Ask, Command, Commands, UiCommands};
use crate::ui::overlay_close::OverlayClose;
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::routes::{KeyMatch, On, OpenEdit, Routes, Then, WidgetEdge};
use crate::ui::row_maps::{Made, RowInput, Rows};
use crate::ui::window::Window;
use crate::ui::window_frames::screenshot_lane::ScreenshotLane;
use crate::window::error::ScreenshotError;
use crate::window::screenshot::{Screenshot, ScreenshotId};
use crate::window::window_outbox::WindowOutbox;

/// How many times a frame runs [`App::update`], each past the first over what the commands of the one
/// before brought back. What the last leaves takes the next frame. As Masonry runs its passes again
/// to a static limit
/// ([pass system](https://github.com/linebender/xilem/blob/main/masonry_core/src/doc/pass_system.md)).
pub(crate) const MAX_ROUNDS: usize = 8;

/// How many commands one edge or one command may bring in turn, each of a widget whose behavior
/// answers the one before, as a focus that moves on: past it two widgets answer each other without
/// end, a logic error.
const MAX_ANSWERS: usize = 256;

/// What [`Dispatcher::update`] left of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Updated {
    /// The app asked to leave the window as it shows, and nothing else moved it.
    pub(super) skips: bool,
    /// The app answered its own actions past [`MAX_ROUNDS`].
    pub(super) actions_left: bool,
}

/// Who reads a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyReaders {
    All,
    /// The rows alone, as the behaviors got the text it is a piece of.
    Rows,
}

/// Hands the frame's edges to the rows on the screen and the actions they give to
/// [`App::update`], and carries out what the behaviors and the app ask for.
pub(super) struct Dispatcher<A> {
    /// The rows on the screen.
    shown: Rows<A>,
    /// The rows of the record before the one on the screen, for what a record ends. Its buffers are
    /// the next record's.
    before: Rows<A>,
    /// What the rows and the commands gave that no `update` took yet.
    actions: Vec<A>,
    /// The screenshots asked for by command, at most as many as a window owes.
    shots: Vec<Shot<A>>,
    /// What the app's `update` asks for, empty between frames.
    commands: Commands<A>,
    /// What the widgets' behaviors ask for, empty between edges.
    widget_commands: UiCommands,
    pub(super) outbox: WindowOutbox,
    /// A widget's behavior ran this frame, which may have changed what it shows.
    behaved: bool,
}

/// A screenshot a command asked for, and the action its answer is.
struct Shot<A> {
    id: ScreenshotId,
    map: Answer<Result<Screenshot, ScreenshotError>, A>,
}

impl<A> Default for Dispatcher<A> {
    fn default() -> Self {
        Self {
            shown: Rows::default(),
            before: Rows::default(),
            actions: Vec::new(),
            shots: Vec::new(),
            commands: Commands::default(),
            widget_commands: UiCommands::default(),
            outbox: WindowOutbox::default(),
            behaved: false,
        }
    }
}

impl<A> fmt::Debug for Dispatcher<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dispatcher")
            .field("shown", &self.shown)
            .field("actions", &self.actions.len())
            .field("shots", &self.shots.len())
            .field("commands", &self.commands)
            .field("widget_commands", &self.widget_commands)
            .field("outbox", &self.outbox)
            .finish_non_exhaustive()
    }
}

impl<A: 'static> Dispatcher<A> {
    /// Hand the frame's edges to the frame on the screen, and what they give to `app`.
    pub(super) fn update<T: App<Action = A>>(
        &mut self,
        app: &mut T,
        window: &mut Window,
        lane: &mut ScreenshotLane,
    ) -> Updated {
        tracy::zone!("Dispatcher::update");
        self.behaved = false;
        self.land_screenshot(lane);
        self.dispatch(window);
        let mut skips = true;
        for _ in 0..MAX_ROUNDS {
            // Out for the call, as the drain borrows it; back for its buffer.
            let mut list = mem::take(&mut self.actions);
            #[expect(
                clippy::iter_with_drain,
                reason = "the buffer goes back, so a warm frame allocates none"
            )]
            app.update(window, list.drain(..), &mut self.commands);
            self.actions = list;
            skips &= self.commands.take_skip();
            skips &= !self.carry_out(window, lane);
            if self.actions.is_empty() {
                break;
            }
        }
        let actions_left = self.has_actions();
        Updated {
            skips: skips && !actions_left && !self.behaved && window.input.is_still(),
            actions_left,
        }
    }

    /// Whether actions wait for an `update`.
    pub(super) const fn has_actions(&self) -> bool {
        !self.actions.is_empty()
    }

    /// Run `act` between two frames, as an [`App::update`] runs ahead of one: it reads `window`, and
    /// what it asks for is carried out as it returns.
    pub(super) fn between<R>(
        &mut self,
        window: &mut Window,
        act: impl FnOnce(&Window, &mut UiCommands) -> R,
    ) -> R {
        let made = act(window, &mut self.widget_commands);
        self.answer(window);
        made
    }

    /// What input is heard by: the rows on the screen.
    pub(super) const fn listeners(&self) -> &Routes {
        &self.shown.routes
    }

    /// Lend the record about to run the buffers of the rows before the ones on the screen.
    pub(super) const fn lend_rows(&mut self, ui: &mut Ui<A>) {
        self.before.swap_with(ui);
    }

    /// Take the record's rows as the ones on the screen, and keep those as the rows before.
    pub(super) const fn take_rows(&mut self, ui: &mut Ui<A>) {
        mem::swap(&mut self.before, &mut self.shown);
        self.shown.swap_with(ui);
    }

    /// Hand out each edge of the frame, in order, then the close request.
    fn dispatch(&mut self, window: &mut Window) {
        window.input.open_dispatch();
        self.tell_focus(window);
        self.tell_hover(window);
        self.answer(window);
        let mut idx = 0;
        while let Some(edge) = window.input.edge(idx) {
            // A press routes by what the edges ahead of it left.
            window.input.resolve_scopes();
            self.deliver_edge(window, edge);
            self.answer(window);
            idx += 1;
        }
        if self.outbox.is_close_asked() {
            self.deliver_close(window);
        }
    }

    /// Tell the widgets what the record ended: what it left out, where the focus is, as it may be on
    /// a widget it is the first to show, and that a modal closed an overlay it cancelled. Whether a
    /// frame has to hand on what they gave, the actions among it.
    pub(super) fn end_record(&mut self, window: &mut Window, overlays: &mut OverlayStack) -> bool {
        let ended = self.deliver_ends(window);
        // The rows of a focus told change what the frame shows.
        let told = self.tell_focus(window);
        if told {
            self.answer(window);
        }
        let cancelled = self.deliver_cancels(window, overlays);
        told || ((ended || cancelled) && self.has_actions())
    }

    /// Tell each overlay the frame recorded cancelled that a modal closed it. Whether there was any.
    fn deliver_cancels(&mut self, window: &mut Window, overlays: &mut OverlayStack) -> bool {
        let mut any = false;
        while let Some(overlay) = overlays.next_cancelled() {
            any = true;
            self.deliver(window, overlay, WidgetInput::Close(OverlayClose::Dismissed));
            self.answer(window);
        }
        any
    }

    /// Have what a widget had begun as the record left it out end at the rows and the behavior it
    /// had: a drag, the focus, the hover. This frame's record has none for it. Whether anything
    /// ended.
    fn deliver_ends(&mut self, window: &mut Window) -> bool {
        let input = &mut window.input;
        let unfocused = input.take_gone_focus();
        let left = input.take_gone_hover();
        let ended = input.edge(0).is_some() || unfocused.is_some() || left.is_some();
        if ended {
            mem::swap(&mut self.shown, &mut self.before);
            let mut idx = 0;
            while let Some(edge) = window.input.edge(idx) {
                if self.deliver_edge(window, edge) {
                    window.input.drop_edge(idx);
                } else {
                    idx += 1;
                }
                self.answer(window);
            }
            if let Some(id) = unfocused {
                self.deliver(window, id, WidgetInput::Focus(false));
            }
            if let Some(id) = left {
                self.deliver(window, id, WidgetInput::Hover(false));
            }
            self.answer(window);
            mem::swap(&mut self.shown, &mut self.before);
        }
        ended
    }

    /// Whether anything took `edge`.
    fn deliver_edge(&mut self, window: &mut Window, edge: Edge) -> bool {
        match edge {
            Edge::Pointer(step) => {
                let input = step_input(&window.input, step);
                let met = self.deliver(window, step.id, input);
                match step.kind {
                    StepKind::Clicked { .. } => self.deliver_outside(step.id) || met,
                    _ => met,
                }
            }
            Edge::Scroll(step) => {
                let input = scroll_input(&window.input, step);
                self.deliver(window, step.id, input)
            }
            Edge::Key(press) => self.deliver_key(window, press, KeyReaders::All),
            Edge::Piece(press) => self.deliver_key(window, press, KeyReaders::Rows),
            Edge::Text(span) => {
                let text = window.input.take_typed();
                let met = self.deliver_typed(window, WidgetInput::Typed(&text[span.range()]));
                window.input.put_typed(text);
                met
            }
            Edge::Compose => self.deliver_typed(window, WidgetInput::Compose),
            Edge::KeyUp(key) => self.deliver_key_up(key),
            Edge::Watched(event) => self.deliver_watched(window, event),
        }
    }

    /// Run the rows of `input` on the widget `id`, then each behavior that takes it, in record order.
    /// Whether there were any.
    fn deliver(&mut self, window: &mut Window, id: WidgetId, input: WidgetInput<'_>) -> bool {
        let input = match input {
            input if !window.input.is_disabled(id) => input,
            WidgetInput::Click(button, _) => WidgetInput::Release(button),
            input if input.ends() => input,
            _ => return false,
        };
        let mut met = false;
        for route in self.shown.routes.iter() {
            if let On::Widget(of, edge) = route.on
                && of == id
                && edge.meets(&input)
            {
                match route.then {
                    Then::Map(slot) => {
                        self.shown
                            .maps
                            .give(slot, RowInput::Widget(input), &mut self.actions);
                    }
                    Then::Close(overlay, how) => self.widget_commands.close_overlay(overlay, how),
                    Then::Behave(..) | Then::Click(_) => {
                        unreachable!("an edge gives an action or closes an overlay")
                    }
                }
                met = true;
            }
        }
        let mut idx = 0;
        while let Some(route) = self.shown.routes.get(idx) {
            idx += 1;
            if let (On::Widget(of, WidgetEdge::Any), Then::Behave(slot, whole)) =
                (route.on, route.then)
                && of == id
            {
                self.behave(window, slot, whole, input);
                met = true;
            }
        }
        met
    }

    /// Run the behavior at `slot` over `input`, with the state of the widget `whole`, then the rows of
    /// each event it made.
    fn behave(&mut self, window: &mut Window, slot: Slot, whole: WidgetId, input: WidgetInput<'_>) {
        self.behaved = true;
        let events = self
            .shown
            .routes
            .run(slot, whole, input, window, &mut self.widget_commands);
        self.give_events(window, slot, whole, events);
    }

    /// Hand each of the `events` the last run at `slot` made for the widget `whole` to its rows, and to
    /// the widget it is a part of, whose own events go on so.
    fn give_events(&mut self, window: &mut Window, slot: Slot, whole: WidgetId, events: usize) {
        for idx in 0..events {
            let mut at = 0;
            while let Some(route) = self.shown.routes.get(at) {
                at += 1;
                if !matches!(route.on, On::Widget(of, WidgetEdge::Event) if of == whole) {
                    continue;
                }
                match route.then {
                    Then::Map(map) => {
                        let event = self.shown.routes.event(slot, idx);
                        let made = Made {
                            event,
                            by: whole,
                            window,
                        };
                        self.shown
                            .maps
                            .give(map, RowInput::Event(made), &mut self.actions);
                    }
                    Then::Behave(hearer, outer) => {
                        let made = self.shown.routes.run_hearer(
                            hearer,
                            outer,
                            (slot, idx),
                            window,
                            &mut self.widget_commands,
                        );
                        self.give_events(window, hearer, outer, made);
                    }
                    Then::Click(_) | Then::Close(..) => {
                        unreachable!("an event gives an action or goes to a hearer")
                    }
                }
            }
        }
    }

    /// Close the overlay whose barrier `id` is.
    fn deliver_outside(&mut self, id: WidgetId) -> bool {
        self.close_where(|on| matches!(on, On::Outside(barrier) if barrier == id))
    }

    /// Ask each overlay to close whose route `meets` finds.
    fn close_where(&mut self, meets: impl Fn(On) -> bool) -> bool {
        let mut met = false;
        for route in self.shown.routes.iter() {
            if meets(route.on)
                && let Then::Close(overlay, how) = route.then
            {
                self.widget_commands.close_overlay(overlay, how);
                met = true;
            }
        }
        met
    }

    fn deliver_key(&mut self, window: &mut Window, press: KeyPress, to: KeyReaders) -> bool {
        let mut met = false;
        let mut idx = 0;
        while let Some(route) = self.shown.routes.get(idx) {
            idx += 1;
            let input = &mut window.input;
            match route.on {
                On::Key(on, reader) if on.matches(press) => {
                    let heard = match on {
                        KeyMatch::Every | KeyMatch::Overheard(_) => input.hears(reader.plane),
                        KeyMatch::Strike(_, id) => {
                            input.focus_is_in(id) && input.is_granted(press, reader)
                        }
                        KeyMatch::Within(_, id) => {
                            input.focus_is_in(id)
                                && !input.is_disabled(id)
                                && input.is_granted(press, reader)
                        }
                        KeyMatch::Shortcut(..) | KeyMatch::Key(_) => {
                            input.is_granted(press, reader)
                        }
                    };
                    if !heard {
                        continue;
                    }
                    if matches!(on, KeyMatch::Shortcut(_, OpenEdit::Commit)) {
                        self.commit_edit(window);
                    }
                    match route.then {
                        Then::Map(slot) => {
                            self.shown
                                .maps
                                .give(slot, RowInput::Key(press), &mut self.actions);
                            met = true;
                        }
                        Then::Click(id) => {
                            let input = &mut window.input;
                            // A held press keeps its gesture, and clicks as it lifts.
                            if input.is_disabled(id) || input.is_pressed(id) {
                                continue;
                            }
                            if matches!(on, KeyMatch::Strike(..)) {
                                input.struck(id);
                            }
                            let click = input.click_by_key(id, press.mods);
                            let click = WidgetInput::Click(PointerButton::Left, click);
                            met |= self.deliver(window, id, click);
                        }
                        Then::Behave(slot, whole) => {
                            self.behave(window, slot, whole, WidgetInput::Key(&press));
                            met = true;
                        }
                        Then::Close(..) => unreachable!("Escape closes through its own route"),
                    }
                }
                On::Escape(overlay)
                    if Shortcut::key(Key::Escape).matches(press)
                        && input.is_granted_to(press.class(), overlay) =>
                {
                    self.widget_commands
                        .close_overlay(overlay, OverlayClose::Dismissed);
                    met = true;
                }
                On::Widget(id, WidgetEdge::Any)
                    if to == KeyReaders::All
                        && input.is_granted_to(press.class(), id)
                        && !input.is_disabled(id) =>
                {
                    if let Then::Behave(slot, whole) = route.then {
                        self.behave(window, slot, whole, WidgetInput::Key(&press));
                        met = true;
                    }
                }
                _ => {}
            }
        }
        met
    }

    /// Hand `input`, of an input method, to the behaviors a typed key would reach.
    fn deliver_typed(&mut self, window: &mut Window, typed: WidgetInput<'_>) -> bool {
        let mut met = false;
        let mut idx = 0;
        while let Some(route) = self.shown.routes.get(idx) {
            idx += 1;
            let input = &window.input;
            if let (On::Widget(id, WidgetEdge::Any), Then::Behave(slot, whole)) =
                (route.on, route.then)
                && input.is_granted_to(KeyClass::Text, id)
                && !input.is_disabled(id)
            {
                self.behave(window, slot, whole, typed);
                met = true;
            }
        }
        met
    }

    fn deliver_key_up(&mut self, key: Key) -> bool {
        self.deliver_bare(|on| matches!(on, On::KeyUp(of) if of.same_key(key)))
    }

    /// Run the rows `meets` finds, whose edge says no more than that it came.
    fn deliver_bare(&mut self, meets: impl Fn(On) -> bool) -> bool {
        let mut met = false;
        for route in self.shown.routes.iter() {
            if meets(route.on)
                && let Then::Map(slot) = route.then
            {
                self.shown
                    .maps
                    .give(slot, RowInput::Bare, &mut self.actions);
                met = true;
            }
        }
        met
    }

    fn deliver_watched(&mut self, window: &mut Window, event: PointerEvent) -> bool {
        let mut met = false;
        let mut idx = 0;
        while let Some(route) = self.shown.routes.get(idx) {
            idx += 1;
            let On::Pointer(wake, plane) = route.on else {
                continue;
            };
            if !wake.takes(event) || !window.input.hears(plane) {
                continue;
            }
            match route.then {
                Then::Map(slot) => {
                    self.shown
                        .maps
                        .give(slot, RowInput::Pointer(event), &mut self.actions);
                }
                Then::Behave(slot, whole) => {
                    self.behave(window, slot, whole, WidgetInput::Pointer(event));
                }
                Then::Click(_) | Then::Close(..) => {
                    unreachable!("a watched event gives an action or goes to a behavior")
                }
            }
            met = true;
        }
        met
    }

    /// Ask the app of the close, and keep the window where it was asked.
    fn deliver_close(&mut self, window: &mut Window) {
        let asks = |on: On| matches!(on, On::CloseRequest);
        if !self.shown.routes.iter().any(|route| asks(route.on)) {
            return;
        }
        self.commit_edit(window);
        self.answer(window);
        self.deliver_bare(asks);
        self.outbox.veto_close();
    }

    /// Have the focused field hand over what is typed in it, or the one whose menu is open.
    fn commit_edit(&mut self, window: &mut Window) {
        let focused = window.focused();
        let overlay = window.input.blocking_root();
        for id in focused
            .into_iter()
            .chain(overlay.filter(|_| overlay != focused))
        {
            self.deliver(window, id, WidgetInput::Commit);
        }
    }

    /// Tell the widgets the focus moved between, and those around the one it came to that wait for
    /// it. Whether any took it.
    fn tell_focus(&mut self, window: &mut Window) -> bool {
        let Some(moved) = window.input.take_focus_handover() else {
            return false;
        };
        let mut met = false;
        if let Some(from) = moved.from {
            met |= self.deliver(window, from, WidgetInput::Focus(false));
        }
        if let Some(to) = moved.to {
            met |= self.deliver(window, to, WidgetInput::Focus(true));
            met |= self.deliver_focus_in(window);
        }
        met
    }

    fn deliver_focus_in(&mut self, window: &mut Window) -> bool {
        let mut met = false;
        let mut idx = 0;
        while let Some(route) = self.shown.routes.get(idx) {
            idx += 1;
            if let (On::FocusIn(container), Then::Behave(slot, whole)) = (route.on, route.then)
                && window.input.focus_is_in(container)
            {
                self.behave(window, slot, whole, WidgetInput::Focus(true));
                met = true;
            }
        }
        met
    }

    fn tell_hover(&mut self, window: &mut Window) {
        if let Some(moved) = window.input.take_hover_handover() {
            if let Some(from) = moved.from {
                self.deliver(window, from, WidgetInput::Hover(false));
            }
            if let Some(to) = moved.to {
                self.deliver(window, to, WidgetInput::Hover(true));
            }
        }
    }

    /// Carry out what the widgets' behaviors asked for, and what that has them ask in turn.
    ///
    /// # Panics
    ///
    /// Past [`MAX_ANSWERS`].
    fn answer(&mut self, window: &mut Window) {
        let mut left = MAX_ANSWERS;
        while let Some(command) = self.widget_commands.next() {
            assert!(
                left > 0,
                "widgets answer each other's commands without end: {command:?}",
            );
            left -= 1;
            self.run_command(window, command);
        }
    }

    /// Carry out what `update` asked for, each command with what it brings about before the next.
    /// Whether there was any.
    fn carry_out(&mut self, window: &mut Window, lane: &mut ScreenshotLane) -> bool {
        let mut any = false;
        while let Some(command) = self.commands.next() {
            any = true;
            match command {
                Command::Ask => {
                    let ask = self.commands.next_ask();
                    self.run_ask(window, lane, ask);
                }
                command => self.run_command(window, command),
            }
            self.answer(window);
        }
        any
    }

    fn run_ask(&mut self, window: &Window, lane: &mut ScreenshotLane, ask: Ask<A>) {
        match ask {
            Ask::Send(action) => self.actions.push(action),
            Ask::PasteText(map) => {
                let text = window.resources.clipboard().text().ok().flatten();
                self.actions.extend(text.map(map));
            }
            Ask::PasteImage(map) => {
                let image = window.resources.clipboard().image().ok().flatten();
                self.actions.extend(image.map(map));
            }
            Ask::Screenshot { region, map } => {
                match lane.ask(region, window.display().logical_rect()) {
                    Ok(id) => {
                        // What the host dropped unpainted lands no more.
                        self.shots.retain(|shot| lane.owes(shot.id));
                        self.shots.push(Shot { id, map });
                    }
                    Err(error) => self.actions.push(map(Err(error))),
                }
            }
        }
    }

    fn run_command(&mut self, window: &mut Window, command: Command) {
        match command {
            Command::CommitEdit => self.commit_edit(window),
            Command::EndEdit(id, end) => {
                self.deliver(window, id, WidgetInput::End(end));
            }
            Command::Change(change) => {
                change(window);
                self.tell_focus(window);
            }
            Command::Click(id) => {
                let click = window.input.click_by_key(id, Modifiers::NONE);
                if !window.input.is_disabled(id) {
                    self.deliver(window, id, WidgetInput::Click(PointerButton::Left, click));
                }
            }
            Command::CloseOverlay(id, how) => {
                self.deliver(window, id, WidgetInput::Close(how));
            }
            Command::OpenWindow(token, config) => {
                self.outbox.commands.open(token, *config);
            }
            Command::CloseWindow(token) => {
                self.outbox.commands.close(token);
            }
            Command::CopyText(text) => window.resources.clipboard().set_text(&text),
            Command::CopyImage(image) => window.resources.clipboard().set_image(&image),
            Command::PasteInto(id) => {
                if let Ok(Some(text)) = window.resources.clipboard().text() {
                    self.deliver(window, id, WidgetInput::Pasted(&text));
                }
            }
            Command::TypeInto(id, text) => {
                self.deliver(window, id, WidgetInput::Typed(&text));
            }
            Command::Ask => unreachable!("an ask is of the app's commands, which run it"),
        }
    }

    /// Hand over what landed in `lane` for this frame, where a command asked for it.
    fn land_screenshot(&mut self, lane: &ScreenshotLane) {
        let Some(landed) = lane.landed() else {
            return;
        };
        let id = landed.id();
        for shot in self.shots.extract_if(.., |shot| shot.id == id) {
            self.actions.push((shot.map)(landed.image().cloned()));
        }
    }
}

fn step_input(input: &Input, step: PointerStep) -> WidgetInput<'static> {
    let PointerStep {
        id,
        button,
        kind,
        around: PointerAround { at, over, mods },
    } = step;
    let local = input.local_point(id, at);
    let click = |count| Click {
        count,
        at,
        local,
        mods,
    };
    match kind {
        StepKind::Pressed { count } => WidgetInput::Press(button, click(count)),
        StepKind::Clicked { count } => WidgetInput::Click(button, click(count)),
        StepKind::Released => WidgetInput::Release(button),
        StepKind::Dragged { phase, travel } => WidgetInput::Drag(
            button,
            Drag {
                phase,
                travel: input.local_travel(id, travel),
                at,
                local,
                over,
                mods,
            },
        ),
    }
}

fn scroll_input(input: &Input, step: ScrollStep) -> WidgetInput<'static> {
    let ScrollStep { id, delta, around } = step;
    WidgetInput::Scroll(ScrollInput {
        delta,
        at: around.at,
        local: input.local_point(id, around.at),
        mods: around.mods,
    })
}
