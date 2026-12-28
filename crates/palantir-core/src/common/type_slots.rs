//! [`TypeSlots`]: boxed stores in the order their types first came, each found by its type once and
//! by a plain index from then on.

use std::any::{Any, TypeId};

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

impl<S: ?Sized> TypeSlots<S> {
    /// The store `T` and its index; `make` builds it the first time. `as_any` is the coercion
    /// `|store| store`, which stable Rust has no bound for.
    pub(crate) fn store_of<T: Any>(
        &mut self,
        make: impl FnOnce() -> Box<S>,
        as_any: fn(&mut S) -> &mut dyn Any,
    ) -> (u32, &mut T) {
        let next = u32::try_from(self.stores.len()).expect("fewer stores than types");
        let stores = &mut self.stores;
        let idx = *self.by_type.entry(TypeId::of::<T>()).or_insert_with(|| {
            stores.push(make());
            next
        });
        let store = as_any(&mut stores[idx as usize])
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

    /// Two stores at once.
    ///
    /// # Panics
    ///
    /// Where they are one.
    pub(crate) fn get_two(&mut self, a: u32, b: u32) -> [&mut S; 2] {
        self.stores
            .get_disjoint_mut([a as usize, b as usize])
            .expect("two stores of different types")
            .map(Box::as_mut)
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut S> {
        self.stores.iter_mut().map(Box::as_mut)
    }

    pub(crate) const fn len(&self) -> usize {
        self.stores.len()
    }
}
