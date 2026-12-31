//! [`Graph`]: the steps that make a picture of the night's frames, and what each reads.

use palantir::Size;
use palantir::glam::Vec2;

use crate::plan::Filter;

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

/// The lift Stretch opens with, which the picture was made for.
pub(crate) const LIFT: f32 = 0.5;

/// The room nodes lie in.
pub(crate) const BOARD: Size = Size::new(3200.0, 1700.0);
/// From one column of nodes to the next.
pub(crate) const COLUMN: f32 = 234.0;
pub(crate) const CARD_W: f32 = 186.0;
/// Of a card's picture, over its foot.
pub(crate) const PICTURE_H: f32 = 124.0;

/// The most inputs a node has.
pub(crate) const INPUTS_MAX: usize = 4;

impl Kind {
    pub(crate) const ADDABLE: [Self; 9] = [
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
    /// The ones that make one picture of one, and so fit on a wire.
    pub(crate) const STEPS: [Self; 4] =
        [Self::Flatten, Self::Denoise, Self::Sharpen, Self::Stretch];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Stack(Filter::Luminance) => "Luminance",
            Self::Stack(Filter::Red) => "Red",
            Self::Stack(Filter::Green) => "Green",
            Self::Stack(Filter::Blue) => "Blue",
            Self::Combine => "Combine",
            Self::Flatten => "Flatten",
            Self::Denoise => "Denoise",
            Self::Sharpen => "Sharpen",
            Self::Stretch => "Stretch",
            Self::Out => "Picture",
        }
    }

    /// The size of its card.
    pub(crate) const fn card(self) -> Size {
        let foot = match self {
            Self::Stack(_) => 34.0,
            Self::Out => 58.0,
            _ => 90.0,
        };
        Size::new(CARD_W, PICTURE_H + foot)
    }

    /// The nearest place to `at` where its whole card lies on the board.
    fn on_board(self, at: Vec2) -> Vec2 {
        let card = self.card();
        at.clamp(Vec2::ZERO, Vec2::new(BOARD.w - card.w, BOARD.h - card.h))
    }

    /// The names of what it reads; the only input of a node goes without one.
    pub(crate) const fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::Stack(_) => &[],
            Self::Combine => &["L", "R", "G", "B"],
            Self::Flatten | Self::Denoise | Self::Sharpen | Self::Stretch | Self::Out => &[""],
        }
    }

    pub(crate) const fn knob(self) -> Option<Knob> {
        let (name, start) = match self {
            Self::Stack(_) | Self::Out => return None,
            Self::Combine => ("Color", 1.0),
            Self::Flatten => ("Glow taken", 1.0),
            Self::Denoise => ("Strength", 0.4),
            Self::Sharpen => ("Strength", 0.3),
            Self::Stretch => ("Lift", LIFT),
        };
        Some(Knob { name, start })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Knob {
    pub(crate) name: &'static str,
    /// Where it stands on a new node.
    pub(crate) start: f32,
}

/// What a node does, to what: all that its picture hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    pub(crate) id: NodeId,
    pub(crate) kind: Kind,
    /// 0 to 1, for a kind that has one.
    pub(crate) knob: f32,
    /// What each input reads. An input holds one source, so no two wires can end in it.
    pub(crate) inputs: [Option<NodeId>; INPUTS_MAX],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub(crate) step: Step,
    /// Its top-left corner on the board.
    pub(crate) at: Vec2,
}

/// One input of a node.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Input {
    pub(crate) node: NodeId,
    pub(crate) slot: usize,
}

/// Its nodes stand in the order they are drawn in, the last on top, and never read each other in a
/// ring: [`Graph::connect`] refuses the wire that would close one.
#[derive(Debug)]
pub(crate) struct Graph {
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
        let mut add = |kind, column: f32, y: f32| {
            let at = Vec2::new(700.0 + COLUMN * column, y);
            graph.add(kind, at).expect("under the most")
        };
        let stacks = [
            add(Kind::Stack(Filter::Luminance), 0.0, 400.0),
            add(Kind::Stack(Filter::Red), 0.0, 568.0),
            add(Kind::Stack(Filter::Green), 0.0, 736.0),
            add(Kind::Stack(Filter::Blue), 0.0, 904.0),
        ];
        let middle = 652.0;
        let combine = add(Kind::Combine, 1.0, middle);
        let flatten = add(Kind::Flatten, 2.0, middle);
        let denoise = add(Kind::Denoise, 3.0, middle);
        let stretch = add(Kind::Stretch, 4.0, middle);
        let out = add(Kind::Out, 5.0, middle);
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
    /// Bounds the plates the thread keeps, one a node of 11 MiB at most, under 140 MiB.
    pub(crate) const NODES_MAX: usize = 12;

