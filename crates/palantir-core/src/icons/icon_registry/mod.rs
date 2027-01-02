//! The table of loaded icon sets, and the generational ids that stop a released slot from
//! aliasing the next set loaded into it.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::common::id_counter::IdCounter;
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::primitives::identity::icon_set_id::IconSetId;

/// RAII core of an [`IconSet`]: its [`Drop`] is the whole unload path. When the last clone goes
/// the id is queued, and the next [`IconRegistry::drain_released`] frees the slot and tells the
/// backend to forget it.
pub(crate) struct IconSetToken {
    id: IconSetId,
    table: Rc<IconTable>,
    shared: Rc<RefCell<Inner>>,
}

impl fmt::Debug for IconSetToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IconSetToken")
            .field("id", &self.id)
            .field("icons", &self.table.icons().len())
            .finish_non_exhaustive()
    }
}

impl IconSetToken {
    pub(crate) const fn id(&self) -> IconSetId {
        self.id
    }

    pub(crate) fn table(&self) -> &IconTable {
        &self.table
    }
}

impl Drop for IconSetToken {
    fn drop(&mut self) {
        let mut inner = self.shared.borrow_mut();
        inner.released.push(self.id);
    }
}

/// One row of the table; `table` is `None` from the drain that freed it until the next load.
#[derive(Debug)]
struct Slot {
    generation: u16,
    table: Option<Rc<IconTable>>,
}

#[derive(Debug, Default)]
struct Inner {
    slots: Vec<Slot>,
    free: Vec<u16>,
    released: Vec<IconSetId>,
    /// Moved by every drain that frees a set; see [`IconRegistry::epoch`].
    epoch: u32,
}

/// The icon sets a host has loaded, shared between the `Ui` and the backend that rasterizes from
/// them. Single-threaded `Rc<RefCell<…>>`; cheap to clone.
///
/// The counterpart of [`ImageRegistry`](crate::image_registry::ImageRegistry): **the caller's
/// handle keeps the resource alive.** [`Self::register`] returns an [`IconSet`]; dropping the last
/// clone queues the id and [`Self::drain_released`] frees the slot. There is no `unload`.
///
/// Unlike a never-reused `TextureId`, an `IconSetId` is a reusable table slot (it must fit beside
/// an icon index in a cache key), so the table owns the row and stamps a generation, which counts
/// the loads of the process: two hosts number their slots alike, and a handle of one names no set
/// of the other. A set's release is also a family of keys found only by walking each backend store,
/// so it is queued for one batched walk rather than done in `Drop`.
#[derive(Clone, Debug, Default)]
pub struct IconRegistry {
    inner: Rc<RefCell<Inner>>,
}

impl IconRegistry {
    /// Load `table` and return the [`IconSet`] that keeps it resident. Each load is a set of its
    /// own, as each [`Assets::load_image`](crate::Assets::load_image) is an image, so a caller loads once
    /// and holds the set. Refused: a scan for a set already loaded, a second owner of a slot that
    /// a caller holding the set makes needless.
    ///
    /// # Panics
    ///
    /// Panics past 65 536 sets resident at once.
    pub fn register(&self, table: IconTable) -> IconSet {
        static LOADS: IdCounter = IdCounter::new();
        let mut inner = self.inner.borrow_mut();
        let slot = if let Some(slot) = inner.free.pop() {
            slot
        } else {
            let slot = u16::try_from(inner.slots.len())
                .expect("more than 65536 icon sets resident at once");
            inner.slots.push(Slot {
                generation: 0,
                table: None,
            });
            slot
        };
        let generation = LOADS.reserve() as u16;
        let id = IconSetId::new(slot, generation);
        let table = Rc::new(table);
        inner.slots[usize::from(slot)] = Slot {
            generation,
            table: Some(Rc::clone(&table)),
        };
        IconSet::from_token(Rc::new(IconSetToken {
            id,
            table,
            shared: Rc::clone(&self.inner),
        }))
    }

    /// The set behind `id`.
    ///
    /// # Panics
    ///
    /// Panics on an id never minted or whose set was released: caller logic errors a silent skip
    /// would hide.
    pub fn get(&self, id: IconSetId) -> Rc<IconTable> {
        let inner = self.inner.borrow();
        let table = inner
            .slots
            .get(usize::from(id.slot()))
            .filter(|slot| slot.generation == id.generation())
            .and_then(|slot| slot.table.as_ref());
        Rc::clone(table.unwrap_or_else(|| {
            panic!(
                "icon set {}.{} is not loaded — an IconHandle outlived every \
                 IconSet holding its set, or crossed between hosts",
                id.slot(),
                id.generation(),
            )
        }))
    }

    /// The count of drains that freed a set, wrapping. Every window's record baseline carries it: a
    /// retained tree may draw a set freed since, which a paint-only frame would look up.
    pub fn epoch(&self) -> u32 {
        self.inner.borrow().epoch
    }

    /// Free released sets' slots, then hand `forget` all their ids at once (the backend walks each
    /// store in full). Not called when nothing was released. `forget` must not re-enter the
    /// registry, whose borrow is held.
    pub fn drain_released(&self, forget: impl FnOnce(&[IconSetId])) {
        let mut inner = self.inner.borrow_mut();
        let Inner {
            slots,
            free,
            released,
            epoch,
        } = &mut *inner;
        if released.is_empty() {
            return;
        }
        *epoch = epoch.wrapping_add(1);
        for &id in released.iter() {
            let slot = &mut slots[usize::from(id.slot())];
            debug_assert_eq!(slot.generation, id.generation(), "double release");
            slot.table = None;
            free.push(id.slot());
        }
        forget(released);
        released.clear();
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::icons::icon_registry::IconRegistry;
    use crate::primitives::identity::icon_set_id::IconSetId;

    impl IconRegistry {
        /// The id of every set an [`IconSet`](crate::IconSet) still holds, by slot.
        pub fn resident_ids(&self) -> Vec<IconSetId> {
            let inner = self.inner.borrow();
            (0u16..)
                .zip(&inner.slots)
                .filter(|(_, row)| row.table.is_some())
                .map(|(slot, row)| IconSetId::new(slot, row.generation))
                .filter(|id| !inner.released.contains(id))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests;
