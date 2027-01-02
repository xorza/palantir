//! [`Pictures`]: every picture the app shows, worked out on a thread of its own, so no frame waits for
//! one.

mod lab;
pub(crate) mod plate;
pub(crate) mod print;
mod sky;

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use palantir::{Assets, Image, ImageHandle, ImageState, Waker};

use crate::graph::{Graph, NodeId};
use crate::night::Gathered;
use crate::pictures::lab::{Lab, Made, Order, Results};
use crate::pictures::print::{TONES, Tones};
use crate::recipe::{Preset, Recipe};

/// Whose picture it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Subject {
    Node(NodeId),
    /// Out's, as the recipe develops it.
    Print,
    /// Out's, small, as the preset develops it.
    Preset(Preset),
}

#[derive(Debug)]
pub(crate) struct Pictures {
    /// Started by the first [order](Self::ask).
    worker: Option<Worker>,
    /// The last order, which the pictures follow.
    asked: Option<Order>,
    /// The number of the last order whose results are here.
    done: u64,
    shown: Vec<Shown>,
    tones: Tones,
}

#[derive(Debug)]
struct Shown {
    of: Subject,
    print: Option<Loaded>,
}

#[derive(Debug)]
struct Loaded {
    /// Kept, to write it again where a new device does not hold it.
    image: Image,
    handle: ImageHandle,
}

/// What stands in a picture's frame.
#[derive(Clone, Debug)]
pub(crate) enum Picture {
    /// The first is still to come.
    Awaited,
    /// There is none, as nothing comes in.
    Nothing,
    Shown(ImageHandle),
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            worker: None,
            asked: None,
            done: 0,
            shown: Vec::new(),
            tones: [[0; TONES]; 3],
        }
    }
}

impl Pictures {
    /// Ask for the pictures of `graph` with the light in `gathered`, developed by `recipe`, unless
    /// they are asked for already. The last ones show until these come.
    pub(crate) fn ask(
        &mut self,
        graph: &Graph,
        gathered: Gathered,
        recipe: &Recipe,
        waker: impl FnOnce() -> Waker,
    ) {
        let steps = || graph.nodes().iter().map(|node| node.step);
        let is_asked = |asked: &Order| {
            let same = asked.gathered == gathered && asked.recipe == *recipe;
            same && asked.steps.iter().copied().eq(steps())
        };
        if self.asked.as_ref().is_some_and(is_asked) {
            return;
        }
        let last = self.asked.as_ref().map_or(0, |asked| asked.number);
        let order = Order {
            number: last + 1,
            steps: steps().collect(),
            gathered,
            recipe: *recipe,
        };
        self.asked = Some(order.clone());
        let worker = self.worker.get_or_insert_with(|| Worker::start(waker()));
        worker.orders.send(order).expect(WORKER_PANICKED);
    }

    /// Take in what the thread has made, and let go of the pictures whose node is gone.
    pub(crate) fn follow(&mut self, assets: &mut Assets, graph: &Graph) {
        while let Some(results) = self.worker.as_ref().and_then(Worker::results) {
            self.done = results.number;
            self.tones = results.tones;
            for made in results.pictures {
                self.load(assets, made);
            }
        }
        self.shown.retain(|shown| match shown.of {
            Subject::Node(id) => graph.node(id).is_some(),
            Subject::Print | Subject::Preset(_) => true,
        });
        for print in self.shown.iter().filter_map(|shown| shown.print.as_ref()) {
            if print.handle.state() == ImageState::Lost {
                assets
                    .update_image(&print.handle, &print.image)
                    .expect("a picture fits every supported GPU");
            }
        }
    }

    fn load(&mut self, assets: &mut Assets, Made { of, image }: Made) {
        let place = self.shown.iter().position(|shown| shown.of == of);
        let place = place.unwrap_or_else(|| {
            self.shown.push(Shown { of, print: None });
            self.shown.len() - 1
        });
        let print = &mut self.shown[place].print;
        // The pictures of one subject are of one size, so a new one takes the texture of the last.
        *print = image.map(|image| {
            let handle = if let Some(last) = print.take() {
                assets
                    .update_image(&last.handle, &image)
                    .map(|()| last.handle)
            } else {
                assets.load_image(&image)
            };
            let handle = handle.expect("a picture fits every supported GPU");
            Loaded { image, handle }
        });
    }