    pub(crate) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub(crate) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.step.id == id)
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.step.id == id)
    }

    /// Lay the node `id` at `at`, or as near as the board lets it.
    pub(crate) fn place(&mut self, id: NodeId, at: Vec2) {
        if let Some(node) = self.node_mut(id) {
            node.at = node.step.kind.on_board(at);
        }
    }

    /// A new node, or `None` where the graph is full.
    pub(crate) fn add(&mut self, kind: Kind, at: Vec2) -> Option<NodeId> {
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
            at: kind.on_board(at),
        });
        Some(id)
    }

    /// Put a new step of `kind` on the wire that ends in `input`, and move what stands in its way on
    /// by a column.
    pub(crate) fn splice(&mut self, kind: Kind, input: Input) -> Option<NodeId> {
        let to = self.node(input.node)?.at;
        let from = self.node(input.node)?.step.inputs[input.slot]?;
        let source = self.node(from)?.at;
        let short = (source.x + 2.0 * COLUMN - to.x).max(0.0);
        let id = self.add(kind, Vec2::new(to.x + short - COLUMN, source.y))?;
        for node in &mut self.nodes {
            if node.step.id != id && node.at.x >= to.x {
                node.at = node.step.kind.on_board(node.at + Vec2::new(short, 0.0));
            }
        }
        self.connect(from, Input { node: id, slot: 0 });
        self.connect(id, input);
        Some(id)
    }

    /// Take `id` away; Out stays. What read a step now reads what the step did, and a wire to any other
    /// node goes with it.
    pub(crate) fn remove(&mut self, id: NodeId) {
        let Some(Node { step, .. }) = self.node(id) else {
            return;
        };
        if step.kind == Kind::Out {
            return;
        }
        let read = step.inputs[0].filter(|_| step.kind.inputs().len() == 1);
        self.nodes.retain(|node| node.step.id != id);
        for input in self.nodes.iter_mut().flat_map(|node| &mut node.step.inputs) {
            if *input == Some(id) {
                *input = read;
            }
        }
    }

    /// Draw `id` over the others.
    pub(crate) fn raise(&mut self, id: NodeId) {
        if let Some(idx) = self.nodes.iter().position(|node| node.step.id == id) {
            self.nodes[idx..].rotate_left(1);
        }
    }

    /// Let `input` read `from`, in place of what it read; whether it does. Refused is a wire that would
    /// let a node read itself, straight or through others, and one from Out or from a node that is
    /// gone, as it may be while its wire hangs on the pointer.
    pub(crate) fn connect(&mut self, from: NodeId, input: Input) -> bool {
        let source = self.node(from);
        let has_output = source.is_some_and(|node| node.step.kind != Kind::Out);
        if !has_output || from == input.node || self.reads(from, input.node) {
            return false;
        }
        let Some(node) = self.node_mut(input.node) else {
            return false;
        };
        node.step.inputs[input.slot] = Some(from);
        true
    }

    /// Take the wire off `input` and say what it read.
    pub(crate) fn disconnect(&mut self, input: Input) -> Option<NodeId> {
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

    /// The node of the picture it makes.
    pub(crate) fn out(&self) -> &Node {
        self.nodes
            .iter()
            .find(|node| node.step.kind == Kind::Out)
            .expect("a graph keeps its Out")
    }

    fn idx(&self, id: NodeId) -> Option<usize> {
        self.nodes.iter().position(|node| node.step.id == id)
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::graph::{BOARD, COLUMN, Graph, Input, Kind, NodeId};
    use crate::plan::Filter;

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
        let (mut graph, [stretch, denoise, combine]) = chain();
        let input = |node| Input { node, slot: 0 };
        assert!(graph.connect(stretch, input(denoise)));
        assert!(graph.connect(denoise, input(combine)));
        let read = |graph: &Graph, node| graph.node(node).unwrap().step.inputs[0];
        graph.remove(denoise);
        assert!(graph.node(denoise).is_none());
        assert_eq!(read(&graph, combine), Some(stretch), "over the gap");
        let out = graph.out().step.id;
        assert!(graph.connect(combine, input(out)));
        graph.remove(combine);
        assert_eq!(read(&graph, out), None, "it read four");
        graph.remove(out);
        assert!(graph.node(out).is_some());
        while graph.add(Kind::Sharpen, Vec2::ZERO).is_some() {}
        assert_eq!(graph.nodes().len(), Graph::NODES_MAX);
        assert_eq!(graph.splice(Kind::Sharpen, input(out)), None);
    }

    /// Between neighbors a new step pushes the reader and all right of it one column on; where one has
    /// gone from, the next takes its place and pushes none. An input that reads nothing has no wire.
    #[test]
    fn a_step_lands_on_a_wire() {
        let mut graph = Graph::default();
        let id = |graph: &Graph, kind| {
            let nodes = graph.nodes().iter();
            nodes
                .map(|node| node.step)
                .find(|step| step.kind == kind)
                .unwrap()
                .id
        };
        let [denoise, stretch, out] =
            [Kind::Denoise, Kind::Stretch, Kind::Out].map(|kind| id(&graph, kind));
        let columns = |graph: &Graph| {
            [denoise, stretch, out].map(|id| (graph.node(id).unwrap().at.x - 700.0) / COLUMN)
        };
        assert_eq!(columns(&graph), [3.0, 4.0, 5.0]);
        let input = Input {
            node: stretch,
            slot: 0,
        };
        for _ in 0..2 {
            let sharpen = graph.splice(Kind::Sharpen, input).unwrap();
            assert_eq!(columns(&graph), [3.0, 5.0, 6.0]);
            let new = graph.node(sharpen).unwrap();
            assert_eq!(
                new.at,
                graph.node(denoise).unwrap().at + Vec2::new(COLUMN, 0.0)
            );
            assert_eq!(new.step.inputs[0], Some(denoise));
            assert_eq!(graph.node(stretch).unwrap().step.inputs[0], Some(sharpen));
            graph.remove(sharpen);
        }
        graph.disconnect(input);
        assert_eq!(graph.splice(Kind::Sharpen, input), None);
    }

    /// A wire starts at a node that is there and has an output, as one may go while its wire is pulled.
    #[test]
    fn a_wire_starts_at_an_output() {
        let (mut graph, [stretch, denoise, _]) = chain();
        let input = Input {
            node: stretch,
            slot: 0,
        };
        let out = graph.out().step.id;
        assert!(!graph.connect(out, input));
        graph.remove(denoise);
        assert!(!graph.connect(denoise, input));
        assert_eq!(graph.node(stretch).unwrap().step.inputs[0], None);
    }

    /// A step put in where there is room moves no card, one at the board's right edge included, and one
    /// put in at the edge stays on the board.
    #[test]
    fn a_step_put_in_stays_on_the_board() {
        let mut graph = Graph::default();
        let nodes = graph.nodes().iter();
        let [stretch, blue] = [Kind::Stretch, Kind::Stack(Filter::Blue)].map(|kind| {
            let node = nodes.clone().find(|node| node.step.kind == kind);
            node.unwrap().step.id
        });
        let out = graph.out().step.id;
        let edge = BOARD.w - 186.0;
        graph.place(out, Vec2::new(edge, 652.0));
        let into = |node| Input { node, slot: 0 };
        graph.splice(Kind::Sharpen, into(out)).unwrap();
        assert_eq!(graph.node(out).unwrap().at.x, edge);
        graph.place(stretch, Vec2::new(edge, 0.0));
        graph.place(blue, Vec2::new(edge, 1542.0));
        assert!(graph.connect(blue, into(stretch)));
        let new = graph.splice(Kind::Sharpen, into(stretch)).unwrap();
        let at = |node| graph.node(node).unwrap().at;
        assert_eq!(at(blue), Vec2::new(edge, 1542.0));
        assert_eq!(at(new), Vec2::new(edge, 1700.0 - 214.0));
    }
}
