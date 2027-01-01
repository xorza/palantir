//! [`HandlerStore`]: the handlers of a record's widgets, their types erased.

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;

use crate::common::type_slots::{self, Slot, TypeSlots};
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::commands::UiCommands;
use crate::ui::routing::came::Came;
use crate::ui::routing::erased_event::{ErasedEvent, EventBatch};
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

/// The events of one run, out of their store while they are handed on, so that a handler of the same
/// type can run meanwhile, as a whole in a whole of its own kind does.
pub(super) struct Made {
    store: u32,
    batch: EventBatch,
}

impl Made {
    pub(super) fn event(&self, idx: usize) -> Option<ErasedEvent<'_>> {
        self.batch.get(idx)
    }
}

/// The handlers of one type, with the type erased.
trait Handling: Any {
    fn clear(&mut self);
    /// Run the handler `at` over `came`. Returns the events it made.
    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> EventBatch;
    /// Take back what [`Self::run`] gave, for a later run to fill.
    fn put_back(&mut self, batch: EventBatch);
}

type_slots::upcasts!(dyn Handling);

/// Handlers of one type, each with what its widget was shown with. `H` reads the input or the event
/// off the [`Came`] and runs the widget's handler over it.
struct Handlers<P, S, E, H> {
    list: Vec<(P, H)>,
    /// The batches no run fills now, emptied: as many as runs of this type ever stood in one
    /// another.
    spare: Vec<EventBatch>,
    runs: PhantomData<fn(S) -> E>,
}

impl<P, S, E, H> Default for Handlers<P, S, E, H> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            spare: Vec::new(),
            runs: PhantomData,
        }
    }
}

impl<P, S, E, H> Handling for Handlers<P, S, E, H>
where
    P: 'static,
    S: Default + 'static,
    E: 'static,
    H: Fn(&mut P, &mut S, Came<'_>, &mut HandlerCtx<'_, E>) + 'static,
{
    fn clear(&mut self) {
        self.list.clear();
    }

    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> EventBatch {
        let mut batch = self.spare.pop().unwrap_or_else(EventBatch::new::<E>);
        let (props, handler) = &mut self.list[at.slot.idx as usize];
        window.lend_state(at.whole, |window, state| {
            let ctx = &mut HandlerCtx {
                window,
                commands,
                events: batch.events(),
            };
            handler(props, state, came, ctx);
        });
        batch
    }

    fn put_back(&mut self, mut batch: EventBatch) {
        batch.clear();
        self.spare.push(batch);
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
        self.hold(
            whole,
            props,
            move |props: &mut P, state: &mut S, came: Came<'_>, ctx: &mut HandlerCtx<'_, E>| {
                handler(props, state, came.input(), ctx);
            },
        )
    }

    /// [`Self::hold_input`] for a route of the events `V` another widget makes.
    pub(crate) fn hold_events<P: 'static, S: Default + 'static, V: 'static, E: 'static>(
        &mut self,
        whole: WidgetId,
        props: P,
        handler: EventHandler<P, S, V, E>,
    ) -> HandlerAt {
        self.hold(
            whole,
            props,
            move |props: &mut P, state: &mut S, came: Came<'_>, ctx: &mut HandlerCtx<'_, E>| {
                handler(props, state, came.event(), ctx);
            },
        )
    }

    fn hold<P, S, E, H>(&mut self, whole: WidgetId, props: P, handler: H) -> HandlerAt
    where
        P: 'static,
        S: Default + 'static,
        E: 'static,
        H: Fn(&mut P, &mut S, Came<'_>, &mut HandlerCtx<'_, E>) + 'static,
    {
        let (store, handlers) = self.0.store_of::<Handlers<P, S, E, H>>(|handlers| handlers);
        let idx = u32::try_from(handlers.list.len()).expect("fewer handlers than nodes");
        handlers.list.push((props, handler));
        HandlerAt {
            slot: Slot { store, idx },
            whole,
        }
    }

    /// Run the handler `at` over `came`. Returns the events it made, to [put back](Self::put_back)
    /// once they are handed on.
    pub(super) fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> Made {
        let store = at.slot.store;
        let batch = self.0.get_mut(store).run(at, came, window, commands);
        Made { store, batch }
    }

    pub(super) fn put_back(&mut self, made: Made) {
        self.0.get_mut(made.store).put_back(made.batch);
    }
}
