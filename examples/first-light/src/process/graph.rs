//! [`Graph`]: the steps that make a picture of the night's frames, and what each reads.

use palantir::glam::Vec2;

use crate::settings::config::Filter;

/// A node, for as long as its graph lives: an id is never given twice.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NodeId(u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// The mean of a filter's frames.
    Stack(Filter),
    /// One picture of a luminance and three colors.
    Combine,
    /// Takes the sky's glow off.
    Flatten,
    Denoise,
    Sharpen,
    /// Lifts what is dark.
    Stretch,
    /// The picture the graph makes. A graph has one, always.
    Out,
}

/// The most inputs a node has.
pub(super) const INPUTS_MAX: usize = 4;

impl Kind {
    pub(super) const ADDABLE: [Self; 9] = [
        Self::Stack(Filter::Luminance),
        Self::Stack(Filter::Red),
        Self::Stack(Filter::Green),
        Self::Stack(Filter::Blue),
        Self::Combine,
        Self::Flatten,
        Self::Denoise,
        Self::Sharpen,
        Self::Stretch,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Stack(Filter::Luminance) => "Luminance stack",
            Self::Stack(Filter::Red) => "Red stack",
            Self::Stack(Filter::Green) => "Green stack",
            Self::Stack(Filter::Blue) => "Blue stack",
            Self::Combine => "Combine",
            Self::Flatten => "Flatten",
            Self::Denoise => "Denoise",
            Self::Sharpen => "Sharpen",
            Self::Stretch => "Stretch",
            Self::Out => "Out",
        }
    }

    /// The names of what it reads; the only input of a node goes without one.
    pub(super) const fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::Stack(_) => &[],
            Self::Combine => &["L", "R", "G", "B"],
            Self::Flatten | Self::Denoise | Self::Sharpen | Self::Stretch | Self::Out => &[""],
        }
    }

    pub(super) const fn knob(self) -> Option<Knob> {
        let (name, start) = match self {
            Self::Stack(_) | Self::Out => return None,
            Self::Combine => ("Color", 1.0),
            Self::Flatten => ("Glow taken", 1.0),
            Self::Denoise => ("Strength", 0.4),
            Self::Sharpen => ("Strength", 0.3),
            Self::Stretch => ("Lift", 0.5),
        };
        Some(Knob { name, start })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Knob {
    pub(super) name: &'static str,
    /// Where it stands on a new node.
    pub(super) start: f32,
}

/// What a node does, to what: all that its picture hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub(super) id: NodeId,
    pub(super) kind: Kind,
    /// 0 to 1, for a kind that has one.
    pub(super) knob: f32,
    /// What each input reads. An input holds one source, so no two wires can end in it.
    pub(super) inputs: [Option<NodeId>; INPUTS_MAX],
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Node {
    pub(super) step: Step,
    /// Its top-left corner on the board.
    pub(super) at: Vec2,
}

/// One input of a node.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Input {
    pub(super) node: NodeId,
    pub(super) slot: usize,
}

/// Its nodes stand in the order they are drawn in, the last on top, and never read each other in a
/// ring: [`Graph::connect`] refuses the wire that would close one.
#[derive(Debug)]
pub(super) struct Graph {
    nodes: Vec<Node>,
    given: u32,
}

impl Default for Graph {
    /// Each filter's stack, combined, its glow and its grain taken off, and stretched.
    fn default() -> Self {
        let mut graph = Self {
            nodes: Vec::with_capacity(Self::NODES_MAX),
            given: 0,
        };
        let mut add =
            |kind, x: f32, y: f32| graph.add(kind, Vec2::new(x, y)).expect("under the most");
        let stacks = [
            add(Kind::Stack(Filter::Luminance), 400.0, 420.0),
            add(Kind::Stack(Filter::Red), 400.0, 610.0),
            add(Kind::Stack(Filter::Green), 400.0, 800.0),
            add(Kind::Stack(Filter::Blue), 400.0, 990.0),
        ];
        let combine = add(Kind::Combine, 650.0, 696.0);
        let flatten = add(Kind::Flatten, 890.0, 696.0);
        let denoise = add(Kind::Denoise, 1130.0, 696.0);
        let stretch = add(Kind::Stretch, 1370.0, 696.0);
        let out = add(Kind::Out, 1610.0, 600.0);
        for (slot, from) in stacks.into_iter().enumerate() {
            let node = combine;
            assert!(graph.connect(from, Input { node, slot }));
        }
        for (from, node) in [
            (combine, flatten),
            (flatten, denoise),
            (denoise, stretch),
            (stretch, out),
        ] {
            assert!(graph.connect(from, Input { node, slot: 0 }));
        }
        graph
    }
}

impl Graph {
    /// Bounds the plates the thread keeps, one a node, under 50 MiB.
    pub(super) const NODES_MAX: usize = 16;

