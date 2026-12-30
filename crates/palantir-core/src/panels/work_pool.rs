//! [`WorkPool`]: what layouts work in, kept between their runs.

use std::any::Any;

use crate::common::type_slots::TypeSlots;

/// A `Vec` for each type of work, a [`Layout::Work`](crate::panels::layout::Layout::Work) with its
/// [`Layout::Kept`](crate::panels::layout::Layout::Kept), of the works no run holds: at most as
/// many as layouts with it ran one inside another. One of no bytes, as two `()`, has nothing to
/// keep and stays out.
#[derive(Debug, Default)]
pub(crate) struct WorkPool(TypeSlots<dyn Any>);

impl WorkPool {
    /// A work for one run, as the last run that gave one back left it, or a new one.
    pub(crate) fn take<W: Default + 'static>(&mut self) -> Taken<W> {
        if size_of::<W>() == 0 {
            return Taken {
                work: Box::default(),
                store: 0,
            };
        }
        let (store, free) = self
            .0
            .store_of::<FreeWorks<W>>(|| Box::new(FreeWorks::<W>::new()), |works| works);
        Taken {
            work: free.pop().unwrap_or_default(),
            store,
        }
    }

    pub(crate) fn give_back<W: 'static>(&mut self, taken: Taken<W>) {
        if size_of::<W>() > 0 {
            let Taken { work, store } = taken;
            let free: &mut FreeWorks<W> = self
                .0
                .get_mut(store)
                .downcast_mut()
                .expect("a work goes back where it came from");
            free.push(work);
        }
    }
}

/// Boxed, so that a run moves a pointer out and back, not the vectors a work holds, and has none
/// of it on the stack its children nest on.
type FreeWorks<W> = Vec<Box<W>>;

/// A work out of the pool, and the store it goes back to with no second search for its type.
#[derive(Debug)]
pub(crate) struct Taken<W> {
    pub(crate) work: Box<W>,
    store: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run inside another gets a work of its own, a run after it the one given back, and a run
    /// with another type never that.
    #[test]
    fn a_run_gets_a_free_work_of_its_type() {
        let mut pool = WorkPool::default();
        let mut outer = pool.take::<Vec<f32>>();
        outer.work.push(1.0);
        let mut inner = pool.take::<Vec<f32>>();
        assert_eq!(*inner.work, [0.0_f32; 0]);
        inner.work.push(2.0);
        pool.give_back(inner);
        assert_eq!(*pool.take::<Vec<u32>>().work, [0_u32; 0]);
        assert_eq!(*pool.take::<Vec<f32>>().work, [2.0]);
        pool.give_back(outer);
        assert_eq!(*pool.take::<Vec<f32>>().work, [1.0]);
        assert_eq!(*pool.take::<Vec<f32>>().work, [0.0_f32; 0]);
    }
}
