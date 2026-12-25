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
    /// Steps the worker finished; it writes, the frame reads.
    done: Arc<AtomicU16>,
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
        let done = Arc::new(AtomicU16::new(0));
        let counted = Arc::clone(&done);
        let worker = thread::spawn(move || {
            for finished in 1..=Self::STEPS {
                thread::sleep(step);
                counted.store(finished, Ordering::Release);
                waker.wake();
            }
        });
        Self {
            done,
            worker: Some(worker),
        }
    }

    pub(crate) fn done(&self) -> u16 {
        self.done.load(Ordering::Acquire)
    }

    /// Whether steps are left and a thread to count them: the frame its last wake brings can come
    /// before the thread ends, and no wake follows to show the end. One that stopped short reads as
    /// stopped, so a settle never waits on it.
    pub(crate) fn is_running(&self) -> bool {
        self.done() < Self::STEPS
            && self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
    }

    /// Join the worker once its thread ended, so a panic in it surfaces here.
    pub(crate) fn reap(&mut self) {
        if let Some(worker) = self.worker.take_if(|worker| worker.is_finished()) {
            worker.join().expect("the worker counts and never panics");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU16;
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::Duration;

    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::job::Job;

    #[test]
    fn the_worker_counts_every_step() {
        let h = Harness::builder(UVec2::new(16, 16)).mono().build();
        let mut job = Job::stepping(h.ui().waker(), Duration::ZERO);
        let worker = job.worker.take().expect("a started job holds its worker");
        worker.join().expect("the worker counts and never panics");
        assert_eq!(job.done(), Job::STEPS);
        assert!(!job.is_running());
    }

    /// A worker held past its last store, as one its last wake overtook, has no step left to run;
    /// held at a step before it, it runs.
    #[test]
    fn a_counted_job_no_longer_runs_while_its_thread_ends() {
        for (done, running) in [(Job::STEPS, false), (Job::STEPS - 1, true)] {
            let (release, held) = mpsc::channel::<()>();
            let mut job = Job {
                done: Arc::new(AtomicU16::new(done)),
                worker: Some(thread::spawn(move || _ = held.recv())),
            };
            assert_eq!(job.is_running(), running, "{done} done");
            job.reap();
            let worker = job.worker.take().expect("a live thread is not joined");
            drop(release);
            worker.join().unwrap();
        }
    }
}
