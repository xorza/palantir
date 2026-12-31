//! [`Lab`]: works a graph out, and keeps each node's plate for as long as what made it stands.

use palantir::Image;

use crate::graph::{INPUTS_MAX, Kind, NodeId, Step};
use crate::night::Gathered;
use crate::pictures::Subject;
use crate::pictures::plate::Plate;
use crate::pictures::print::{self, Print, TONES, Tones};
use crate::pictures::sky::Sky;
use crate::recipe::{Preset, Recipe};

/// How many of a plate's texels in a row stand in one of a node's small picture.
const GLANCE: u32 = 4;

/// What the pictures are worked out from: all the lab reads, so its thread shares no state with the
/// app.
#[derive(Clone, Debug)]
pub(super) struct Order {
    /// Which order it is; its [`Results`] carry it back.
    pub(super) number: u64,
    /// The graph's, in any order, Out among them. None reads itself, straight or through others.
    pub(super) steps: Vec<Step>,
    pub(super) gathered: Gathered,
    pub(super) recipe: Recipe,
}

/// A new picture; `None` where there is nothing to show, as a stack of no frames has not.
#[derive(Clone, Debug)]
pub(super) struct Made {
    pub(super) of: Subject,
    pub(super) image: Option<Image>,
}

/// What an order gave.
#[derive(Debug)]
pub(super) struct Results {
    pub(super) number: u64,
    /// One for each subject whose picture is new.
    pub(super) pictures: Vec<Made>,
    /// Of the print, new or not.
    pub(super) tones: Tones,
}

#[derive(Debug)]
pub(super) struct Lab {
    sky: Sky,
    kept: Vec<Kept>,
    /// Counts the plates made.
    made: u64,
    printed: Option<Printed>,
    tones: Tones,
}

