//! [`BuildCell`]: a value built once, by whichever thread needs it first.

use std::sync::{Arc, OnceLock};

/// A place a frame or a worker fills, whichever comes first: [`OnceLock`] runs one build of
/// several and has the others wait for it. The table it sits in owns it; a build running elsewhere
/// holds it too, as two threads can fill it. Not `Clone`, as a table filled by cloning would hold
/// one cell many times.
///
/// A build that panics leaves the cell empty, so the next to need it builds it and meets the panic
/// itself. Refused: `LazyLock`, which boxes a build into every cell and which a panic poisons; a
/// task to take, withdraw or wait for, states written by hand for what `OnceLock` holds.
#[derive(Debug)]
pub(crate) struct BuildCell<T>(Arc<OnceLock<T>>);

impl<T> Default for BuildCell<T> {
    /// An empty cell.
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> BuildCell<T> {
    /// The value, `None` while nothing has built it.
    pub(crate) fn get(&self) -> Option<&T> {
        self.0.get()
    }

    /// The value, made by `build` where nothing has begun to; waits where something has.
    pub(crate) fn get_or_build(&self, build: impl FnOnce() -> T) -> &T {
        self.0.get_or_init(build)
    }

    /// This same cell, for a build that needs its value, as the pipelines of one shader do.
    pub(crate) fn handle(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::resource::build_cell::BuildCell;
    use palantir_core::parts::thread;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;

    /// A second thread that needs the cell while the first builds it waits, and builds nothing:
    /// both read the first's 7. The build ends only once the second thread is about to ask.
    #[test]
    fn a_cell_two_threads_need_builds_once() {
        let cell = BuildCell::default();
        assert_eq!(cell.get(), None);
        let (began, begins) = mpsc::channel();
        let (arrive, arrived) = mpsc::channel::<()>();
        let first = cell.handle();
        let building = thread::spawn("test-build", move || {
            *first.get_or_build(|| {
                began.send(()).unwrap();
                arrived.recv().unwrap();
                7
            })
        });
        begins.recv().unwrap();
        assert_eq!(cell.get(), None, "still being built");
        arrive.send(()).unwrap();
        let others = AtomicU32::new(0);
        let value = *cell.get_or_build(|| {
            others.fetch_add(1, Ordering::Relaxed);
            8
        });
        assert_eq!((value, others.into_inner()), (7, 0));
        assert_eq!(building.join().unwrap(), 7);
        assert_eq!(cell.get(), Some(&7));
    }
}
