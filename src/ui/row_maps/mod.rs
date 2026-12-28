//! [`Rows`]: the rows of a record, and [`RowMaps`], their closures.

pub(crate) mod rows;

use std::any::Any;
use std::fmt;
use std::mem;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::ui::Ui;
use crate::ui::routes::{ErasedEvent, Routes};
use crate::ui::to_action::{EventToAction, ToAction};
use crate::ui::window::Window;

/// Both halves of one record's rows, never apart outside the record that writes them: when each runs,
/// and the action it gives.
pub(super) struct Rows<A> {
    pub(super) routes: Routes,
    pub(super) maps: RowMaps<A>,
}

/// The closures of a record's rows: the half that names the app's action, beside the [`Routes`] that
/// say when each runs. The closures of one type share one `Vec`, so a warm frame allocates none.
pub(super) struct RowMaps<A>(TypeSlots<dyn Mapping<A>>);

/// What a row's closure is run with: what its edge hands over, `()` for one that says no more than
/// that it came, and the window as it stands.
#[derive(Clone, Copy)]
pub(super) struct RowInput<'a> {
    pub(super) event: ErasedEvent<'a>,
    pub(super) window: &'a Window,
}

/// The closure of a row, which gives `None` where the row waits for another of its widget's events.
trait RowMap<A>: Fn(RowInput<'_>) -> Option<A> + 'static {}

impl<A, F> RowMap<A> for F where F: Fn(RowInput<'_>) -> Option<A> + 'static {}

/// The closures of one type, with the type erased.
trait Mapping<A>: Any {
    fn clear(&mut self);
    fn map(&self, idx: u32, input: RowInput<'_>) -> Option<A>;
}

struct Maps<M>(Vec<M>);

impl<A: 'static, M: RowMap<A>> Mapping<A> for Maps<M> {
    fn clear(&mut self) {
        self.0.clear();
    }

    fn map(&self, idx: u32, input: RowInput<'_>) -> Option<A> {
        self.0[idx as usize](input)
    }
}

impl<A> Default for RowMaps<A> {
    fn default() -> Self {
        Self(TypeSlots::default())
    }
}

impl<A> Default for Rows<A> {
    fn default() -> Self {
        Self {
            routes: Routes::default(),
            maps: RowMaps::default(),
        }
    }
}

impl<A> fmt::Debug for RowMaps<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RowMaps")
            .field("types", &self.0.len())
            .finish()
    }
}

impl<A> fmt::Debug for Rows<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rows")
            .field("routes", &self.routes)
            .field("maps", &self.maps)
            .finish()
    }
}

impl<A> Rows<A> {
    /// Trade buffers with the record's own rows.
    pub(super) const fn swap_with(&mut self, ui: &mut Ui<A>) {
        mem::swap(&mut self.routes, &mut ui.recorder.routes);
        mem::swap(&mut self.maps, &mut ui.maps);
    }
}

impl<A: 'static> RowMaps<A> {
    /// Forget the rows of the record before.
    pub(super) fn clear(&mut self) {
        for store in self.0.iter_mut() {
            store.clear();
        }
    }

    /// Keep the closure of a row over the `T` its edge hands over.
    fn push_map<T: Clone + 'static>(&mut self, map: impl ToAction<T, A>) -> Slot {
        self.push(move |input| Some(map(T::clone(input.event.get()))))
    }

    /// Keep the closure of a row over the event `E`, which reads the window too.
    fn push_event<E: 'static>(&mut self, map: impl EventToAction<E, A>) -> Slot {
        self.push(move |input| map(input.event.get(), input.window))
    }

    fn push<M: RowMap<A>>(&mut self, map: M) -> Slot {
        let (store, maps) = self
            .0
            .store_of::<Maps<M>>(|| Box::new(Maps::<M>(Vec::new())), |store| store);
        let idx = u32::try_from(maps.0.len()).expect("fewer rows than nodes");
        maps.0.push(map);
        Slot { store, idx }
    }

    /// Run the row at `slot`, its action after the others in `out`.
    pub(super) fn give(&self, slot: Slot, input: RowInput<'_>, out: &mut Vec<A>) {
        out.extend(self.0.get(slot.store).map(slot.idx, input));
    }
}
