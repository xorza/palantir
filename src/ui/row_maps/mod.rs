//! [`Rows`]: the rows of a record, and [`RowMaps`], their closures.

pub(crate) mod rows;

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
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

/// The closures of one type, with the type erased.
trait Mapping<A>: Any {
    fn clear(&mut self);
    /// The action of the row `idx`; `None` where it waits for another of its widget's events.
    fn map(&self, idx: u32, input: RowInput<'_>) -> Option<A>;
}

/// Closures `M` of one type, each over the `T` its edge hands over.
struct Maps<T, M> {
    list: Vec<M>,
    takes: PhantomData<fn(T)>,
}

impl<T: Clone + 'static, A, M: ToAction<T, A>> Mapping<A> for Maps<T, M> {
    fn clear(&mut self) {
        self.list.clear();
    }

    fn map(&self, idx: u32, input: RowInput<'_>) -> Option<A> {
        let given = T::clone(input.event.get());
        Some(self.list[idx as usize](given))
    }
}

/// Closures `M` of one type, each over the event `E` and the window.
struct EventMaps<E, M> {
    list: Vec<M>,
    takes: PhantomData<fn(E)>,
}

impl<E: 'static, A, M: EventToAction<E, A>> Mapping<A> for EventMaps<E, M> {
    fn clear(&mut self) {
        self.list.clear();
    }

    fn map(&self, idx: u32, input: RowInput<'_>) -> Option<A> {
        self.list[idx as usize](input.event.get(), input.window)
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
    fn push_map<T: Clone + 'static, M: ToAction<T, A>>(&mut self, map: M) -> Slot {
        let takes = PhantomData;
        let (store, maps) = self.0.store_of::<Maps<T, M>>(
            || {
                Box::new(Maps::<T, M> {
                    list: Vec::new(),
                    takes,
                })
            },
            |store| store,
        );
        keep(&mut maps.list, store, map)
    }

    /// Keep the closure of a row over the event `E`, which reads the window too.
    fn push_event<E: 'static, M: EventToAction<E, A>>(&mut self, map: M) -> Slot {
        let takes = PhantomData;
        let (store, maps) = self.0.store_of::<EventMaps<E, M>>(
            || {
                Box::new(EventMaps::<E, M> {
                    list: Vec::new(),
                    takes,
                })
            },
            |store| store,
        );
        keep(&mut maps.list, store, map)
    }

    /// Run the row at `slot`, its action after the others in `out`.
    pub(super) fn give(&self, slot: Slot, input: RowInput<'_>, out: &mut Vec<A>) {
        out.extend(self.0.get(slot.store).map(slot.idx, input));
    }
}

fn keep<M>(list: &mut Vec<M>, store: u32, map: M) -> Slot {
    let idx = u32::try_from(list.len()).expect("fewer rows than nodes");
    list.push(map);
    Slot { store, idx }
}
