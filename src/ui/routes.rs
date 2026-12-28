//! [`Routes`]: where each edge of a recorded frame goes: a widget's handler, or a row of the app.

use std::any::{Any, TypeId};
use std::fmt;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::input::listens::Listens;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::scene::plane::Plane;
use crate::ui::commands::UiCommands;
use crate::ui::handler::{EventHandler, Handler, HandlerCtx};
use crate::ui::widget_input::WidgetInput;
use crate::ui::window::Window;

/// What a record routed: kept until the next record, as the tree is, over paint-only frames too, so
/// an edge meets the frame on the screen. As GPUI calls the listeners of its `rendered_frame`
/// ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). Its buffers keep their
/// capacity from record to record.
#[derive(Default)]
pub(super) struct Routes {
    /// In record order.
    list: Vec<Route>,
    /// What the [`Route::Pointer`]s of the list take, as each move of the pointer asks.
    pointer: PointerWake,
    handlers: TypeSlots<dyn Handling>,
}

impl fmt::Debug for Routes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Routes")
            .field("list", &self.list)
            .finish_non_exhaustive()
    }
}

/// The edge a route waits for, and who takes it: each edge holds the takers it may have, and no
/// other.
#[derive(Clone, Copy, Debug)]
pub(super) enum Route {
    /// One edge of a widget.
    Edge(WidgetId, WidgetEdge, EdgeTaker),
    /// Whatever input reaches a widget.
    Input(WidgetId, HandlerAt),
    /// What a widget's handler hands over, of one type: a widget may make events of several, as a
    /// number field its own and its editor's.
    Event(EventSource, Taker),
    Key(KeyMatch, KeyReader, KeyTaker),
    KeyUp(Key, Slot),
    Pointer(PointerWake, Plane, Taker),
    /// A press of any button that began and ended on `barrier` closes `overlay`, also a disabled
    /// one.
    Outside {
        barrier: WidgetId,
        overlay: WidgetId,
    },
    /// Escape closes this overlay, where it is granted to the overlay itself, also a disabled one.
    Escape(WidgetId),
    CloseRequest(Slot),
    /// The focus came to this widget or into its subtree.
    FocusIn(WidgetId, HandlerAt),
}

/// The events of one type a widget makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EventSource {
    widget: WidgetId,
    event: TypeId,
}

/// An event a handler made, its type erased between the handler and what takes it.
#[derive(Clone, Copy)]
pub(super) struct ErasedEvent<'a>(&'a dyn Any);

/// Who takes an event of a widget, or a watched pointer event: a row, or a handler.
#[derive(Clone, Copy, Debug)]
pub(super) enum Taker {
    Map(Slot),
    Handler(HandlerAt),
}

/// Who takes one edge of a widget: a row, or the overlay it asks to close.
#[derive(Clone, Copy, Debug)]
pub(super) enum EdgeTaker {
    Map(Slot),
    Close(WidgetId),
}

/// Who takes a press of a key: a row, a handler, or the widget it clicks.
#[derive(Clone, Copy, Debug)]
pub(super) enum KeyTaker {
    Map(Slot),
    Handler(HandlerAt),
    Click(WidgetId),
}

/// A handler of input or of events, and the widget whose state and events it has.
#[derive(Clone, Copy, Debug)]
pub(super) struct HandlerAt {
    slot: Slot,
    pub(super) whole: WidgetId,
}

/// An edge of one widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WidgetEdge {
    Press(PointerButton),
    Click(PointerButton),
    /// The second click of a run.
    DoubleClick,
    Drag(PointerButton),
    Scroll,
    Hover,
    Focus,
}

/// A press a route takes, where it is granted to the route's reader.
#[derive(Clone, Copy, Debug)]
pub(super) enum KeyMatch {
    /// The chord, its modifiers exactly; the open edit first does as it says.
    Shortcut(Shortcut, OpenEdit),
    /// The key, whatever the modifiers.
    Key(Key),
    /// Every press of the reader's plane, granted or not.
    Every,
    /// The chord, on the reader's plane, granted or not.
    Overheard(Shortcut),
    /// A strike of a class, no repeat, while the focus is in the widget.
    Strike(KeyFilter, WidgetId),
    /// A press of a class while the focus is in the widget.
    Within(KeyFilter, WidgetId),
}

/// What becomes of an edit in progress as a chord's row acts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenEdit {
    /// It hands over what is typed first and goes on, so what the chord saves or runs has it, as
    /// AppKit's [`commitEditing`](https://developer.apple.com/documentation/appkit/nseditor).
    #[default]
    Commit,
    /// It is left alone, for a chord that reads no value: a zoom must not apply half a number.
    Keep,
}

