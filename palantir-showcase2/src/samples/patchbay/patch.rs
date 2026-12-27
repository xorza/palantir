//! [`Patch`]: nodes, what each reads, and the signals that come out of them.

use std::f32::consts::{FRAC_PI_2, TAU};

use palantir::glam::Vec2;

/// The samples a signal is worked out at, over one turn of the patch's time.
pub(super) const SAMPLES: usize = 256;

/// A node, for as long as its patch lives: an id is never given twice.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct NodeId(u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Wave,
    Noise,
    Mix,
    Fold,
    /// What the monitor shows. A patch has one, always.
    Out,
}

impl Kind {
    pub(super) const ADDABLE: [Self; 4] = [Self::Wave, Self::Noise, Self::Mix, Self::Fold];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Wave => "Wave",
            Self::Noise => "Noise",
            Self::Mix => "Mix",
            Self::Fold => "Fold",
            Self::Out => "Out",
        }
    }

    /// The names of what it reads.
    pub(super) const fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::Wave => &["phase"],
            Self::Noise => &[],
            Self::Mix => &["a", "b"],
            Self::Fold | Self::Out => &["in"],
        }
    }

    /// The name of its knob.
    pub(super) const fn knob(self) -> &'static str {
        match self {
            Self::Wave => "Pitch",
            Self::Noise => "Grain",
            Self::Mix => "Balance",
            Self::Fold => "Drive",
            Self::Out => "Level",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Node {
    pub(super) id: NodeId,
    pub(super) kind: Kind,
    /// Its top-left corner on the board.
    pub(super) at: Vec2,
    /// 0 to 1.
    pub(super) knob: f32,
    /// What each input reads. An input holds one source, so no two wires can end in it.
    pub(super) inputs: [Option<NodeId>; 2],
}

/// One input of a node.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Input {
    pub(super) node: NodeId,
    pub(super) slot: usize,
}

/// Its nodes stand in the order they are drawn in, the last on top, and never read each other in a
/// ring: [`Patch::connect`] refuses the wire that would close one.
#[derive(Debug)]
pub(super) struct Patch {
    nodes: Vec<Node>,
    given: u32,
}

impl Default for Patch {
    /// Two waves, one shaken by noise, mixed and folded.
    fn default() -> Self {
        let mut patch = Self {
            nodes: Vec::with_capacity(Self::NODES_MAX),
            given: 0,
        };
        let mut add = |kind, x: f32, y: f32, knob: f32| {
            let id = patch.add(kind, Vec2::new(x, y)).expect("under the most");
            patch.node_mut(id).expect("just added").knob = knob;
            id
        };
        let slow = add(Kind::Wave, 940.0, 620.0, 0.1);
        let noise = add(Kind::Noise, 700.0, 800.0, 0.15);
        let quick = add(Kind::Wave, 940.0, 800.0, 0.55);
        let mix = add(Kind::Mix, 1180.0, 700.0, 0.35);
        let fold = add(Kind::Fold, 1420.0, 700.0, 0.4);
        let out = add(Kind::Out, 1660.0, 700.0, 0.8);
        for (from, node, slot) in [
            (noise, quick, 0),
            (slow, mix, 0),
            (quick, mix, 1),
            (mix, fold, 0),
            (fold, out, 0),
        ] {
            assert!(patch.connect(from, Input { node, slot }));
        }
        patch
    }
}

impl Patch {
    pub(super) const NODES_MAX: usize = 24;