/// What the last print was made of: the revision of Out's plate, and the recipe.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Printed {
    out: u64,
    recipe: Recipe,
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
            printed: None,
            tones: [[0; TONES]; 3],
        }
    }

    /// Work out what `order` changes, each node after what it reads, and give the picture of each
    /// node whose plate is new, and the print where Out's plate or the recipe is.
    pub(super) fn work(&mut self, order: &Order) -> Results {
        self.kept
            .retain(|kept| order.steps.iter().any(|step| step.id == kept.id));
        let mut pictures = Vec::new();
        let mut left: Vec<&Step> = order.steps.iter().collect();
        while !left.is_empty() {
            let waits = |id: NodeId| left.iter().any(|step| step.id == id);
            let next = left
                .iter()
                .position(|step| !step.inputs.iter().flatten().any(|&from| waits(from)))
                .expect("a graph holds no ring");
            let step = left.swap_remove(next);
            self.follow(step, order.gathered, &mut pictures);
        }
        self.print(&order.recipe, &mut pictures);
        Results {
            number: order.number,
            pictures,
            tones: self.tones,
        }
    }

    /// Develop Out's plate by `recipe`, unless the last print is of both, and a new plate by each
    /// preset too.
    fn print(&mut self, recipe: &Recipe, pictures: &mut Vec<Made>) {
        let out = self.kept.iter().find(|kept| kept.from.kind == Kind::Out);
        let out = out.expect("a graph always holds Out");
        let printed = Some(Printed {
            out: out.revision,
            recipe: *recipe,
        });
        if self.printed == printed {
            return;
        }
        if self.printed.is_none_or(|last| last.out != out.revision) {
            for preset in Preset::ALL {
                let plate = out.plate.as_ref();
                pictures.push(Made {
                    of: Subject::Preset(preset),
                    image: plate.map(|plate| print::thumbnail(plate, &preset.recipe())),
                });
            }
        }
        self.printed = printed;
        let print = out.plate.as_ref().map(|plate| Print::of(plate, recipe));
        self.tones = print.as_ref().map_or([[0; TONES]; 3], |print| print.tones);
        pictures.push(Made {
            of: Subject::Print,
            image: print.map(|print| print.image),
        });
    }

    /// Bring one node's plate up to date, all it reads being so.
    fn follow(&mut self, step: &Step, gathered: Gathered, pictures: &mut Vec<Made>) {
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
        let side = if kind == Kind::Out { 1 } else { GLANCE };
        let image = plate.as_ref().map(|plate| plate.image(side));
        self.made += 1;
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
        pictures.push(Made {
            of: Subject::Node(id),
            image,
        });
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::graph::{Graph, Input, Kind, NodeId};
    use crate::night::Gathered;
    use crate::pictures::Subject;
    use crate::pictures::lab::{GLANCE, Lab, Made, Order, Results};
    use crate::pictures::plate::SIZE;
    use crate::plan::Filter;
    use crate::recipe::{Preset, Recipe};

    fn order(graph: &Graph, gathered: [u32; 4]) -> Order {
        Order {
            number: 1,
            steps: graph.nodes().iter().map(|node| node.step).collect(),
            gathered: Gathered::of(gathered),
            recipe: Recipe::default(),
        }
    }

    fn find(graph: &Graph, kind: Kind) -> NodeId {
        let node = graph.nodes().iter().find(|node| node.step.kind == kind);
        node.unwrap().step.id
    }

    /// The kinds that got a new picture, by the graph's order, and whether the print did.
    fn redone(graph: &Graph, results: &Results) -> (Vec<Kind>, bool) {
        let is_new = |of| results.pictures.iter().any(|picture| picture.of == of);
        let nodes = graph.nodes().iter().map(|node| node.step);
        let kinds = nodes
            .filter(|step| is_new(Subject::Node(step.id)))
            .map(|step| step.kind)
            .collect();
        (kinds, is_new(Subject::Print))
    }

    /// A change is worked out in what it reaches alone: a filter's light in its stack and after, a
    /// knob from its node on, a recipe in the print, a move and a second order of the same in
    /// nothing; and a node that comes off shows nothing.
    #[test]
    fn only_what_a_change_reaches_is_worked_out() {
        let mut lab = Lab::new();
        let mut graph = Graph::default();
        let first = lab.work(&order(&graph, [600, 600, 0, 0])).pictures;
        assert_eq!(first.len(), graph.nodes().len() + 1 + Preset::ALL.len());
        for Made { of, image } in &first {
            let (dark, side) = match *of {
                Subject::Node(id) => match graph.node(id).unwrap().step.kind {
                    Kind::Stack(Filter::Green | Filter::Blue) => (true, GLANCE),
                    Kind::Out => (false, 1),
                    _ => (false, GLANCE),
                },
                Subject::Print => (false, 1),
                Subject::Preset(_) => (false, 8),
            };
            assert_eq!(image.is_none(), dark, "{of:?}");
            if let Some(image) = image {
                assert_eq!(image.size(), SIZE / side, "{of:?}");
            }
        }
        let same = lab.work(&order(&graph, [600, 600, 0, 0]));
        assert!(same.pictures.is_empty());

        let made = lab.work(&order(&graph, [600, 600, 180, 0]));
        let after = vec![
            Kind::Stack(Filter::Green),
            Kind::Combine,
            Kind::Flatten,
            Kind::Denoise,
            Kind::Stretch,
            Kind::Out,
        ];
        assert_eq!(redone(&graph, &made), (after, true));

        let stretch = find(&graph, Kind::Stretch);
        graph.node_mut(stretch).unwrap().step.knob = 0.9;
        graph.node_mut(stretch).unwrap().at = Vec2::ZERO;
        let brighter = lab.work(&order(&graph, [600, 600, 180, 0]));
        let after = vec![Kind::Stretch, Kind::Out];
        assert_eq!(redone(&graph, &brighter), (after, true));
        assert_ne!(brighter.tones, made.tones, "the print follows the knob");

        let mut silver = order(&graph, [600, 600, 180, 0]);
        silver.recipe.saturation = -1.0;
        let silver = lab.work(&silver);
        assert_eq!(redone(&graph, &silver), (vec![], true));
        assert_eq!(silver.pictures.len(), 1, "the presets stand");
        assert_eq!(silver.tones[0], silver.tones[2], "no color is left");
        assert_ne!(silver.tones, brighter.tones);

        let out = graph.out().step.id;
        graph.disconnect(Input { node: out, slot: 0 });
        let made = lab.work(&order(&graph, [600, 600, 180, 0]));
        assert_eq!(redone(&graph, &made), (vec![Kind::Out], true));
        assert!(made.pictures.iter().all(|made| made.image.is_none()));
        assert_eq!(made.tones, [[0; _]; 3]);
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