impl EventSource {
    pub(super) const fn of<E: 'static>(widget: WidgetId) -> Self {
        Self {
            widget,
            event: TypeId::of::<E>(),
        }
    }
}

impl<'a> ErasedEvent<'a> {
    /// The routes `widget` makes it for.
    pub(super) fn source(self, widget: WidgetId) -> EventSource {
        EventSource {
            widget,
            event: self.0.type_id(),
        }
    }

    /// The event as the `E` its route names.
    pub(super) fn get<E: 'static>(self) -> &'a E {
        self.0
            .downcast_ref()
            .expect("a route names the type of its events")
    }
}

impl WidgetEdge {
    pub(super) const fn meets(self, input: &WidgetInput<'_>) -> bool {
        match (self, input) {
            (Self::Press(want), WidgetInput::Press(button, _))
            | (Self::Click(want), WidgetInput::Click(button, _))
            | (Self::Drag(want), WidgetInput::Drag(button, _)) => want.idx() == button.idx(),
            (Self::DoubleClick, WidgetInput::Click(PointerButton::Left, click)) => click.count == 2,
            (Self::Scroll, WidgetInput::Scroll(_))
            | (Self::Hover, WidgetInput::Hover(_))
            | (Self::Focus, WidgetInput::Focus(_)) => true,
            _ => false,
        }
    }
}

impl KeyMatch {
    /// Whether the press is one this waits for, wherever it is granted.
    pub(super) fn matches(&self, press: KeyPress) -> bool {
        match *self {
            Self::Shortcut(shortcut, _) | Self::Overheard(shortcut) => shortcut.matches(press),
            Self::Key(key) => key.same_key(press.key),
            Self::Every => true,
            Self::Strike(classes, _) => {
                !press.repeat
                    && matches!(press.class(), KeyClass::Space | KeyClass::Enter)
                    && classes.takes(press.class())
            }
            Self::Within(classes, _) => classes.takes(press.class()),
        }
    }

    /// The widget the focus has to be in, for one that asks it.
    const fn focus_holder(&self) -> Option<WidgetId> {
        match *self {
            Self::Strike(_, id) | Self::Within(_, id) => Some(id),
            Self::Shortcut(..) | Self::Key(_) | Self::Every | Self::Overheard(_) => None,
        }
    }
}

impl Listens for Routes {
    fn hears_press(&self, press: KeyPress, input: &Input) -> bool {
        self.list.iter().any(|route| match route {
            Route::Key(on, ..) => {
                on.matches(press) && on.focus_holder().is_none_or(|id| input.focus_is_in(id))
            }
            Route::Escape(_) => Shortcut::key(Key::Escape).matches(press),
            Route::Input(id, _) => input.is_granted_to(press.class(), *id),
            _ => false,
        })
    }

    fn names_press(&self, press: KeyPress) -> bool {
        self.list.iter().any(|route| match route {
            Route::Key(on, ..) => match on {
                KeyMatch::Shortcut(..) | KeyMatch::Key(_) | KeyMatch::Overheard(_) => {
                    on.matches(press)
                }
                KeyMatch::Every | KeyMatch::Strike(..) | KeyMatch::Within(..) => false,
            },
            _ => false,
        })
    }

    fn hears_release(&self, key: Key) -> bool {
        self.list
            .iter()
            .any(|route| matches!(route, Route::KeyUp(of, _) if of.same_key(key)))
    }

    fn hears_pointer(&self, event: PointerEvent) -> bool {
        self.pointer.takes(event)
    }
}

impl Routes {
    pub(super) fn clear(&mut self) {
        self.list.clear();
        self.pointer = PointerWake::NONE;
        for store in self.handlers.iter_mut() {
            store.clear();
        }
    }

    pub(super) fn push(&mut self, route: Route) {
        if let Route::Pointer(wake, ..) = route {
            self.pointer = self.pointer.union(wake);
        }
        self.list.push(route);
    }

