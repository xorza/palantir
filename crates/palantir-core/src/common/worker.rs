//! [`Worker`]: one thread that runs jobs in turn.

use crate::common::thread;
use std::panic;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread::JoinHandle;

/// The most jobs that wait: a format is some 40, and each effect an app prebuilds 2 more a format,
/// so two formats and 200 effects fit. Past it a job is dropped, as each is work ahead of a need
/// that does it itself where none did.
const WAITING_MAX: usize = 1024;

type Job = Box<dyn FnOnce() + Send>;

/// A thread that runs jobs in the order they came, for work ahead of its need. It knows nothing of
/// their results: a job hands its own over. Work a frame waits for is split over all cores
/// instead ([`thread::map_each`]).
///
/// Its drop runs no job that waits and joins the thread, so it lasts as long as the job that runs.
/// Refused: a detached thread, which can still be inside a driver as the process unloads it.
#[derive(Debug)]
pub struct Worker {
    /// `None` only while it drops.
    jobs: Option<SyncSender<Job>>,
    stop: Arc<AtomicBool>,
    /// `None` only while it drops.
    thread: Option<JoinHandle<()>>,
}

#[doc(hidden)]
impl Worker {
    pub fn new(name: &'static str) -> Self {
        let (jobs, queue) = mpsc::sync_channel::<Job>(WAITING_MAX);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = thread::spawn(name, move || {
            for job in queue {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                job();
            }
        });
        Self {
            jobs: Some(jobs),
            stop,
            thread: Some(thread),
        }
    }

    /// Run `job` after those that wait. Where [`WAITING_MAX`] do, it is dropped unrun, which the
    /// log says.
    ///
    /// # Panics
    ///
    /// Once a job panicked, which ended the thread.
    pub fn start(&self, job: impl FnOnce() + Send + 'static) {
        let jobs = self.jobs.as_ref().expect("held until the drop");
        match jobs.try_send(Box::new(job)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                log::warn!(
                    "{WAITING_MAX} jobs wait for the worker, so one more is left to its need"
                );
            }
            Err(TrySendError::Disconnected(_)) => panic!("a job of the worker panicked"),
        }
    }
}

impl Drop for Worker {
    /// # Panics
    ///
    /// With the panic of a job, unless one is under way.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.jobs = None;
        let ended = self.thread.take().expect("held until the drop").join();
        if let Err(payload) = ended
            && !std::thread::panicking()
        {
            panic::resume_unwind(payload);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::worker::{WAITING_MAX, Worker};
    use crate::internals::panic_probe::assert_panics_with;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{self, TryRecvError};
    use std::thread;

    /// Jobs run in the order they came. While the first holds the thread, 1024 wait and the next is
    /// dropped, so its number never comes.
    #[test]
    fn jobs_run_in_turn_and_past_the_bound_none_waits() {
        let worker = Worker::new("test-worker");
        let (began, begins) = mpsc::channel();
        let (release, held) = mpsc::channel::<()>();
        worker.start(move || {
            began.send(()).unwrap();
            held.recv().unwrap();
        });
        begins.recv().unwrap();
        let (ran, runs) = mpsc::channel();
        for number in 0..=WAITING_MAX {
            let ran = ran.clone();
            worker.start(move || ran.send(number).unwrap());
        }
        drop(ran);
        release.send(()).unwrap();
        let ran: Vec<usize> = runs.into_iter().collect();
        assert_eq!(ran, (0..1024).collect::<Vec<_>>());
    }

    /// A drop waits for the job that runs, which ends only once the drop began, and never runs the
    /// one behind it.
    #[test]
    fn a_drop_waits_for_the_job_that_runs_alone() {
        let worker = Worker::new("test-worker");
        let (began, begins) = mpsc::channel();
        let (end, ended) = mpsc::channel();
        let (ran, runs) = mpsc::channel::<()>();
        let dropping = Arc::clone(&worker.stop);
        worker.start(move || {
            began.send(()).unwrap();
            while !dropping.load(Ordering::Relaxed) {
                thread::yield_now();
            }
            end.send(()).unwrap();
        });
        begins.recv().unwrap();
        worker.start(move || ran.send(()).unwrap());
        drop(worker);
        assert_eq!(ended.try_recv(), Ok(()));
        assert_eq!(runs.try_recv(), Err(TryRecvError::Disconnected));
    }

    /// A job's panic comes up at the drop, whole, and at a start that finds the thread gone.
    #[test]
    fn a_jobs_panic_is_not_swallowed() {
        assert_panics_with("job 7", || {
            let worker = Worker::new("test-worker");
            let (began, begins) = mpsc::channel();
            worker.start(move || {
                began.send(()).unwrap();
                panic!("job 7");
            });
            begins.recv().unwrap();
        });
        assert_panics_with("a job of the worker panicked", || {
            let worker = Worker::new("test-worker");
            // The thread's end drops the queue, and with it the job behind, whose sender hangs up.
            let (behind, hangs_up) = mpsc::channel::<()>();
            worker.start(|| panic!("job 7"));
            worker.start(move || drop(behind));
            hangs_up.recv().unwrap_err();
            worker.start(|| {});
        });
    }
}
