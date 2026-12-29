//! [`BuildCell`]: a value built once, by whichever thread needs it first.

use palantir_core::parts::Worker;
use std::sync::{Arc, OnceLock};

/// A place a frame or a worker fills, whichever comes first: [`OnceLock`] runs one build of
/// several and has the others wait for it, so a frame never waits behind another job. The table it
/// sits in owns it, and a queued job holds it weakly: once a reloaded effect or a lost device drops
/// its cells, their jobs build nothing. Not `Clone`, as a table filled by cloning would hold one
/// cell many times.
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

impl<T: Send + Sync + 'static> BuildCell<T> {
    /// Have `worker` fill the cell in its turn, where nothing has by then and the cell still
    /// stands.
    pub(crate) fn build_ahead(&self, worker: &Worker, build: impl FnOnce() -> T + Send + 'static) {
        let cell = Arc::downgrade(&self.0);
        worker.start(move || {
            if let Some(cell) = cell.upgrade() {
                cell.get_or_init(build);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::resource::build_cell::BuildCell;
    use palantir_core::parts::{Worker, thread};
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

    /// While a job holds the worker, a cell queued behind it is dropped and another filled by its
    /// reader: neither job builds. The third's does, and leaves its 3.
    #[test]
    fn a_job_builds_only_a_cell_that_stands_empty() {
        let worker = Worker::new("test-worker");
        let (release, held) = mpsc::channel::<()>();
        worker.start(move || held.recv().unwrap());
        let (dropped, filled, empty) = (
            BuildCell::default(),
            BuildCell::default(),
            BuildCell::default(),
        );
        let (built, builds) = mpsc::channel();
        for (value, cell) in [(1, &dropped), (2, &filled), (3, &empty)] {
            let built = built.clone();
            cell.build_ahead(&worker, move || {
                built.send(value).unwrap();
                value
            });
        }
        drop((built, dropped));
        assert_eq!(filled.get_or_build(|| 20), &20);
        assert_eq!(empty.get(), None, "still queued");
        release.send(()).unwrap();
        assert_eq!(builds.into_iter().collect::<Vec<_>>(), [3]);
        assert_eq!(empty.get_or_build(|| 30), &3);
        assert_eq!(filled.get(), Some(&20));
    }
}
