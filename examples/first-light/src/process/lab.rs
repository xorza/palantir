//! [`Lab`]: works a graph out, and keeps each node's plate for as long as what made it stands.

use palantir::Image;

use crate::night::Gathered;
use crate::process::graph::{INPUTS_MAX, Kind, NodeId, Step};
use crate::process::plate::Plate;
use crate::process::sky::Sky;

/// What a graph is worked out from: all the lab reads, so its thread shares no state with the app.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Order {
    /// The graph's, in any order. None reads itself, straight or through others.
    pub(super) steps: Vec<Step>,
    pub(super) gathered: Gathered,
}

/// A node's new picture; `None` where it has nothing to show, as a stack of no frames has not.
#[derive(Clone, Debug)]
pub(super) struct Made {
    pub(super) id: NodeId,
    pub(super) image: Option<Image>,
}

/// What an order gave.
#[derive(Debug, Default)]
pub(super) struct Results {
    /// Each node's whose plate is new.
    pub(super) pictures: Vec<Made>,
    /// `None` where Out's plate stays.
    pub(super) finished: Option<Finished>,
}

/// Out's plate: the picture the graph is there for.
#[derive(Debug, Default)]
pub(crate) struct Finished {
    /// Another for each plate, so a reader knows that its own is old.
    pub(crate) revision: u64,
    /// `None` where nothing comes to Out.
    pub(crate) plate: Option<Plate>,
}

#[derive(Debug)]
pub(super) struct Lab {
    sky: Sky,
    kept: Vec<Kept>,
    /// Counts the plates made.
    made: u64,
}

/// A node's plate and what made it.
#[derive(Debug)]
struct Kept {
    id: NodeId,
    from: Origin,
    /// Another for each plate made, so a reader sees that what it read is new.
    revision: u64,
    plate: Option<Plate>,
}

/// Two plates of one origin are the same.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    kind: Kind,
    knob: f32,
    /// The light a stack holds.
    seconds: u32,
    /// The revision of the plate each input reads.
    read: [Option<u64>; INPUTS_MAX],
}

impl Lab {
    pub(super) fn new() -> Self {
        Self {
            sky: Sky::new(),
            kept: Vec::new(),
            made: 0,
        }
    }

    /// Work out what `order` changes, each node after what it reads, and give the picture of each
    /// node whose plate is new, and Out's plate.
    pub(super) fn work(&mut self, order: &Order) -> Results {
        self.kept
            .retain(|kept| order.steps.iter().any(|step| step.id == kept.id));
        let mut results = Results::default();
        let mut left: Vec<&Step> = order.steps.iter().collect();
        while !left.is_empty() {
            let waits = |id: NodeId| left.iter().any(|step| step.id == id);
            let next = left
                .iter()
                .position(|step| !step.inputs.iter().flatten().any(|&from| waits(from)))
                .expect("a graph holds no ring");
            let step = left.swap_remove(next);
            self.follow(step, order.gathered, &mut results);
        }
        results
    }

