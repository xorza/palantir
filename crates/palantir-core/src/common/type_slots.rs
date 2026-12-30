//! [`TypeSlots`]: boxed stores in the order their types first came, each found by its type once and
//! by a plain index from then on.

use std::any::{Any, TypeId};
use std::fmt;

use rustc_hash::FxHashMap;

/// One boxed store for each type a frame hands in, never dropped, so a warm frame allocates none.
/// Bounded by the types the program has. Beside [`TypedStores`], whose reader knows the type it
/// asks for: a reader here has the [`Slot`] alone.
///
/// [`TypedStores`]: crate::common::typed_stores::TypedStores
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

impl<S: ?Sized> TypeSlots<S> {
    /// The store `T` and its index; `make` builds it the first time. `as_any` is the coercion
    /// `|store| store`, which stable Rust has no bound for.
    pub(crate) fn store_of<T: Any>(
        &mut self,
        make: impl FnOnce() -> Box<S>,
        as_any: fn(&mut S) -> &mut dyn Any,
    ) -> (u32, &mut T) {
        // Read first: an entry makes room for the type before it knows that it is there.
        let idx = if let Some(&idx) = self.by_type.get(&TypeId::of::<T>()) {
            idx
        } else {
            let idx = u32::try_from(self.stores.len()).expect("fewer stores than types");
            self.stores.push(make());
            self.by_type.insert(TypeId::of::<T>(), idx);
            idx
        };
        let store = as_any(&mut self.stores[idx as usize])
            .downcast_mut()
            .expect("the store is of the type it is found by");
        (idx, store)
    }

    pub(crate) fn get(&self, store: u32) -> &S {
        &self.stores[store as usize]
    }

    pub(crate) fn get_mut(&mut self, store: u32) -> &mut S {
        &mut self.stores[store as usize]
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut S> {
        self.stores.iter_mut().map(Box::as_mut)
    }

    pub(crate) const fn len(&self) -> usize {
        self.stores.len()
    }
}
