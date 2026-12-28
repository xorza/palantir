//! [`KeyedSlab`]: values found by a key of the caller's, each in a slot another owner can name.

use crate::common::generational_slab::{GenerationalSlab, SlabKey};
use rustc_hash::FxHashMap;
use std::hash::Hash;

/// A [`GenerationalSlab`] and the map that names its values: a tenant of the atlas pool looks a
/// value up by its key, one hash and one index, and the pool names it by its slot, which the item
/// it holds carries as its tag. The map and the slab agree always, as nothing outside writes
/// either.
///
/// Its bound is its caller's, as [`GenerationalSlab`]'s is.
#[derive(Debug)]
pub struct KeyedSlab<K, V> {
    keys: FxHashMap<K, SlabKey>,
    entries: GenerationalSlab<Keyed<K, V>>,
}

#[derive(Debug)]
struct Keyed<K, V> {
    key: K,
    value: V,
}

const NAMES_A_VALUE: &str = "a key names a value of the slab";

impl<K, V> Default for KeyedSlab<K, V> {
    fn default() -> Self {
        Self {
            keys: FxHashMap::default(),
            entries: GenerationalSlab::new(),
        }
    }
}

#[doc(hidden)]
impl<K: Copy + Eq + Hash, V> KeyedSlab<K, V> {
    #[expect(
        clippy::len_without_is_empty,
        reason = "no caller asks whether it is empty"
    )]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        let &at = self.keys.get(key)?;
        Some(&self.entries.get(at).expect(NAMES_A_VALUE).value)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let &at = self.keys.get(key)?;
        Some(&mut self.entries.get_mut(at).expect(NAMES_A_VALUE).value)
    }

    /// File `value` under `key`.
    ///
    /// # Panics
    ///
    /// When `key` names a value already.
    pub fn insert(&mut self, key: K, value: V) -> &mut V {
        let at = self.entries.insert(Keyed { key, value });
        self.name(key, at)
    }

    /// [`Self::insert`] of the value `make` builds from the slot it is to have; nothing is filed
    /// where `make` fails.
    pub fn try_insert_with<E>(
        &mut self,
        key: K,
        make: impl FnOnce(u32) -> Result<V, E>,
    ) -> Result<&mut V, E> {
        let at = self.entries.try_insert_with_key(|at| {
            let value = make(at.idx)?;
            Ok(Keyed { key, value })
        })?;
        Ok(self.name(key, at))
    }

    fn name(&mut self, key: K, at: SlabKey) -> &mut V {
        let prev = self.keys.insert(key, at);
        assert!(prev.is_none(), "a value is filed under a key in use");
        &mut self.entries.get_mut(at).expect(NAMES_A_VALUE).value
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let at = self.keys.remove(key)?;
        Some(self.entries.remove(at).expect(NAMES_A_VALUE).value)
    }

    /// Remove the value in `slot`, and hand back its key, where `is_gone` says it is the one meant:
    /// a slot named earlier may be vacant by now, or hold another value.
    pub fn remove_slot_if(&mut self, slot: u32, is_gone: impl FnOnce(&V) -> bool) -> Option<K> {
        let entry = self.entries.at(slot as usize)?;
        if !is_gone(&entry.value) {
            return None;
        }
        let key = entry.key;
        self.remove(&key).expect(NAMES_A_VALUE);
        Some(key)
    }

    /// Keep the values `keep` answers true for.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        let Self { keys, entries } = self;
        keys.retain(|key, &mut at| {
            let kept = keep(key, &mut entries.get_mut(at).expect(NAMES_A_VALUE).value);
            if !kept {
                entries.remove(at);
            }
            kept
        });
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::common::keyed_slab::KeyedSlab;
    use std::hash::Hash;

    impl<K: Copy + Eq + Hash, V> KeyedSlab<K, V> {
        pub fn contains(&self, key: &K) -> bool {
            self.keys.contains_key(key)
        }

        pub fn values(&self) -> impl Iterator<Item = &V> {
            self.entries.values().map(|entry| &entry.value)
        }
    }
}

#[cfg(test)]
mod tests;
