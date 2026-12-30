//! [`Nowhere`]: the subtrees of a plane that a panel put nowhere.

use crate::common::span::Span;
use std::ops::Range;

/// The subtrees put nowhere, each by the span of its nodes, in tree order and apart, so one is
/// found by a binary search.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Nowhere {
    subtrees: Vec<Span>,
}

impl Nowhere {
    pub(super) fn clear(&mut self) {
        self.subtrees.clear();
    }

    pub(super) fn push(&mut self, subtree: Span) {
        debug_assert!(
            self.subtrees
                .last()
                .is_none_or(|last| last.range().end <= subtree.range().start),
            "subtrees put nowhere come in tree order"
        );
        self.subtrees.push(subtree);
    }

    /// Adds `subtrees`, counted from node `from`, as those that many nodes past `to`.
    pub(super) fn extend_moved(&mut self, subtrees: &[Span], from: usize, to: usize) {
        for subtree in subtrees {
            self.push(subtree.moved(from as u32, to as u32));
        }
    }

    /// Whether node `idx` is in one of them.
    #[inline]
    pub(super) fn holds(&self, idx: usize) -> bool {
        let begun = self
            .subtrees
            .partition_point(|subtree| subtree.start as usize <= idx);
        begun > 0 && self.subtrees[begun - 1].range().end > idx
    }

    /// Those that begin at one of `nodes`.
    pub(super) fn within(&self, nodes: Range<usize>) -> &[Span] {
        let begun_before = |idx: usize| {
            self.subtrees
                .partition_point(|subtree| (subtree.start as usize) < idx)
        };
        &self.subtrees[begun_before(nodes.start)..begun_before(nodes.end)]
    }

    pub(crate) const fn as_slice(&self) -> &[Span] {
        self.subtrees.as_slice()
    }
}

#[cfg(test)]
mod tests {
    use crate::common::span::Span;
    use crate::layout::nowhere::Nowhere;

    /// Of nodes 2 and 3, 4, and 7 to 9 alone each is held, and a range takes those that begin in
    /// it. Moved from 2 to 10, the first two are 10 and 11, and 12.
    #[test]
    fn a_node_is_found_by_the_subtree_it_is_in() {
        let subtrees = [Span::new(2, 2), Span::new(4, 1), Span::new(7, 3)];
        let mut nowhere = Nowhere::default();
        assert!(!nowhere.holds(0));
        assert_eq!(nowhere.within(0..9), []);
        for subtree in subtrees {
            nowhere.push(subtree);
        }
        let held: Vec<usize> = (0..12).filter(|&idx| nowhere.holds(idx)).collect();
        assert_eq!(held, [2, 3, 4, 7, 8, 9]);
        assert_eq!(nowhere.within(0..12), subtrees);
        assert_eq!(nowhere.within(2..7), &subtrees[..2]);
        assert_eq!(nowhere.within(3..8), &subtrees[1..]);
        assert_eq!(nowhere.within(5..7), []);

        let mut moved = Nowhere::default();
        moved.extend_moved(nowhere.within(2..7), 2, 10);
        assert_eq!(moved.as_slice(), [Span::new(10, 2), Span::new(12, 1)]);
        moved.clear();
        assert_eq!(moved, Nowhere::default());
    }
}
