//! [`Rows`]: the rows of a record, and [`RowMaps`], their closures.

pub(crate) mod rows;

use std::any::Any;
use std::fmt;
use std::mem;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerEvent;
use crate::ui::Ui;
use crate::ui::behavior::WidgetInput;
use crate::ui::routes::Routes;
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

/// What a row's closure is made from.
#[derive(Clone, Copy)]
pub(crate) enum RowInput<'a> {
    Widget(WidgetInput<'a>),
    Event(Made<'a>),
    Key(KeyPress),
    Pointer(PointerEvent),
    /// An edge that says no more than that it came.
    Bare,
}

/// What a widget's behavior made.
#[derive(Clone, Copy)]
pub(crate) struct Made<'a> {
    pub(crate) event: &'a dyn Any,
    pub(crate) by: WidgetId,
    pub(crate) window: &'a Window,
}

/// A closure of a row, as the kind of its edge calls it.
pub(crate) trait RowMap<A>: 'static {
    /// The action; `None` where the row waits for another of its widget's events.
    fn map(&self, input: RowInput<'_>) -> Option<A>;
}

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
        self.0[idx as usize].map(input)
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

    fn push<M: RowMap<A>>(&mut self, map: M) -> Slot {
        let store = self
            .0
            .store_of::<Maps<M>>(|| Box::new(Maps::<M>(Vec::new())));
        let maps = (self.0.get_mut(store) as &mut dyn Any)
            .downcast_mut::<Maps<M>>()
            .expect("the slot is of its type");
        let idx = u32::try_from(maps.0.len()).expect("fewer rows than nodes");
        maps.0.push(map);
        Slot { store, idx }
    }

    /// Run the row at `slot`, its action after the others in `out`.
    pub(super) fn give(&self, slot: Slot, input: RowInput<'_>, out: &mut Vec<A>) {
        out.extend(self.0.get(slot.store).map(slot.idx, input));
    }
}
