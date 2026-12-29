//! [`HandlerStore`]: the handlers of a record's widgets, their types erased.

use std::any::Any;
use std::fmt;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::commands::UiCommands;
use crate::ui::routing::came::Came;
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
    batch: Box<dyn Batch>,
}

impl Made {
    pub(super) fn event(&self, idx: usize) -> Option<&dyn Any> {
        self.batch.event(idx)
    }
}

/// A `Vec` of events, with their type erased.
trait Batch: Any {
    fn event(&self, idx: usize) -> Option<&dyn Any>;
}

impl<E: 'static> Batch for Vec<E> {
    fn event(&self, idx: usize) -> Option<&dyn Any> {
        let event = self.get(idx)?;
        Some(event)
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
    ) -> Box<dyn Batch>;
    /// Take back what [`Self::run`] gave, for a later run to fill.
    fn put_back(&mut self, batch: Box<dyn Batch>);
}

/// Handlers `F` of one type, a [`Handler`] or an [`EventHandler`], each with what its widget was
/// shown with.
struct Handlers<P, S, F, E> {
    list: Vec<(P, F)>,
    /// The `Vec<E>`s no run fills now, emptied: as many as runs of this type ever stood in one
    /// another.
    spare: Vec<Box<dyn Batch>>,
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
    }

    fn run(
        &mut self,
        at: HandlerAt,
        came: Came<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> Box<dyn Batch> {
        let Self { list, spare, call } = self;
        let mut batch = match spare.pop() {
            Some(batch) => batch,
            None => Box::new(Vec::<E>::new()),
        };
        let events = events_of(batch.as_mut());
        let (props, handler) = &mut list[at.slot.idx as usize];
        window.lend_state(at.whole, |window, state| {
            let ctx = &mut HandlerCtx {
                window,
                commands,
                events,
            };
            call(*handler, props, state, came, ctx);
        });
        batch
    }

    fn put_back(&mut self, mut batch: Box<dyn Batch>) {
        events_of::<E>(batch.as_mut()).clear();
        self.spare.push(batch);
    }
}

fn events_of<E: 'static>(batch: &mut dyn Batch) -> &mut Vec<E> {
    let batch: &mut dyn Any = batch;
    batch
        .downcast_mut()
        .expect("a store fills batches of its own type")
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
                    spare: Vec::new(),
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