    pub(crate) fn of(&self, subject: Subject) -> Picture {
        match self.shown.iter().find(|shown| shown.of == subject) {
            None => Picture::Awaited,
            Some(Shown { print: None, .. }) => Picture::Nothing,
            Some(Shown {
                print: Some(print), ..
            }) => Picture::Shown(print.handle.clone()),
        }
    }

    /// How the tones of the print spread.
    pub(crate) const fn tones(&self) -> &Tones {
        &self.tones
    }

    /// Whether pictures are still to come, or lie there to be taken in.
    pub(crate) fn is_busy(&self) -> bool {
        let asked = self.asked.as_ref();
        asked.is_some_and(|order| order.number != self.done)
    }
}

/// The thread that turns orders into pictures and wakes the window after each. It ends once this
/// drops, after the order it has begun.
#[derive(Debug)]
struct Worker {
    /// One a frame at most, and each job empties it.
    orders: Sender<Order>,
    /// No more than there were orders.
    results: Receiver<Results>,
}

const WORKER_PANICKED: &str = "the pictures' thread panicked";

impl Worker {
    fn start(waker: Waker) -> Self {
        let (orders, to_do) = mpsc::channel::<Order>();
        let (done, results) = mpsc::channel();
        thread::spawn(move || {
            let mut lab = Lab::new();
            while let Ok(mut order) = to_do.recv() {
                // Only the newest is worth working out.
                while let Ok(newer) = to_do.try_recv() {
                    order = newer;
                }
                if done.send(lab.work(&order)).is_err() {
                    return;
                }
                waker.wake();
            }
        });
        Self { orders, results }
    }

    /// The results of the oldest order that are not taken yet.
    fn results(&self) -> Option<Results> {
        match self.results.try_recv() {
            Ok(results) => Some(results),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => panic!("{WORKER_PANICKED}"),
        }
    }
}

/// What the tests of the app read of the pictures.
#[cfg(test)]
mod test_internals {
    use palantir::Image;

    use crate::pictures::{Pictures, Subject};

    impl Pictures {
        pub(crate) const fn has_worker(&self) -> bool {
            self.worker.is_some()
        }

        pub(crate) fn image(&self, subject: Subject) -> Option<&Image> {
            let shown = self.shown.iter().find(|shown| shown.of == subject);
            shown?.print.as_ref().map(|print| &print.image)
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::TextShaper;
    use std::time::Duration;

    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::graph::{Graph, Kind};
    use crate::night::Gathered;
    use crate::pictures::{Pictures, Subject};
    use crate::recipe::{Preset, Recipe};

    /// Many orders at once end in the last one's pictures, one for each node, the print and each
    /// preset, after a wake; then it rests, and the last order again gives it no work.
    #[test]
    fn the_newest_order_wins() {
        let mut h = Harness::builder(UVec2::new(16, 16))
            .shaper(TextShaper::mono())
            .build();
        let mut assets = h.assets();
        let mut pictures = Pictures::default();
        assert!(!pictures.is_busy());
        let mut graph = Graph::default();
        let id = |graph: &Graph, kind| {
            let node = graph.nodes().iter().find(|node| node.step.kind == kind);
            node.unwrap().step.id
        };
        let stretch = id(&graph, Kind::Stretch);
        let gathered = Gathered::of([600; 4]);
        for knob in [0.1, 0.2, 0.3, 0.0] {
            graph.node_mut(stretch).unwrap().step.knob = knob;
            let waker = h.window().waker();
            pictures.ask(&graph, gathered, &Recipe::default(), || waker);
        }
        while pictures.is_busy() {
            assert!(h.wait_for_wake(Duration::from_secs(20)));
            h.frame(|_| {});
            pictures.follow(&mut assets, &graph);
        }
        assert_eq!(
            pictures.shown.len(),
            graph.nodes().len() + 1 + Preset::ALL.len()
        );
        // The last order leaves Stretch at 0, so it shows what it reads.
        let denoise = id(&graph, Kind::Denoise);
        let shown = |node| pictures.image(Subject::Node(node)).unwrap();
        let same = shown(stretch) == shown(denoise);
        assert!(same, "an older order's picture stands");
        let waker = h.window().waker();
        pictures.ask(&graph, gathered, &Recipe::default(), || waker);
        assert!(!pictures.is_busy());
    }
}
