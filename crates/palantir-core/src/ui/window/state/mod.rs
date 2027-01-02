//! Cross-frame widget state: dense `Vec<Option<T>>` stores indexed by `WidgetId` in a
//! [`TypeSlots`], one boxed store per distinct `T`. Allocation-free after warmup; each lend, return
//! and read looks its store up by type.
//!
//! A row is lent out by [`StateMap::lend`] and returned by [`StateMap::put`], so no `T::default()`
//! is built per lend. A row is keyed by `(WidgetId, T)`: one id holds one row of each `T`.
//!
//! When a widget stops being recorded, `Memory::sweep` reaches [`StateMap::sweep`] once per frame;
//! each store `swap_remove`s the row and patches the swapped neighbor via `owners` in O(1). A row a
//! command made ([`StateMap::change`]) for a widget the record after it does not show goes in that
//! sweep too: nothing else would drop it, and the widget would take it up whenever it showed.

use std::any::Any;

use crate::common::type_slots::{self, TypeSlots};
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap, WidgetIdSet};
use crate::scene::seen_ids::SeenIds;

/// What a read or a lend of a lent row panics with.
pub const LENT_ROW: &str =
    "this state row is lent to a `Recorder::with_state` body: read it through the body's `&mut S`";

#[derive(Debug, Default)]
pub(crate) struct StateMap {
    stores: TypeSlots<dyn StateRows>,
}

impl StateMap {
    /// Lend `id`'s value out, leaving its row empty until [`Self::put`]; `None` for a new row,
    /// which the lend makes.
    ///
    /// # Panics
    ///
    /// While the row is lent already.
    #[track_caller]
    pub(crate) fn lend<T: 'static>(&mut self, id: WidgetId) -> Option<T> {
        self.store_of().lend(id)
    }

    pub(crate) fn put<T: 'static>(&mut self, id: WidgetId, value: T) {
        self.store_of().put(id, value);
    }

    /// Store `value` as `id`'s, in its row or a new one.
    ///
    /// # Panics
    ///
    /// While the row is lent out: the lend's [`Self::put`] would overwrite `value`.
    #[track_caller]
    pub(crate) fn set<T: 'static>(&mut self, id: WidgetId, value: T) {
        self.store_of().set(id, value);
    }

    /// Change `id`'s value from outside a record, a new one from its default. The next record
    /// claims a new row, by showing `id` or by lending the row; the sweep after it drops one it did
    /// not claim.
    ///
    /// # Panics
    ///
    /// While the row is lent out.
    #[track_caller]
    pub(crate) fn change<T: Default + 'static>(
        &mut self,
        id: WidgetId,
        change: impl FnOnce(&mut T),
    ) {
        change(self.store_of::<T>().ask(id));
    }

    /// Drop `id`'s row of `T`, returning its value if it had one.
    ///
    /// # Panics
    ///
    /// While the row is lent out.
    #[track_caller]
    pub(crate) fn remove<T: 'static>(&mut self, id: WidgetId) -> Option<T> {
        self.stores.find_mut::<Store<T>>()?.remove(id)
    }

    /// # Panics
    ///
    /// While the row is lent out.
    #[track_caller]
    pub(super) fn try_get<T: 'static>(&self, id: WidgetId) -> Option<&T> {
        self.stores.find::<Store<T>>()?.try_get(id)
    }

    /// Drop the rows of the widgets the frame `ids` just closed removed, and each row asked for
    /// that its record did not claim.
    pub(super) fn sweep(&mut self, ids: &SeenIds) {
        for store in self.stores.iter_mut() {
            store.sweep(&ids.removed);
            store.drop_unclaimed(ids);
        }
    }

    fn store_of<T: 'static>(&mut self) -> &mut Store<T> {
        self.stores.store_of::<Store<T>>(|store| store).1
    }
}

/// The rows of one type of state, with the type erased.
trait StateRows: Any {
    fn sweep(&mut self, removed: &WidgetIdSet);
    fn drop_unclaimed(&mut self, ids: &SeenIds);
}

type_slots::upcasts!(dyn StateRows);

#[derive(Debug)]
struct Store<T> {
    map: WidgetIdMap<u32>,
    /// `None` while the row is lent out.
    data: Vec<Option<T>>,
    owners: Vec<WidgetId>,
    /// The rows made from outside a record since the last sweep that no lend claimed since.
    unclaimed: Vec<WidgetId>,
}

