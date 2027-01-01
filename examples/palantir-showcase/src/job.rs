//! A background job: a worker thread that counts through its steps and wakes the window after
//! each, so a frame shows its progress when there is progress to show, and none is spent polling.

use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use palantir::Waker;

/// A worker counting to [`Job::STEPS`], one step a [`Job::STEP`].
#[derive(Debug)]
pub(crate) struct Job {
    /// Steps the worker finished; it writes, [`Self::take`] reads.
    counted: Arc<AtomicU16>,
    /// The steps the last record took in, which it showed.
    done: u16,
    worker: Option<JoinHandle<()>>,
}

impl Job {
    pub(crate) const STEPS: u16 = 40;
    const STEP: Duration = Duration::from_millis(50);

    /// Start the worker; `waker` asks the window for a frame after each step.
    pub(crate) fn start(waker: Waker) -> Self {
        Self::stepping(waker, Self::STEP)
    }

    fn stepping(waker: Waker, step: Duration) -> Self {
        let counted = Arc::new(AtomicU16::new(0));
        let count = Arc::clone(&counted);
        let worker = thread::spawn(move || {
            for finished in 1..=Self::STEPS {
                thread::sleep(step);
                count.store(finished, Ordering::Release);
                waker.wake();
            }
        });
        Self {
            counted,
            done: 0,
            worker: Some(worker),
        }
    }

    /// Take in what the worker finished, at the start of each record, and join it once its thread
    /// ended, so a panic in it surfaces here.
    pub(crate) fn take(&mut self) {
        self.done = self.counted.load(Ordering::Acquire);
        if let Some(worker) = self.worker.take_if(|worker| worker.is_finished()) {
            worker.join().expect("the worker counts and never panics");
        }
    }

    pub(crate) const fn done(&self) -> u16 {
        self.done
    }

    /// Whether steps are left and a thread to count them: the frame its last wake brings can come
    /// before the thread ends, and no wake follows to show the end. One that stopped short reads as
    /// stopped.
    pub(crate) fn is_running(&self) -> bool {
        self.done < Self::STEPS
            && self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use std::sync::atomic::Ordering;

    use crate::job::Job;

    impl Job {
        /// Whether a wake is still to come that shows more: the worker runs, or it counted steps no
        /// record took in, as the last one before its wake.
        pub(crate) fn is_busy(&self) -> bool {
            self.is_running() || self.done != self.counted.load(Ordering::Acquire)
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::TextShaper;
    use std::sync::atomic::AtomicU16;
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::job::Job;

    #[test]
    fn the_worker_counts_every_step() {
        let h = Harness::builder(UVec2::new(16, 16))
            .shaper(TextShaper::mono())
            .build();
        let mut job = Job::stepping(h.window().waker(), Duration::ZERO);
        let worker = job.worker.take().expect("a started job holds its worker");
        worker.join().expect("the worker counts and never panics");
        assert!(job.is_busy(), "no record took the steps in");
        job.take();
        assert_eq!(job.done(), Job::STEPS);
        assert!(!job.is_busy());
    }

    /// A worker held past its last store, as one its last wake overtook, has no step left to run
    /// once a record took it in, and is busy until then; held at a step before it, it runs.
    #[test]
    fn a_counted_job_no_longer_runs_while_its_thread_ends() {
        for (counted, running) in [(Job::STEPS, false), (Job::STEPS - 1, true)] {
            let (release, held) = mpsc::channel::<()>();
            let mut job = Job {
                counted: Arc::new(AtomicU16::new(counted)),
                done: Job::STEPS - 1,
                worker: Some(thread::spawn(move || _ = held.recv())),
            };
            assert!(job.is_busy(), "{counted} counted");
            job.take();
            assert_eq!(job.is_running(), running, "{counted} counted");
            assert_eq!(job.is_busy(), running, "{counted} counted");
            let worker = job.worker.take().expect("a live thread is not joined");
            drop(release);
            worker.join().unwrap();
        }
    }
}
