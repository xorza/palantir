//! [`SubmitsInFlight`]: the last submits of a backend, for a host that must not run ahead of them.

use crate::device::gpu::Gpu;
use std::collections::VecDeque;

/// The most submits in flight, the one about to be made among them: enough that the GPU always has
/// the next one.
const SUBMITS_MAX: usize = 3;

/// The last [`SUBMITS_MAX`] submits, which the GPU may have yet to finish, oldest first. Every
/// submit joins, and [`Self::make_room`] waits for the oldest where a host asks: one that paints
/// into a texture, as a window waits on its swapchain.
#[derive(Debug)]
pub(crate) struct SubmitsInFlight(VecDeque<wgpu::SubmissionIndex>);

impl SubmitsInFlight {
    pub(crate) fn new() -> Self {
        Self(VecDeque::with_capacity(SUBMITS_MAX))
    }

    pub(crate) fn push(&mut self, submit: wgpu::SubmissionIndex) {
        if self.0.len() == SUBMITS_MAX {
            self.0.pop_front();
        }
        self.0.push_back(submit);
    }

    /// Block until the GPU has room for one more submit, or is lost.
    pub(crate) fn make_room(&mut self, gpu: &Gpu) {
        if self.0.len() == SUBMITS_MAX
            && let Some(oldest) = self.0.pop_front()
        {
            // A wait that ends otherwise lets the frame through: a lost device drops it, and a
            // hung one was logged.
            let _ = gpu.wait_for(oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::test_gpu::{headless_test_gpu, isolated_headless_test_gpu};
    use crate::gpu::wgpu_backend::submits_in_flight::{SUBMITS_MAX, SubmitsInFlight};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Room for one more leaves two others in flight at most, whatever the GPU's pace: the wait
    /// for the oldest runs its callback before it returns.
    #[test]
    fn room_for_a_submit_leaves_two_others() {
        let gpu = isolated_headless_test_gpu().handles();
        let mut submits = SubmitsInFlight::new();
        let done = Arc::new(AtomicUsize::new(0));
        for made in 0..50 {
            submits.make_room(&gpu);
            let left = made - done.load(Ordering::Acquire);
            assert!(left < SUBMITS_MAX, "{left} in flight before submit {made}");
            submits.push(gpu.queue.submit([]).expect("a healthy device submits"));
            let done = Arc::clone(&done);
            gpu.queue.on_submitted_work_done(move || {
                done.fetch_add(1, Ordering::Release);
            });
        }
    }

    /// A host that never asks for room keeps the last three alone.
    #[test]
    fn a_run_that_never_waits_keeps_the_last_three() {
        let gpu = headless_test_gpu().handles();
        let mut submits = SubmitsInFlight::new();
        for _ in 0..10 {
            submits.push(gpu.queue.submit([]).expect("a healthy device submits"));
        }
        assert_eq!(submits.0.len(), SUBMITS_MAX);
        submits.make_room(&gpu);
        assert_eq!(submits.0.len(), SUBMITS_MAX - 1);
    }
}
