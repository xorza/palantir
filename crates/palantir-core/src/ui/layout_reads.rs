//! [`LayoutReads`]: what a record pass took from the layout before it, checked against its own.

use std::any::Any;
use std::fmt;

use crate::common::type_slots::{self, TypeSlots};
use crate::ui::window::Window;

/// What this pass took from the layout before it that its own layout may leave false. Cleared as a
/// pass opens, capacity kept. At most one list a pair of types a widget tracks, each with a read a
/// widget made.
#[derive(Default)]
pub(crate) struct LayoutReads {
    tracked: TypeSlots<dyn ReadList>,
}

// Manual: a `dyn ReadList` has no `Debug`; the counts are the shape worth reporting.
impl fmt::Debug for LayoutReads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayoutReads")
            .field("tracked", &self.tracked)
            .finish()
    }
}

/// The reads of one pair of props and value, whatever the types.
trait ReadList: Any {
    fn clear(&mut self);
    fn is_stale(&self, window: &Window) -> bool;
}

type_slots::upcasts!(dyn ReadList);

/// What `read` gave of `props`.
struct TrackedRead<P, T> {
    props: P,
    read: fn(&P, &Window) -> T,
    value: T,
}

impl<P: 'static, T: PartialEq + 'static> ReadList for Vec<TrackedRead<P, T>> {
    fn clear(&mut self) {
        self.clear();
    }

    fn is_stale(&self, window: &Window) -> bool {
        self.iter()
            .any(|tracked| (tracked.read)(&tracked.props, window) != tracked.value)
    }
}

impl LayoutReads {
    pub(crate) fn clear(&mut self) {
        for list in self.tracked.iter_mut() {
            list.clear();
        }
    }

    /// Note that `read` gave `value` of `props`.
    pub(crate) fn track<P: 'static, T: PartialEq + 'static>(
        &mut self,
        props: P,
        read: fn(&P, &Window) -> T,
        value: T,
    ) {
        let (_, list) = self.tracked.store_of::<Vec<TrackedRead<P, T>>>(|list| list);
        list.push(TrackedRead { props, read, value });
    }

    /// Whether the layout `window` now holds leaves any of them false. Compared exactly, as the next
    /// pass reads the same values.
    pub(crate) fn is_stale(&self, window: &Window) -> bool {
        self.tracked.iter().any(|list| list.is_stale(window))
    }
}
