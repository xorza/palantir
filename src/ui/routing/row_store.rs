//! [`RowStore`]: the closures of a record's rows, their types erased.

use std::any::Any;
use std::fmt;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::ui::routing::came::Came;
use crate::ui::window::Window;

/// The closures of a record's rows. Those of one type share one `Vec`, so a warm frame allocates
/// none.
pub(crate) struct RowStore<A>(TypeSlots<dyn Mapping<A>>);

/// The closures of one type, with the type erased.
trait Mapping<A>: Any {
    fn clear(&mut self);
    /// The action of the row `idx`; `None` where it waits for another of its widget's events.
    fn map(&self, idx: u32, came: Came<'_>, window: &Window) -> Option<A>;
}

impl<A, M: Fn(Came<'_>, &Window) -> Option<A> + 'static> Mapping<A> for Vec<M> {
    fn clear(&mut self) {
        Self::clear(self);
    }

    fn map(&self, idx: u32, came: Came<'_>, window: &Window) -> Option<A> {
        self[idx as usize](came, window)
    }
}

impl<A> Default for RowStore<A> {
    fn default() -> Self {
        Self(TypeSlots::default())
    }
}

impl<A> fmt::Debug for RowStore<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RowStore")
            .field("types", &self.0.len())
            .finish()
    }
}

impl<A: 'static> RowStore<A> {
    /// Forget the rows of the record before.
    pub(crate) fn clear(&mut self) {
        for store in self.0.iter_mut() {
            store.clear();
        }
    }

    /// Keep the closure of a row, which reads what it waits for off the [`Came`]. The app's own goes
    /// in a closure of the call that makes the row: two calls with one `fn`, as
    /// `.on_change(ui, Some).on_commit(ui, Some)`, are two types.
    pub(crate) fn push<M: Fn(Came<'_>, &Window) -> Option<A> + 'static>(&mut self, row: M) -> Slot {
        let (store, list) = self
            .0
            .store_of::<Vec<M>>(|| Box::new(Vec::<M>::new()), |store| store);
        let idx = u32::try_from(list.len()).expect("fewer rows than nodes");
        list.push(row);
        Slot { store, idx }
    }

    pub(super) fn run(&self, slot: Slot, came: Came<'_>, window: &Window) -> Option<A> {
        self.0.get(slot.store).map(slot.idx, came, window)
    }
}
