//! [`Processor`]: the thread that works the graph out, so no frame waits for it.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use palantir::Waker;

use crate::process::lab::{Lab, Order, Results};

/// A thread that turns orders into pictures and wakes the window after each. It ends with this, once
/// it is done with the order it has begun.
#[derive(Debug)]
pub(super) struct Processor {
    desk: Arc<Desk>,
    /// `None` only while it drops.
    thread: Option<JoinHandle<()>>,
}

/// What lies between the app and the thread. Both hold it, as neither outlives the other for sure:
/// the app may drop it while the thread works.
#[derive(Debug, Default)]
struct Desk {
    papers: Mutex<Papers>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Papers {
    /// The newest order not begun. One waits at most, so a dragged knob piles up no work.
    order: Option<Order>,
    works: bool,
    /// The results not taken yet, the newest picture of each node, so there are no more than nodes.
    done: Option<Results>,
    ends: bool,
}

impl Desk {
    fn papers(&self) -> MutexGuard<'_, Papers> {
        self.papers.lock().expect("no one panics at the desk")
    }

    /// The next order, once there is one; `None` at the end.
    fn next(&self) -> Option<Order> {
        let mut papers = self
            .changed
            .wait_while(self.papers(), |papers| {
                papers.order.is_none() && !papers.ends
            })
            .expect("no one panics at the desk");
        if papers.ends {
            return None;
        }
        papers.works = true;
        papers.order.take()
    }

    fn deliver(&self, results: Results) {
        let mut papers = self.papers();
        let done = papers.done.get_or_insert_default();
        let is_new = |id| results.pictures.iter().any(|new| new.id == id);
        done.pictures.retain(|old| !is_new(old.id));
        done.pictures.extend(results.pictures);
        done.finished = results.finished.or_else(|| done.finished.take());
        papers.works = false;
    }
}

impl Processor {
    pub(super) fn start(waker: Waker) -> Self {
        let desk = Arc::new(Desk::default());
        let its = Arc::clone(&desk);
        let thread = thread::spawn(move || {
            let mut lab = Lab::new();
            while let Some(order) = its.next() {
                its.deliver(lab.work(&order));
                waker.wake();
            }
        });
        Self {
            desk,
            thread: Some(thread),
        }
    }

    /// Ask for `order`, in place of one not begun.
    pub(super) fn ask(&self, order: Order) {
        self.desk.papers().order = Some(order);
        self.desk.changed.notify_one();
    }

    /// What was made since the last call.
    pub(super) fn take(&mut self) -> Results {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            // It ends on its own only by a panic, which goes on here.
            let ended = self.thread.take().expect("just seen").join();
            ended.expect("the processor's thread panicked");
        }
        self.desk.papers().done.take().unwrap_or_default()
    }

    /// Whether pictures are still to come, or lie there to be taken.
    pub(super) fn is_busy(&self) -> bool {
        let papers = self.desk.papers();
        papers.order.is_some() || papers.works || papers.done.is_some()
    }
}

impl Drop for Processor {
    fn drop(&mut self) {
        // A panic of the thread has shown already, or the app is ending with one of its own.
        if let Ok(mut papers) = self.desk.papers.lock() {
            papers.ends = true;
        }
        self.desk.changed.notify_one();
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::night::Gathered;
    use crate::process::graph::{Graph, Kind};
    use crate::process::lab::Order;
    use crate::process::processor::Processor;

    /// Many orders at once end in the last one's pictures, one for each node, after a wake; then it
    /// rests.
    #[test]
    fn the_newest_order_wins() {
        let mut h = Harness::builder(UVec2::new(16, 16)).mono().build();
        let mut processor = Processor::start(h.window().waker());
        assert!(!processor.is_busy());
        let mut graph = Graph::default();
        let stretch = graph.nodes().iter().find(|n| n.step.kind == Kind::Stretch);
        let stretch = stretch.unwrap().step.id;
        let order = |graph: &Graph| Order {
            steps: graph.nodes().iter().map(|node| node.step).collect(),
            gathered: Gathered::of([600; 4]),
        };
        for knob in [0.1, 0.2, 0.3, 0.0] {
            graph.node_mut(stretch).unwrap().step.knob = knob;
            processor.ask(order(&graph));
        }
        let mut last = Vec::new();
        while processor.is_busy() {
            assert!(h.wait_for_wake(Duration::from_secs(20)));
            h.frame(|_| {});
            for picture in processor.take().pictures {
                last.retain(|(id, _)| *id != picture.id);
                last.push((picture.id, picture.image));
            }
        }
        assert_eq!(last.len(), graph.nodes().len());
        // The last order leaves Stretch at 0, so it shows what it reads.
        let shown = |kind| {
            let node = graph.nodes().iter().find(|node| node.step.kind == kind);
            let id = node.unwrap().step.id;
            let image = last.iter().find(|(of, _)| *of == id).unwrap().1.as_ref();
            image.unwrap().texels().to_vec()
        };
        let same = shown(Kind::Stretch) == shown(Kind::Denoise);
        assert!(same, "an older order's picture stands");
    }
}