impl<T> Default for Store<T> {
    fn default() -> Self {
        Self {
            map: WidgetIdMap::default(),
            data: Vec::new(),
            owners: Vec::new(),
            unclaimed: Vec::new(),
        }
    }
}

impl<T> Store<T> {
    /// The row `id` occupies, if any. The map column is `u32` to stay narrow.
    fn idx_of(&self, id: WidgetId) -> Option<usize> {
        self.map.get(&id).map(|&idx| idx as usize)
    }

    #[track_caller]
    fn try_get(&self, id: WidgetId) -> Option<&T> {
        Some(self.data[self.idx_of(id)?].as_ref().expect(LENT_ROW))
    }

    #[track_caller]
    fn lend(&mut self, id: WidgetId) -> Option<T> {
        self.claim(id);
        if let Some(idx) = self.idx_of(id) {
            return Some(self.data[idx].take().expect(LENT_ROW));
        }
        self.push(id, None);
        None
    }

    #[track_caller]
    fn ask(&mut self, id: WidgetId) -> &mut T
    where
        T: Default,
    {
        let idx = self.idx_of(id).unwrap_or_else(|| {
            self.push(id, Some(T::default()));
            self.unclaimed.push(id);
            self.data.len() - 1
        });
        self.data[idx].as_mut().expect(LENT_ROW)
    }

    fn put(&mut self, id: WidgetId, value: T) {
        match self.idx_of(id) {
            Some(idx) => self.data[idx] = Some(value),
            None => self.push(id, Some(value)),
        }
    }

    #[track_caller]
    fn set(&mut self, id: WidgetId, value: T) {
        self.claim(id);
        match self.idx_of(id) {
            Some(idx) => {
                let row = &mut self.data[idx];
                assert!(row.is_some(), "{LENT_ROW}");
                *row = Some(value);
            }
            None => self.push(id, Some(value)),
        }
    }

    #[track_caller]
    fn remove(&mut self, id: WidgetId) -> Option<T> {
        let idx = self.idx_of(id)?;
        let value = self.data[idx].take().expect(LENT_ROW);
        self.drop_row(id);
        Some(value)
    }

    /// Keep `id`'s row past the sweep, one made later under the same id too.
    fn claim(&mut self, id: WidgetId) {
        self.unclaimed.retain(|&asked| asked != id);
    }

    /// Drop `id`'s row, if it has one: `swap_remove` it, then patch the swapped neighbor's index.
    fn drop_row(&mut self, id: WidgetId) {
        let Some(idx) = self.map.remove(&id) else {
            return;
        };
        let idx = idx as usize;
        let last = self.data.len() - 1;
        self.data.swap_remove(idx);
        self.owners.swap_remove(idx);
        if idx != last {
            let moved = self.owners[idx];
            self.map.insert(moved, idx as u32);
        }
    }

    fn push(&mut self, id: WidgetId, value: Option<T>) {
        let idx = self.data.len();
        debug_assert!(idx < u32::MAX as usize, "StateMap store overflow");
        self.data.push(value);
        self.owners.push(id);
        self.map.insert(id, idx as u32);
    }
}

impl<T: 'static> StateRows for Store<T> {
    /// Drop the row of each removed widget; a lent row is dropped as it is, as a sweep runs when
    /// no body holds one. Walks the rows where they are the fewer, so the many small stores cost
    /// nothing in the frame a large page closes.
    fn sweep(&mut self, removed: &WidgetIdSet) {
        if self.owners.len() < removed.len() {
            // From the end, as the last row, looked at already, moves into a dropped one's place.
            for idx in (0..self.owners.len()).rev() {
                let id = self.owners[idx];
                if removed.contains(&id) {
                    self.drop_row(id);
                }
            }
            return;
        }
        #[expect(
            clippy::iter_over_hash_type,
            reason = "a fixed hasher, so the rows end in the same slots from run to run"
        )]
        for &id in removed {
            self.drop_row(id);
        }
    }

    fn drop_unclaimed(&mut self, ids: &SeenIds) {
        while let Some(id) = self.unclaimed.pop() {
            if !ids.was_shown(id) {
                self.drop_row(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
