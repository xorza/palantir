//! [`ErasedEvent`]: an event a widget made, whose type an app picks.

#![expect(
    clippy::disallowed_methods,
    reason = "an app picks the types of its widgets' events"
)]

use std::any::{Any, TypeId};

const WRONG_EVENT: &str = "a route hands over the type it waits for";
const WRONG_BATCH: &str = "a batch is filled with the type it was made for";

/// The type of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EventType(TypeId);

/// An event a widget made, with its type erased.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ErasedEvent<'a>(&'a dyn Any);

/// The events of one run of a handler, with their type erased.
pub(super) struct EventBatch(Box<dyn Events>);

trait Events: Any {
    fn event(&self, idx: usize) -> Option<ErasedEvent<'_>>;
    fn clear(&mut self);
}

impl<E: 'static> Events for Vec<E> {
    fn event(&self, idx: usize) -> Option<ErasedEvent<'_>> {
        let event = self.get(idx)?;
        Some(ErasedEvent(event))
    }

    fn clear(&mut self) {
        Self::clear(self);
    }
}

impl EventType {
    pub(super) const fn of<E: 'static>() -> Self {
        Self(TypeId::of::<E>())
    }
}

impl<'a> ErasedEvent<'a> {
    pub(super) fn event_type(self) -> EventType {
        EventType(self.0.type_id())
    }

    /// # Panics
    ///
    /// For an event of another type than `E`.
    pub(super) fn get<E: 'static>(self) -> &'a E {
        self.0.downcast_ref().expect(WRONG_EVENT)
    }
}

impl EventBatch {
    pub(super) fn new<E: 'static>() -> Self {
        Self(Box::new(Vec::<E>::new()))
    }

    /// The events, to fill.
    ///
    /// # Panics
    ///
    /// For another `E` than the batch was made for.
    pub(super) fn events<E: 'static>(&mut self) -> &mut Vec<E> {
        let events: &mut dyn Any = &mut *self.0;
        events.downcast_mut().expect(WRONG_BATCH)
    }

    pub(super) fn get(&self, idx: usize) -> Option<ErasedEvent<'_>> {
        self.0.event(idx)
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internals::panic_probe;

    /// A batch gives its events in order, each of the type it was made for and of no other, and
    /// takes that type alone, also once it is cleared for the next run.
    #[test]
    fn an_event_is_read_as_the_type_it_was_made_as() {
        let mut batch = EventBatch::new::<u32>();
        assert!(batch.get(0).is_none());
        batch.events::<u32>().extend([7, 8]);

        let [first, second] = [0, 1].map(|idx| batch.get(idx).unwrap());
        assert_eq!((first.get::<u32>(), second.get::<u32>()), (&7, &8));
        assert!(batch.get(2).is_none());
        assert_eq!(first.event_type(), EventType::of::<u32>());
        assert_ne!(first.event_type(), EventType::of::<i32>());
        panic_probe::assert_panics_with(WRONG_EVENT, || first.get::<i32>());

        batch.clear();
        assert!(batch.get(0).is_none());
        panic_probe::assert_panics_with(WRONG_BATCH, || batch.events::<i32>().len());
        batch.events::<u32>().push(9);
        assert_eq!(batch.get(0).unwrap().get::<u32>(), &9);
    }
}