    pub(super) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub(super) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.step.id == id)
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.step.id == id)
    }

    /// A new node, or `None` where the graph is full.
    pub(super) fn add(&mut self, kind: Kind, at: Vec2) -> Option<NodeId> {
        if self.nodes.len() == Self::NODES_MAX {
            return None;
        }
        let id = NodeId(self.given);
        self.given += 1;
        self.nodes.push(Node {
            step: Step {
                id,
                kind,
                knob: kind.knob().map_or(0.0, |knob| knob.start),
                inputs: [None; INPUTS_MAX],
            },
            at,
        });
        Some(id)
    }

    /// Take `id` away with every wire to it; Out stays.
    pub(super) fn remove(&mut self, id: NodeId) {
        if self.node(id).is_none_or(|node| node.step.kind == Kind::Out) {
            return;
        }
        self.nodes.retain(|node| node.step.id != id);
        for input in self.nodes.iter_mut().flat_map(|node| &mut node.step.inputs) {
            input.take_if(|from| *from == id);
        }
    }

    /// Draw `id` over the others.
    pub(super) fn raise(&mut self, id: NodeId) {
        if let Some(idx) = self.nodes.iter().position(|node| node.step.id == id) {
            self.nodes[idx..].rotate_left(1);
        }
    }

    /// Let `input` read `from`, in place of what it read; whether it does. A wire that would let a
    /// node read itself, straight or through others, is refused.
    pub(super) fn connect(&mut self, from: NodeId, input: Input) -> bool {
        if from == input.node || self.reads(from, input.node) {
            return false;
        }
        let Some(node) = self.node_mut(input.node) else {
            return false;
        };
        node.step.inputs[input.slot] = Some(from);
        true
    }

    /// Take the wire off `input` and say what it read.
    pub(super) fn disconnect(&mut self, input: Input) -> Option<NodeId> {
        self.node_mut(input.node)?.step.inputs[input.slot].take()
    }

    /// Whether `reader` reads `source`, straight or through others.
    fn reads(&self, reader: NodeId, source: NodeId) -> bool {
        // Each round adds the nodes that read one already known, so a round that adds none is the
        // last, and there are no more rounds than nodes.
        const { assert!(Self::NODES_MAX <= u32::BITS as usize) };
        let mut downstream = 0_u32;
        loop {
            let before = downstream;
            for (idx, node) in self.nodes.iter().enumerate() {
                let reached = node.step.inputs.iter().flatten().any(|&from| {
                    from == source
                        || self
                            .idx(from)
                            .is_some_and(|from| downstream & (1 << from) != 0)
                });
                downstream |= u32::from(reached) << idx;
            }
            if downstream == before {
                let reader = self.idx(reader);
                return reader.is_some_and(|reader| downstream & (1 << reader) != 0);
            }
        }
    }

    fn idx(&self, id: NodeId) -> Option<usize> {
        self.nodes.iter().position(|node| node.step.id == id)
    }
}

#[cfg(test)]
mod test_internals {
    use crate::process::graph::{Graph, Kind, Node};

    impl Graph {
        /// The node of the picture it makes.
        pub(crate) fn out(&self) -> &Node {
            self.nodes
                .iter()
                .find(|node| node.step.kind == Kind::Out)
                .expect("a graph keeps its Out")
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::process::graph::{Graph, INPUTS_MAX, Input, Kind, NodeId};

    fn chain() -> (Graph, [NodeId; 3]) {
        let mut graph = Graph::default();
        let ids = [Kind::Stretch, Kind::Denoise, Kind::Combine]
            .map(|kind| graph.add(kind, Vec2::ZERO).unwrap());
        (graph, ids)
    }

    /// A wire that would close a ring is refused, straight or through others, and leaves the input
    /// as it was; any other takes the place of the one before it.
    #[test]
    fn no_wire_closes_a_ring() {
        let (mut graph, [stretch, denoise, combine]) = chain();
        let input = |node, slot| Input { node, slot };
        assert!(graph.connect(stretch, input(denoise, 0)));
        assert!(graph.connect(denoise, input(combine, 0)));
        assert!(graph.connect(denoise, input(combine, 1)));
        for (from, to) in [
            (stretch, stretch),
            (denoise, stretch),
            (combine, stretch),
            (combine, denoise),
        ] {
            let before = graph.node(to).unwrap().step.inputs;
            assert!(!graph.connect(from, input(to, 0)));
            assert_eq!(graph.node(to).unwrap().step.inputs, before);
        }
        assert!(
            graph.connect(stretch, input(combine, 0)),
            "another way there"
        );
        assert_eq!(
            graph.node(combine).unwrap().step.inputs[..2],
            [Some(stretch), Some(denoise)]
        );
        assert_eq!(graph.disconnect(input(combine, 0)), Some(stretch));
        assert_eq!(graph.disconnect(input(combine, 0)), None);
    }

    /// A node goes with its wires, Out not at all, and a full graph takes no more.
    #[test]
    fn a_node_goes_with_its_wires() {
        let (mut graph, [stretch, denoise, _]) = chain();
        assert!(graph.connect(
            stretch,
            Input {
                node: denoise,
                slot: 0
            }
        ));
        graph.remove(stretch);
        assert!(graph.node(stretch).is_none());
        assert_eq!(graph.node(denoise).unwrap().step.inputs, [None; INPUTS_MAX]);
        let out = graph.out().step.id;
        graph.remove(out);
        assert!(graph.node(out).is_some());
        while graph.add(Kind::Sharpen, Vec2::ZERO).is_some() {}
        assert_eq!(graph.nodes().len(), Graph::NODES_MAX);
    }
}
