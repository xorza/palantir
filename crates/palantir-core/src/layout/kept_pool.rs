//! [`KeptPool`]: what panels keep from their measure for their arrange.

use crate::common::span::Span;
use crate::scene::tree::node_id::NodeId;
use std::ops::Range;

/// The words each node kept, of one plane in the scratch and of every plane in a snapshot.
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

    /// Adds what `plane` holds, its first node as node `base`, past every node here.
    pub(super) fn append(&mut self, plane: &Self, base: usize) {
        if plane.words.is_empty() {
            return;
        }
        debug_assert!(self.of_node.len() <= base, "a plane goes past the last");
        let words = self.words.len() as u32;
        self.words.extend_from_slice(&plane.words);
        self.cover(base);
        self.of_node
            .extend(plane.of_node.iter().map(|span| span.moved(0, words)));
    }

    /// Adds what the nodes `rows` of `from` kept, as the nodes from `at` on.
    pub(super) fn restore(&mut self, at: NodeId, from: &Self, rows: Range<usize>) {
        let end = rows.end.min(from.of_node.len());
        for row in rows.start..end {
            let span = from.of_node[row];
            if span.len > 0 {
                let node = NodeId(at.0 + (row - rows.start) as u32);
                self.push(node, from.words[span.range()].iter().copied());
            }
        }
    }

    /// What `node` kept.
    pub(super) fn of(&self, node: NodeId) -> &[u32] {
        self.of_node
            .get(node.idx())
            .map_or(&[], |span| &self.words[span.range()])
    }

    fn cover(&mut self, count: usize) {
        if self.of_node.len() < count {
            self.of_node.resize(count, Span::default());
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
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
    use crate::layout::kept_pool::KeptPool;
    use crate::scene::tree::node_id::NodeId;

    /// Node 4 keeps two words and node 2 one, after them. A snapshot takes the plane as its rows 0
    /// to 4 and again, past a plane of 3 nodes that kept none, as its rows 8 to 12. Rows 9 to 12
    /// then go back as nodes 5 to 8, row 10's word on node 6 and row 12's two on node 8, and rows 3
    /// to 20, which reach past the last that kept any, as nodes 20 on.
    #[test]
    fn a_node_gets_the_words_it_kept() {
        let mut kept = KeptPool::default();
        kept.push(NodeId(4), [7, 8].into_iter());
        kept.push(NodeId(2), [9].into_iter());
        kept.push(NodeId(3), [].into_iter());

        let mut snapshot = KeptPool::default();
        snapshot.append(&kept, 0);
        snapshot.append(&KeptPool::default(), 5);
        snapshot.append(&kept, 8);
        let row = |idx| snapshot.of(NodeId(idx));
        assert_eq!(
            [row(2), row(4), row(10), row(12)],
            [&[9][..], &[7, 8], &[9], &[7, 8]]
        );
        assert_eq!([row(3), row(5), row(7), row(11), row(13)], [&[]; 5]);

        kept.restore(NodeId(5), &snapshot, 9..13);
        kept.restore(NodeId(20), &snapshot, 3..20);
        let of = |idx| kept.of(NodeId(idx));
        assert_eq!(
            [of(2), of(4), of(6), of(8), of(21), of(27), of(29)],
            [&[9][..], &[7, 8], &[9], &[7, 8], &[7, 8], &[9], &[7, 8]]
        );
        assert_eq!([of(0), of(3), of(5), of(7), of(20), of(30)], [&[]; 6]);
        kept.clear();
        assert_eq!(kept.of(NodeId(4)), []);
    }
}