    /// Bring one node's plate up to date, all it reads being so.
    fn follow(&mut self, step: &Step, gathered: Gathered, results: &mut Results) {
        let Step { id, kind, knob, .. } = *step;
        let sources = step
            .inputs
            .map(|from| self.kept.iter().find(|kept| Some(kept.id) == from));
        let from = Origin {
            kind,
            knob,
            seconds: match kind {
                Kind::Stack(filter) => gathered.seconds(filter),
                _ => 0,
            },
            read: sources.map(|kept| kept.map(|kept| kept.revision)),
        };
        let place = self.kept.iter().position(|kept| kept.id == id);
        if place.is_some_and(|place| self.kept[place].from == from) {
            return;
        }
        let read = sources.map(|kept| kept?.plate.as_ref());
        let plate = match kind {
            Kind::Stack(filter) => self.sky.stack(filter, from.seconds),
            Kind::Combine => {
                let [luminance, colors @ ..] = read;
                Plate::combine(luminance, colors, knob)
            }
            Kind::Flatten => read[0].map(|plate| plate.flatten(knob)),
            Kind::Denoise => read[0].map(|plate| plate.denoise(knob)),
            Kind::Sharpen => read[0].map(|plate| plate.sharpen(knob)),
            Kind::Stretch => read[0].map(|plate| plate.stretch(knob)),
            Kind::Out => read[0].cloned(),
        };
        // Out is read closely, the others at a glance.
        let side = if kind == Kind::Out { 1 } else { 2 };
        let image = plate.as_ref().map(|plate| plate.image(side));
        self.made += 1;
        if kind == Kind::Out {
            results.finished = Some(Finished {
                revision: self.made,
                plate: plate.clone(),
            });
        }
        let kept = Kept {
            id,
            from,
            revision: self.made,
            plate,
        };
        match place {
            Some(place) => self.kept[place] = kept,
            None => self.kept.push(kept),
        }
        results.pictures.push(Made { id, image });
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::night::Gathered;
    use crate::process::graph::{Graph, Input, Kind, NodeId};
    use crate::process::lab::{Lab, Made, Order};
    use crate::process::plate::SIZE;
    use crate::settings::config::Filter;

    fn order(graph: &Graph, gathered: [u32; 4]) -> Order {
        Order {
            steps: graph.nodes().iter().map(|node| node.step).collect(),
            gathered: Gathered::of(gathered),
        }
    }

    fn find(graph: &Graph, kind: Kind) -> NodeId {
        let node = graph.nodes().iter().find(|node| node.step.kind == kind);
        node.unwrap().step.id
    }

    /// The kinds that got a new picture, by the graph's order.
    fn redone(graph: &Graph, pictures: &[Made]) -> Vec<Kind> {
        let nodes = graph.nodes().iter().map(|node| node.step);
        nodes
            .filter(|step| pictures.iter().any(|picture| picture.id == step.id))
            .map(|step| step.kind)
            .collect()
    }

    /// A change is worked out in what it reaches alone: a filter's light in its stack and after, a
    /// knob from its node on, a move and a second order of the same in nothing; and a node that
    /// comes off shows nothing.
    #[test]
    fn only_what_a_change_reaches_is_worked_out() {
        let mut lab = Lab::new();
        let mut graph = Graph::default();
        let first = lab.work(&order(&graph, [600, 600, 0, 0])).pictures;
        assert_eq!(first.len(), graph.nodes().len());
        for picture in &first {
            let kind = graph.node(picture.id).unwrap().step.kind;
            let dark = matches!(kind, Kind::Stack(Filter::Green | Filter::Blue));
            assert_eq!(picture.image.is_none(), dark, "{kind:?}");
            if let Some(image) = &picture.image {
                let side = if kind == Kind::Out { 1 } else { 2 };
                assert_eq!(image.size(), SIZE / side, "{kind:?}");
            }
        }
        let same = lab.work(&order(&graph, [600, 600, 0, 0]));
        assert!(same.pictures.is_empty());
        assert!(same.finished.is_none());

        let after = [
            Kind::Combine,
            Kind::Flatten,
            Kind::Denoise,
            Kind::Stretch,
            Kind::Out,
        ];
        let made = lab.work(&order(&graph, [600, 600, 180, 0]));
        let mut want = vec![Kind::Stack(Filter::Green)];
        want.extend(after);
        assert_eq!(redone(&graph, &made.pictures), want);
        let finished = made.finished.unwrap();

        let stretch = find(&graph, Kind::Stretch);
        graph.node_mut(stretch).unwrap().step.knob = 0.9;
        graph.node_mut(stretch).unwrap().at = Vec2::ZERO;
        let made = lab.work(&order(&graph, [600, 600, 180, 0]));
        assert_eq!(redone(&graph, &made.pictures), [Kind::Stretch, Kind::Out]);
        let brighter = made.finished.unwrap();
        assert_ne!(brighter.revision, finished.revision);
        assert!(brighter.plate.is_some());
        let same = brighter.plate == finished.plate;
        assert!(!same, "the plate follows the knob");

        let out = graph.out().step.id;
        graph.disconnect(Input { node: out, slot: 0 });
        let made = lab.work(&order(&graph, [600, 600, 180, 0]));
        assert_eq!(redone(&graph, &made.pictures), [Kind::Out]);
        assert!(made.pictures[0].image.is_none());
        assert!(made.finished.unwrap().plate.is_none());
    }

    /// What a run of changes leaves is what a new lab makes of the last one.
    #[test]
    fn kept_plates_equal_new_ones() {
        let mut graph = Graph::default();
        let mut lab = Lab::new();
        lab.work(&order(&graph, [300, 0, 0, 0]));
        let denoise = find(&graph, Kind::Denoise);
        graph.node_mut(denoise).unwrap().step.knob = 0.1;
        lab.work(&order(&graph, [900, 180, 0, 0]));
        let first = graph.nodes()[0].step.id;
        graph.raise(first);
        graph.remove(find(&graph, Kind::Flatten));
        let last = order(&graph, [900, 180, 180, 0]);
        lab.work(&last);
        let mut anew = Lab::new();
        anew.work(&last);
        assert_eq!(lab.kept.len(), graph.nodes().len());
        for kept in &lab.kept {
            let other = anew.kept.iter().find(|other| other.id == kept.id).unwrap();
            assert!(kept.plate == other.plate, "{:?}", kept.from.kind);
        }
    }
}