    pub(super) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub(super) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|node| node.id == id)
    }

    /// The node the monitor shows.
    pub(super) fn out(&self) -> &Node {
        self.nodes
            .iter()
            .find(|node| node.kind == Kind::Out)
            .expect("a patch keeps its Out")
    }

    /// [`Self::out`], to change.
    pub(super) fn out_mut(&mut self) -> &mut Node {
        self.nodes
            .iter_mut()
            .find(|node| node.kind == Kind::Out)
            .expect("a patch keeps its Out")
    }

    /// A new node, or `None` where the patch is full.
    pub(super) fn add(&mut self, kind: Kind, at: Vec2) -> Option<NodeId> {
        if self.nodes.len() == Self::NODES_MAX {
            return None;
        }
        let id = NodeId(self.given);
        self.given += 1;
        self.nodes.push(Node {
            id,
            kind,
            at,
            knob: 0.3,
            inputs: [None; 2],
        });
        Some(id)
    }

    /// Take `id` away with every wire to it; Out stays.
    pub(super) fn remove(&mut self, id: NodeId) {
        if self.node(id).is_none_or(|node| node.kind == Kind::Out) {
            return;
        }
        self.nodes.retain(|node| node.id != id);
        for input in self.nodes.iter_mut().flat_map(|node| &mut node.inputs) {
            input.take_if(|from| *from == id);
        }
    }

    /// Draw `id` over the others.
    pub(super) fn raise(&mut self, id: NodeId) {
        if let Some(idx) = self.nodes.iter().position(|node| node.id == id) {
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
        node.inputs[input.slot] = Some(from);
        true
    }

    /// Take the wire off `input` and say what it read.
    pub(super) fn disconnect(&mut self, input: Input) -> Option<NodeId> {
        self.node_mut(input.node)?.inputs[input.slot].take()
    }

    /// Whether `reader` reads `source`, straight or through others.
    fn reads(&self, reader: NodeId, source: NodeId) -> bool {
        // Each round adds the nodes that read one already known, so a round that adds none is the
        // last, and there are no more rounds than nodes.
        let mut downstream = 0_u32;
        loop {
            let before = downstream;
            for (idx, node) in self.nodes.iter().enumerate() {
                let reached = node.inputs.iter().flatten().any(|&from| {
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
        self.nodes.iter().position(|node| node.id == id)
    }

    /// Every node's signal, [`SAMPLES`] a node in the order of [`Self::nodes`], each −1 to 1.
    pub(super) fn signals(&self, out: &mut Vec<f32>) {
        out.clear();
        out.resize(self.nodes.len() * SAMPLES, 0.0);
        // One bit a node: it is worked out once all it reads is.
        const { assert!(Self::NODES_MAX <= u32::BITS as usize) };
        let mut done = 0_u32;
        while done.count_ones() as usize != self.nodes.len() {
            let before = done;
            for (idx, node) in self.nodes.iter().enumerate() {
                let sources = node.inputs.map(|from| self.idx(from?));
                let ready = sources
                    .iter()
                    .flatten()
                    .all(|&from| done & (1 << from) != 0);
                if done & (1 << idx) != 0 || !ready {
                    continue;
                }
                for sample in 0..SAMPLES {
                    let read =
                        sources.map(|from| from.map_or(0.0, |from| out[from * SAMPLES + sample]));
                    let t = sample as f32 / (SAMPLES - 1) as f32;
                    out[idx * SAMPLES + sample] = node.signal(t, read);
                }
                done |= 1 << idx;
            }
            assert!(done != before, "a patch holds no ring");
        }
    }
}

impl Node {
    fn signal(&self, t: f32, [a, b]: [f32; 2]) -> f32 {
        let knob = self.knob;
        match self.kind {
            Kind::Wave => (TAU * ((1.0 + 11.0 * knob) * t + 0.35 * a)).sin(),
            Kind::Noise => {
                let at = (3.0 + 60.0 * knob) * t;
                let from = random(at.floor(), self.id);
                let to = random(at.floor() + 1.0, self.id);
                let k = at.fract();
                from + (to - from) * k * k * (3.0 - 2.0 * k)
            }
            Kind::Mix => a + (b - a) * knob,
            // Past its limit a signal turns back instead of being cut.
            Kind::Fold => (FRAC_PI_2 * (1.0 + 5.0 * knob) * a).sin(),
            Kind::Out => a * knob,
        }
    }
}

/// A value of −1 to 1 for a whole number of `at`, another one for each node.
fn random(at: f32, node: NodeId) -> f32 {
    let seed = (at as i32)
        .cast_unsigned()
        .wrapping_add(node.0.wrapping_mul(977));
    let mixed = (seed ^ 0x5bd1_e995).wrapping_mul(0x9e37_79b1);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x85eb_ca77);
    ((mixed ^ (mixed >> 13)) >> 8) as f32 / 8_388_608.0 - 1.0
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::samples::patchbay::patch::{Input, Kind, NodeId, Patch, SAMPLES};

    fn chain() -> (Patch, [NodeId; 3]) {
        let mut patch = Patch::default();
        let ids =
            [Kind::Wave, Kind::Fold, Kind::Mix].map(|kind| patch.add(kind, Vec2::ZERO).unwrap());
        (patch, ids)
    }

    /// A wire that would close a ring is refused, straight or through others, and leaves the input
    /// as it was; any other takes the place of the one before it.
    #[test]
    fn no_wire_closes_a_ring() {
        let (mut patch, [wave, fold, mix]) = chain();
        let input = |node, slot| Input { node, slot };
        assert!(patch.connect(wave, input(fold, 0)));
        assert!(patch.connect(fold, input(mix, 0)));
        assert!(patch.connect(fold, input(mix, 1)));
        for (from, to) in [(wave, wave), (fold, wave), (mix, wave), (mix, fold)] {
            let before = patch.node(to).unwrap().inputs;
            assert!(!patch.connect(from, input(to, 0)));
            assert_eq!(patch.node(to).unwrap().inputs, before);
        }
        assert!(patch.connect(wave, input(mix, 0)), "another way there");
        assert_eq!(patch.node(mix).unwrap().inputs, [Some(wave), Some(fold)]);
        assert_eq!(patch.disconnect(input(mix, 0)), Some(wave));
        assert_eq!(patch.disconnect(input(mix, 0)), None);
    }

    /// A node goes with its wires, Out not at all, and a full patch takes no more.
    #[test]
    fn a_node_goes_with_its_wires() {
        let (mut patch, [wave, fold, _]) = chain();
        assert!(patch.connect(
            wave,
            Input {
                node: fold,
                slot: 0
            }
        ));
        patch.remove(wave);
        assert!(patch.node(wave).is_none());
        assert_eq!(patch.node(fold).unwrap().inputs, [None; 2]);
        let out = patch.out_mut().id;
        patch.remove(out);
        assert!(patch.node(out).is_some());
        while patch.add(Kind::Noise, Vec2::ZERO).is_some() {}
        assert_eq!(patch.nodes().len(), Patch::NODES_MAX);
    }

    /// A signal does not depend on the order the nodes stand in, stays within −1 to 1, and Out's is
    /// what it reads times its level.
    #[test]
    fn signals_follow_the_wires() {
        let mut patch = Patch::default();
        let mut signals = Vec::new();
        let out_of = |patch: &Patch, signals: &[f32], kind| {
            let idx = patch
                .nodes()
                .iter()
                .rposition(|node| node.kind == kind)
                .unwrap();
            signals[idx * SAMPLES..][..SAMPLES].to_vec()
        };
        patch.signals(&mut signals);
        assert!(signals.iter().all(|value| value.abs() <= 1.0));
        let (fold, before) = (
            out_of(&patch, &signals, Kind::Fold),
            out_of(&patch, &signals, Kind::Out),
        );
        let level = patch.out_mut().knob;
        for (fold, out) in fold.iter().zip(&before) {
            assert_eq!(fold * level, *out);
        }
        assert!(before.iter().any(|value| value.abs() > 0.1));
        let first = patch.nodes()[0].id;
        patch.raise(first);
        assert_eq!(patch.nodes().last().unwrap().id, first);
        patch.signals(&mut signals);
        assert_eq!(out_of(&patch, &signals, Kind::Out), before);
    }
}