    /// Hold `handler` for the route of input that runs it, with the state and the events of the
    /// widget `whole`.
    pub(super) fn hold_input<S: Default + 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        mut handler: impl Handler<S, E>,
    ) -> HandlerAt {
        self.keep(whole, move |came, run: &mut Run<'_, E>| {
            let Came::Input(input) = came else {
                unreachable!("a route of input gives input");
            };
            run.with_state(|state, ctx| handler(state, input, ctx));
        })
    }

    /// [`Self::hold_input`] for a route of the events `P` another widget makes.
    pub(super) fn hold_events<S: Default + 'static, P: 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        mut handler: impl EventHandler<S, P, E>,
    ) -> HandlerAt {
        self.keep(whole, move |came, run: &mut Run<'_, E>| {
            let Came::Event(event) = came else {
                unreachable!("a route of events gives events");
            };
            run.with_state(|state, ctx| handler(state, event.get::<P>(), ctx));
        })
    }

    fn keep<E, F>(&mut self, whole: WidgetId, handler: F) -> HandlerAt
    where
        E: 'static,
        F: HeldHandler<E>,
    {
        let (store, handlers) = self.handlers.store_of::<Handlers<E, F>>(
            || {
                Box::new(Handlers::<E, F> {
                    list: Vec::new(),
                    events: Vec::new(),
                })
            },
            |store| store,
        );
        let idx = u32::try_from(handlers.list.len()).expect("fewer handlers than nodes");
        handlers.list.push(handler);
        HandlerAt {
            slot: Slot { store, idx },
            whole,
        }
    }

    pub(super) fn get(&self, idx: usize) -> Option<Route> {
        self.list.get(idx).copied()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Route> + '_ {
        self.list.iter().copied()
    }

    /// Run the handler `at`; its events stay in the store until the next run of its type. Returns
    /// how many it made.
    pub(super) fn handle_input(
        &mut self,
        at: HandlerAt,
        input: WidgetInput<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        self.handlers
            .get_mut(at.slot.store)
            .run(at, Came::Input(input), window, commands)
    }

    /// Run the handler `at` over the `idx`th event the last run of `from` made. Returns how many
    /// events it made in turn.
    pub(super) fn handle_event(
        &mut self,
        at: HandlerAt,
        (from, idx): (HandlerAt, usize),
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        // A widget whose editor records under its own id would take its own events.
        if at.slot.store == from.slot.store {
            debug_assert_eq!(
                at.whole, from.whole,
                "one closure hands events on from widget to widget, which loses them"
            );
            return 0;
        }
        let [handler, part] = self.handlers.get_two(at.slot.store, from.slot.store);
        handler.run(at, Came::Event(part.event(idx)), window, commands)
    }

    /// The `idx`th event the last run of a handler of the type of `at` made.
    pub(super) fn event(&self, at: HandlerAt, idx: usize) -> ErasedEvent<'_> {
        self.handlers.get(at.slot.store).event(idx)
    }
}

/// What came to a handler.
#[derive(Clone, Copy)]
enum Came<'a> {
    Input(WidgetInput<'a>),
    Event(ErasedEvent<'a>),
}

/// What a handler runs with.
struct Run<'a, E> {
    whole: WidgetId,
    window: &'a mut Window,
    commands: &'a mut UiCommands,
    events: &'a mut Vec<E>,
}

impl<E> Run<'_, E> {
    /// Lend `body` the state of the whole.
    fn with_state<S: Default + 'static>(
        &mut self,
        body: impl FnOnce(&mut S, &mut HandlerCtx<'_, E>),
    ) {
        let Self {
            whole,
            window,
            commands,
            events,
        } = self;
        window.lend_state(*whole, |window, state| {
            let ctx = &mut HandlerCtx {
                window,
                commands,
                events,
            };
            body(state, ctx);
        });
    }
}

/// A handler as [`Routes`] holds it, its state's type and its event's behind the closure.
trait HeldHandler<E>: FnMut(Came<'_>, &mut Run<'_, E>) + 'static {}

impl<E, F> HeldHandler<E> for F where F: FnMut(Came<'_>, &mut Run<'_, E>) + 'static {}

/// The handlers of one type a record made, with the type erased.
trait Handling: Any {
    fn clear(&mut self);
    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize;
    fn event(&self, idx: usize) -> ErasedEvent<'_>;
}

struct Handlers<E, F> {
    list: Vec<F>,
    /// What the last run made.
    events: Vec<E>,
}

impl<E: 'static, F: HeldHandler<E>> Handling for Handlers<E, F> {
    fn clear(&mut self) {
        self.list.clear();
        self.events.clear();
    }

    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        self.events.clear();
        let run = &mut Run {
            whole: at.whole,
            window,
            commands,
            events: &mut self.events,
        };
        self.list[at.slot.idx as usize](came, run);
        self.events.len()
    }

    fn event(&self, idx: usize) -> ErasedEvent<'_> {
        ErasedEvent(&self.events[idx])
    }
}

#[cfg(test)]
mod test_internals {
    use crate::ui::routes::Routes;

    impl Routes {
        pub(crate) const fn handler_types(&self) -> usize {
            self.handlers.len()
        }
    }
}
