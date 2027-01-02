//! [`RowStore`]: the closures of a record's rows and of the maps around them, their types erased.

#![expect(
    clippy::disallowed_methods,
    reason = "one store serves the `Ui` of each action"
)]

use std::any::Any;
use std::marker::PhantomData;

use crate::common::type_slots::{self, Slot, TypeSlots};
use crate::ui::routing::came::Came;
use crate::ui::window::Window;

/// The closures of a record's rows and of its [maps](crate::Ui::map). Those of one type share one
/// `Vec`, so a warm frame allocates none. It names no action, as one store serves the `Ui` of each.
#[derive(Debug, Default)]
pub(crate) struct RowStore {
    rows: TypeSlots<dyn Rows>,
    maps: TypeSlots<dyn Maps>,
    /// The map whose body is recording; `None` outside every one.
    within: Option<MapAt>,
}

/// Where a [`RowStore`] keeps a map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MapAt(Slot);

/// The rows of one closure type, with the type erased.
trait Rows: Any {
    fn clear(&mut self);
    /// Send the action of the row `idx` on its `way`; none where the row waits for another of its
    /// widget's events.
    fn run(&self, idx: u32, came: Came<'_>, window: &Window, way: Way<'_>);
}

type_slots::upcasts!(dyn Rows);

/// The maps of one closure type, with the type erased.
trait Maps: Any {
    fn clear(&mut self);
    /// Take `action`, an `Option` of what the map `idx` takes, and send what it makes on its `way`.
    fn run(&self, idx: u32, action: &mut dyn Any, way: Way<'_>);
}

type_slots::upcasts!(dyn Maps);

struct Row<M> {
    make: M,
    within: Option<MapAt>,
}

struct Map<B, M> {
    map: M,
    within: Option<MapAt>,
    takes: PhantomData<fn(B)>,
}

/// The way of an action out to the app.
struct Way<'a> {
    maps: &'a TypeSlots<dyn Maps>,
    /// The `Vec` of the app's actions.
    actions: &'a mut dyn Any,
}

impl Way<'_> {
    /// Hand `action` to the map it was made in, else to the app. Runs once for each map around the
    /// row, no deeper than their bodies were nested as they recorded.
    fn send<A: 'static>(self, action: A, within: Option<MapAt>) {
        match within {
            Some(MapAt(at)) => {
                let map = self.maps.get(at.store);
                map.run(at.idx, &mut Some(action), self);
            }
            None => self
                .actions
                .downcast_mut::<Vec<A>>()
                .expect("a row outside every map gives the app's action")
                .push(action),
        }
    }
}

impl<A: 'static, M: Fn(Came<'_>, &Window) -> Option<A> + 'static> Rows for Vec<Row<M>> {
    fn clear(&mut self) {
        Self::clear(self);
    }

    fn run(&self, idx: u32, came: Came<'_>, window: &Window, way: Way<'_>) {
        let row = &self[idx as usize];
        if let Some(action) = (row.make)(came, window) {
            way.send(action, row.within);
        }
    }
}

impl<A: 'static, B: 'static, M: Fn(B) -> A + 'static> Maps for Vec<Map<B, M>> {
    fn clear(&mut self) {
        Self::clear(self);
    }

    fn run(&self, idx: u32, action: &mut dyn Any, way: Way<'_>) {
        let map = &self[idx as usize];
        let action = action
            .downcast_mut::<Option<B>>()
            .expect("a row in a map gives what the map takes")
            .take()
            .expect("an action is sent once");
        way.send((map.map)(action), map.within);
    }
}

impl RowStore {
    /// Forget the rows and the maps of the record before.
    pub(super) fn clear(&mut self) {
        for store in self.rows.iter_mut() {
            store.clear();
        }
        for store in self.maps.iter_mut() {
            store.clear();
        }
        self.within = None;
    }

    /// Keep the closure of a row, which reads what it waits for off the [`Came`]. The app's own goes
    /// in a closure of the call that makes the row: two calls with one `fn`, as
    /// `.on_change(ui, Some).on_commit(ui, Some)`, are two types.
    pub(crate) fn push<A, M>(&mut self, make: M) -> Slot
    where
        A: 'static,
        M: Fn(Came<'_>, &Window) -> Option<A> + 'static,
    {
        let (store, list) = self.rows.store_of::<Vec<Row<M>>>(|rows| rows);
        let idx = u32::try_from(list.len()).expect("fewer rows than nodes");
        list.push(Row {
            make,
            within: self.within,
        });
        Slot { store, idx }
    }

    /// Have `map` take what each row gives until [`Self::close_map`], which takes what this returns:
    /// the map around it.
    #[must_use]
    pub(crate) fn open_map<A, B, M>(&mut self, map: M) -> Option<MapAt>
    where
        A: 'static,
        B: 'static,
        M: Fn(B) -> A + 'static,
    {
        let (store, list) = self.maps.store_of::<Vec<Map<B, M>>>(|maps| maps);
        let idx = u32::try_from(list.len()).expect("fewer maps than a `u32` counts");
        list.push(Map {
            map,
            within: self.within,
            takes: PhantomData,
        });
        self.within.replace(MapAt(Slot { store, idx }))
    }

    pub(crate) const fn close_map(&mut self, outer: Option<MapAt>) {
        self.within = outer;
    }

    /// Put in `actions` what the row at `slot` makes of `came`, if anything.
    pub(super) fn run<A: 'static>(
        &self,
        slot: Slot,
        came: Came<'_>,
        window: &Window,
        actions: &mut Vec<A>,
    ) {
        let way = Way {
            maps: &self.maps,
            actions,
        };
        self.rows.get(slot.store).run(slot.idx, came, window, way);
    }
}
