//! [`HandlerStore`]: the handlers of a record's widgets, their types erased.

use std::any::Any;
use std::fmt;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::commands::UiCommands;
use crate::ui::routing::came::{Came, Given};
use crate::ui::routing::handler::{EventHandler, Handler, HandlerCtx};
use crate::ui::window::Window;

/// The handlers a record made. Those of one type share one `Vec`, so a warm frame allocates none.
#[derive(Default)]
pub(crate) struct HandlerStore(TypeSlots<dyn Handling>);

/// A handler of input or of events, and the widget whose state and events it has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HandlerAt {
    slot: Slot,
    pub(super) whole: WidgetId,
}

/// An event the last run of a store's handlers made.
#[derive(Clone, Copy, Debug)]
pub(super) struct EventAt {
    store: u32,
    idx: u32,
}

/// The handlers of one type, with the type erased.
trait Handling: Any {
    fn clear(&mut self);
    /// Run the handler `at` over `came`; its events stay until the next run. Returns how many it
    /// made.
    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> u32;
    fn event(&self, idx: u32) -> &dyn Any;
}

/// Handlers `F` of one type, a [`Handler`] or an [`EventHandler`], each with what its widget was
/// shown with.
struct Handlers<P, S, F, E> {
    list: Vec<(P, F)>,
    /// What the last run made.
    events: Vec<E>,
    /// Hands a handler its argument, the input or the event: `F` alone decides which.
    call: fn(F, &mut P, &mut S, Came<'_>, &mut HandlerCtx<'_, E>),
}

impl<P, S, F, E> Handling for Handlers<P, S, F, E>
where
    P: 'static,
    S: Default + 'static,
    F: Copy + 'static,
    E: 'static,
{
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
    ) -> u32 {
        let Self { list, events, call } = self;
        events.clear();
        let (props, handler) = &mut list[at.slot.idx as usize];
        window.lend_state(at.whole, |window, state| {
            let ctx = &mut HandlerCtx {
                window,
                commands,
                events,
            };
            call(*handler, props, state, came, ctx);
        });
        u32::try_from(self.events.len()).expect("fewer events than a list holds")
    }

    fn event(&self, idx: u32) -> &dyn Any {
        &self.events[idx as usize]
    }
}

impl fmt::Debug for HandlerStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HandlerStore")
            .field("types", &self.0.len())
            .finish()
    }
}

impl HandlerStore {
    pub(super) fn clear(&mut self) {
        for store in self.0.iter_mut() {
            store.clear();
        }
    }

    /// Hold `handler` for the route of input that runs it, with what the widget was shown with and
    /// the state and the events of the widget `whole`.
    pub(crate) fn hold_input<P: 'static, S: Default + 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        props: P,
        handler: Handler<P, S, E>,
    ) -> HandlerAt {
        self.hold(whole, props, handler, |handler, props, state, came, ctx| {
            handler(props, state, came.input(), ctx);
        })
    }

    /// [`Self::hold_input`] for a route of the events `V` another widget makes.
    pub(crate) fn hold_events<P: 'static, S: Default + 'static, V: 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        props: P,
        handler: EventHandler<P, S, V, E>,
    ) -> HandlerAt {
        self.hold(whole, props, handler, |handler, props, state, came, ctx| {
            handler(props, state, came.event(), ctx);
        })
    }

    fn hold<P: 'static, S: Default + 'static, F: Copy + 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        props: P,
        handler: F,
        call: fn(F, &mut P, &mut S, Came<'_>, &mut HandlerCtx<'_, E>),
    ) -> HandlerAt {
        let (store, handlers) = self.0.store_of::<Handlers<P, S, F, E>>(
            || {
                Box::new(Handlers {
                    list: Vec::new(),
                    events: Vec::new(),
                    call,
                })
            },
            |store| store,
        );
        let idx = u32::try_from(handlers.list.len()).expect("fewer handlers than nodes");
        handlers.list.push((props, handler));
        HandlerAt {
            slot: Slot { store, idx },
            whole,
        }
    }

    /// Run the handler `at`. Returns the events it made, there until the next run of its type.
    pub(super) fn run(
        &mut self,
        at: HandlerAt,
        given: Given<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> impl Iterator<Item = EventAt> + use<> {
        let store = at.slot.store;
        let (handlers, came) = match given {
            Given::Input(input) => (self.0.get_mut(store), Came::Input(input)),
            Given::Bare => (self.0.get_mut(store), Came::Bare),
            Given::Event(from) => {
                // Its run clears the events it reads. One that only gives them on is a
                // [`Taker::Whole`](crate::ui::routing::route::Taker::Whole).
                assert_ne!(
                    store, from.store,
                    "a handler of events makes another type of them than it takes"
                );
                let [handlers, makers] = self.0.get_two(store, from.store);
                (handlers, Came::Event(makers.event(from.idx)))
            }
        };
        let made = handlers.run(at, came, window, commands);
        (0..made).map(move |idx| EventAt { store, idx })
    }

    /// What `given` is, to read.
    pub(super) fn came<'a>(&'a self, given: Given<'a>) -> Came<'a> {
        match given {
            Given::Input(input) => Came::Input(input),
            Given::Bare => Came::Bare,
            Given::Event(at) => Came::Event(self.0.get(at.store).event(at.idx)),
        }
    }
}
