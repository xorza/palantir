//! [`PageStates`]: what each page keeps.

use std::any::{Any, TypeId};
use std::collections::HashMap;

/// One state for each type a page asks for, which starts from its default: a page's state is its
/// own, so no table lists them.
#[derive(Debug, Default)]
pub(crate) struct PageStates(HashMap<TypeId, Box<dyn Any>>);

impl PageStates {
    /// Have a state of type `S`, as a page asks ahead of its records, which only read.
    pub(crate) fn open<S: Default + 'static>(&mut self) {
        self.state::<S>();
    }

    /// The state a page [opened](Self::open).
    ///
    /// # Panics
    ///
    /// When no page did.
    pub(crate) fn get<S: 'static>(&self) -> &S {
        self.0
            .get(&TypeId::of::<S>())
            .expect("the page opens its state ahead of its records")
            .downcast_ref()
            .expect("kept under its own type")
    }

    pub(crate) fn state<S: Default + 'static>(&mut self) -> &mut S {
        self.0
            .entry(TypeId::of::<S>())
            .or_insert_with(|| Box::new(S::default()))
            .downcast_mut()
            .expect("kept under its own type")
    }

    /// The state out of the table, until [`Self::take_back`].
    pub(crate) fn lend<S: Default + 'static>(&mut self) -> Box<S> {
        self.0
            .remove(&TypeId::of::<S>())
            .map_or_else(Box::default, |state| {
                state.downcast().expect("kept under its own type")
            })
    }

    pub(crate) fn take_back<S: 'static>(&mut self, state: Box<S>) {
        self.0.insert(TypeId::of::<S>(), state);
    }
}
