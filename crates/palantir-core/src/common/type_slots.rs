//! [`TypeSlots`]: one store for each type, its type erased.

#![expect(
    clippy::disallowed_methods,
    reason = "the one container of stores by type"
)]

use std::any::{Any, TypeId};
use std::fmt;

use rustc_hash::FxHashMap;

const WRONG_STORE: &str = "the store is of the type it is found by";

/// What [`TypeSlots`] asks of the `dyn` its stores stand behind: the way back to their type, by
/// [`upcasts!`]. Refused: a supertrait with a blanket impl, a virtual call more at each lookup, which
/// a store's `Box` has too and answers with its own type; a closure for it from each caller, which
/// puts the cast at every call.
pub(crate) trait AsAny {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// Implement [`AsAny`] for a `dyn` of a trait that has `Any` above it. A macro, as Rust upcasts a
/// trait it can see and has no bound for one a generic is over.
macro_rules! upcasts {
    ($erased:ty) => {
        impl $crate::common::type_slots::AsAny for $erased {
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
        }
    };
}

pub(crate) use upcasts;

upcasts!(dyn Any);

/// One boxed store for each type a frame hands in, in the order the types first came, never dropped,
/// so a warm frame allocates none. Bounded by the types the program has.
pub(crate) struct TypeSlots<S: ?Sized> {
    by_type: FxHashMap<TypeId, u32>,
    stores: Vec<Box<S>>,
}

/// Where a store of [`TypeSlots`] keeps one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) store: u32,
    pub(crate) idx: u32,
}

impl<S: ?Sized> Default for TypeSlots<S> {
    fn default() -> Self {
        Self {
            by_type: FxHashMap::default(),
            stores: Vec::new(),
        }
    }
}

// Manual: a store is any type; the count of them is the shape worth reporting.
impl<S: ?Sized> fmt::Debug for TypeSlots<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypeSlots")
            .field("types", &self.stores.len())
            .finish_non_exhaustive()
    }
}

impl<S: ?Sized + AsAny> TypeSlots<S> {
    /// The store `T` and its index, a default one the first time. `erase` is the coercion
    /// `|store| store`.
    pub(crate) fn store_of<T: Default + 'static>(
        &mut self,
        erase: fn(Box<T>) -> Box<S>,
    ) -> (u32, &mut T) {
        // Read first: an entry makes room for the type before it knows that it is there.
        let store = if let Some(&store) = self.by_type.get(&TypeId::of::<T>()) {
            store
        } else {
            let store = u32::try_from(self.stores.len()).expect("fewer stores than types");
            self.stores.push(erase(Box::default()));
            self.by_type.insert(TypeId::of::<T>(), store);
            store
        };
        (store, self.at_mut(store))
    }

    /// The store `T`, `None` before the first [`Self::store_of`] it.
    pub(crate) fn find<T: 'static>(&self) -> Option<&T> {
        let &store = self.by_type.get(&TypeId::of::<T>())?;
        let store = self.get(store).as_any().downcast_ref();
        Some(store.expect(WRONG_STORE))
    }

    /// [`Self::find`] to change.
    pub(crate) fn find_mut<T: 'static>(&mut self) -> Option<&mut T> {
        let &store = self.by_type.get(&TypeId::of::<T>())?;
        Some(self.at_mut(store))
    }

    /// The store at the index [`Self::store_of`] gave for `T`.
    pub(crate) fn at_mut<T: 'static>(&mut self, store: u32) -> &mut T {
        let store = self.get_mut(store).as_any_mut().downcast_mut();
        store.expect(WRONG_STORE)
    }

    pub(crate) fn get(&self, store: u32) -> &S {
        &self.stores[store as usize]
    }

    pub(crate) fn get_mut(&mut self, store: u32) -> &mut S {
        &mut self.stores[store as usize]
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &S> {
        self.stores.iter().map(Box::as_ref)
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut S> {
        self.stores.iter_mut().map(Box::as_mut)
    }

    pub(crate) const fn len(&self) -> usize {
        self.stores.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internals::panic_probe;

    /// A type has one store, made on its first use and found with what it holds from then on, by its
    /// type and by its index, and two types never share one.
    #[test]
    fn each_type_has_one_store_from_its_first_use() {
        let mut slots = TypeSlots::<dyn Any>::default();
        assert_eq!(slots.find::<Vec<u8>>(), None);
        assert_eq!(slots.find_mut::<Vec<u8>>(), None);
        assert_eq!(slots.len(), 0, "a search makes no store");

        let (bytes, list) = slots.store_of::<Vec<u8>>(|list| list);
        assert_eq!((bytes, &*list), (0, &vec![]));
        list.push(1);
        let (words, list) = slots.store_of::<Vec<u16>>(|list| list);
        assert_eq!((words, &*list), (1, &vec![]));
        list.push(2);

        assert_eq!(slots.store_of::<Vec<u8>>(|list| list), (0, &mut vec![1]));
        slots.find_mut::<Vec<u8>>().unwrap().push(3);
        slots.at_mut::<Vec<u16>>(words).push(4);
        assert_eq!(slots.find::<Vec<u8>>(), Some(&vec![1, 3]));
        assert_eq!(slots.find::<Vec<u16>>(), Some(&vec![2, 4]));
        assert_eq!(slots.find::<Vec<u32>>(), None);
        assert_eq!(slots.len(), 2);

        panic_probe::assert_panics_with(WRONG_STORE, || slots.at_mut::<Vec<u8>>(words).len());
    }
}
