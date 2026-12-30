//! [`KeptPool`]: what the panels of a plane keep from their measure for their arrange.

use crate::common::span::Span;
use crate::layout::node_runs::NodeRuns;
use crate::scene::tree::node_id::NodeId;
use std::ops::Range;

/// The words each node kept, in the order they were measured, so those of a subtree are one run.
#[derive(Debug, Default)]
pub(crate) struct KeptPool {
    words: Vec<u32>,
    /// By node, its words, as far as the last node that kept any.
    of_node: Vec<Span>,
}

impl KeptPool {
    pub(super) fn clear(&mut self) {
        self.words.clear();
        self.of_node.clear();
    }

    /// Keeps `words` of `node`, which has none yet.
    pub(super) fn push(&mut self, node: NodeId, words: impl Iterator<Item = u32>) {
        let start = self.words.len();
        self.words.extend(words);
        let len = self.words.len() - start;
        let idx = node.idx();
        self.cover(idx + 1);
        debug_assert_eq!(self.of_node[idx].len, 0, "node {idx} keeps words twice");
        self.of_node[idx] = Span::new(start as u32, len as u32);
    }

    /// Adds what the nodes of `subtree` kept in the last frame.
    pub(super) fn restore(&mut self, subtree: Range<usize>, runs: &NodeRuns<'_, u32>) {
        if !runs.entries.is_empty() {
            self.cover(subtree.end);
            runs.append_to(&mut self.words, &mut self.of_node[subtree]);
        }
    }

    /// What `node` kept.
    pub(super) fn of(&self, node: NodeId) -> &[u32] {
        self.of_node
            .get(node.idx())
            .map_or(&[], |span| &self.words[span.range()])
    }

    pub(super) const fn runs(&self) -> NodeRuns<'_, u32> {
        NodeRuns {
            spans: self.of_node.as_slice(),
            entries: self.words.as_slice(),
            base: 0,
        }
    }

    fn cover(&mut self, count: usize) {
        if self.of_node.len() < count {
            self.of_node.resize(count, Span::default());
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::layout::kept_pool::KeptPool;

    impl KeptPool {
        pub const fn scratch_bytes(&self) -> usize {
            let Self { words, of_node } = self;
            heap::vec_bytes(words) + heap::vec_bytes(of_node)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::common::span::Span;
    use crate::layout::kept_pool::KeptPool;
    use crate::layout::node_runs::NodeRuns;
    use crate::scene::tree::node_id::NodeId;

    /// Node 4 keeps two words and node 2 one, after them; nodes 5 to 7 come from entries 10 to 12
    /// of the last frame, where node 6 kept none.
    #[test]
    fn a_node_gets_the_words_it_kept() {
        let mut kept = KeptPool::default();
        kept.push(NodeId(4), [7, 8].into_iter());
        kept.push(NodeId(2), [9].into_iter());
        kept.push(NodeId(3), [].into_iter());
        kept.restore(
            5..8,
            &NodeRuns {
                spans: &[Span::new(11, 2), Span::default(), Span::new(10, 1)],
                entries: &[1, 2, 3],
                base: 10,
            },
        );
        let of = |idx| kept.of(NodeId(idx));
        assert_eq!(
            [of(2), of(4), of(5), of(7)],
            [&[9][..], &[7, 8], &[2, 3], &[1]]
        );
        assert_eq!([of(0), of(3), of(6), of(8)], [&[]; 4]);
        assert_eq!(kept.runs().entries, [7, 8, 9, 1, 2, 3]);
        kept.clear();
        assert_eq!(kept.of(NodeId(4)), []);
    }
}
