//! The table of loaded icon sets.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use crate::common::content_epoch::ContentEpoch;
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::primitives::identity::icon_set_id::IconSetId;

/// RAII core of an [`IconSet`]: its [`Drop`] is the whole unload path. When the last clone goes
/// the id is queued, and the next [`IconRegistry::drain_released`] frees the table and tells the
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

#[derive(Debug, Default)]
struct Inner {
    /// Each set until the drain after its release, by rising id, as loads are numbered.
    tables: Vec<(IconSetId, Rc<IconTable>)>,
    released: Vec<IconSetId>,
}

/// The icon sets a host has loaded, shared between the `Ui` and the backend that rasterizes from
/// them. Single-threaded `Rc<RefCell<…>>`; cheap to clone.
///
/// The counterpart of [`ImageRegistry`](crate::image_registry::ImageRegistry): **the caller's
/// handle keeps the resource alive.** [`Self::register`] returns an [`IconSet`]; dropping the last
/// clone queues the id and [`Self::drain_released`] frees the table. There is no `unload`.
///
/// A set's release is a family of keys found only by walking each backend store, so it is queued for
/// one batched walk rather than done in `Drop`. The release counts at that walk, which runs inside a
/// submit, after the window closed its frame, so it makes no other window draw.
#[derive(Clone, Debug, Default)]
pub struct IconRegistry {
    inner: Rc<RefCell<Inner>>,
    /// Moved by every drain that frees a set, as a retained tree may draw one freed since, which a
    /// paint-only frame would look up.
    epoch: ContentEpoch,
}

impl IconRegistry {
    /// A registry whose drains move `epoch`, its host's.
    pub(crate) fn new(epoch: ContentEpoch) -> Self {
        Self {
            inner: Rc::default(),
            epoch,
        }
    }

    /// Load `table` and return the [`IconSet`] that keeps it resident. Each load is a set of its
    /// own, as each [`Assets::load_image`](crate::Assets::load_image) is an image, so a caller loads once
    /// and holds the set. Refused: a scan for a set already loaded, a second owner of a table that
    /// a caller holding the set makes needless.
    pub fn register(&self, table: IconTable) -> IconSet {
        let id = IconSetId::reserve();
        let table = Rc::new(table);
        self.inner.borrow_mut().tables.push((id, Rc::clone(&table)));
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
        let Ok(at) = inner.tables.binary_search_by_key(&id, |(id, _)| *id) else {
            panic!(
                "icon set {} is not loaded — an IconHandle outlived every \
                 IconSet holding its set, or crossed between hosts",
                id.number(),
            )
        };
        Rc::clone(&inner.tables[at].1)
    }

    /// Free released sets' tables, then hand `forget` all their ids at once (the backend walks each
    /// store in full). Not called when nothing was released. `forget` must not re-enter the
    /// registry, whose borrow is held.
    pub fn drain_released(&self, forget: impl FnOnce(&[IconSetId])) {
        let mut inner = self.inner.borrow_mut();
        let Inner { tables, released } = &mut *inner;
        if released.is_empty() {
            return;
        }
        self.epoch.advance();
        tables.retain(|(id, _)| !released.contains(id));
        forget(released);
        released.clear();
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::icons::icon_registry::IconRegistry;
    use crate::primitives::identity::icon_set_id::IconSetId;

    impl IconRegistry {
        /// The id of every set an [`IconSet`](crate::IconSet) still holds, in load order.
        pub fn resident_ids(&self) -> Vec<IconSetId> {
            let inner = self.inner.borrow();
            let ids = inner.tables.iter().map(|(id, _)| *id);
            ids.filter(|id| !inner.released.contains(id)).collect()
        }
    }
}

#[cfg(test)]
mod tests;
