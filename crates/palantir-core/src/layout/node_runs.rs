//! [`NodeRuns`]: the words the nodes of a tree keep in one arena.

use crate::common::span::Span;
use crate::scene::tree::Tree;

/// The words the nodes of a tree or a subtree keep in one arena, a run each.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeRuns<'a> {
    /// By node, its run in the arena; the nodes past the end have none.
    pub(crate) spans: &'a [Span],
    /// All of theirs, `base` entries into the arena.
    pub(crate) entries: &'a [u32],
    pub(crate) base: u32,
}

impl NodeRuns<'_> {
    /// Adds the entries to `entries`, and points `spans`, by node, at them there.
    pub(super) fn append_to(&self, entries: &mut Vec<u32>, spans: &mut [Span]) {
        let to = entries.len() as u32;
        entries.extend_from_slice(self.entries);
        for (span, own) in spans.iter_mut().zip(self.spans) {
            *span = own.moved(self.base, to);
        }
    }

    /// Adds what the nodes of `tree` have to the arena of a snapshot and to its `spans`, a row for
    /// each node, and leaves in `bounds` the run the subtree of each has there.
    pub(super) fn capture(
        &self,
        tree: &Tree,
        entries: &mut Vec<u32>,
        spans: &mut Vec<Span>,
        bounds: &mut Vec<Span>,
    ) {
        let node_count = tree.cur.nodes.len();
        let first = spans.len();
        spans.resize(first + node_count, Span::default());
        bounds.clear();
        if self.entries.is_empty() {
            bounds.resize(node_count, Span::default());
            return;
        }
        self.append_to(entries, &mut spans[first..]);
        bounds.extend_from_slice(&spans[first..]);
        debug_assert_eq!(
            bounds.iter().map(|run| run.len as usize).sum::<usize>(),
            self.entries.len(),
            "each entry is a node's"
        );
        for idx in (0..node_count).rev() {
            let end = tree.subtree_end_of(idx);
            let mut bound = bounds[idx];
            let mut entry_count = bound.len;
            let mut child = idx + 1;
            while child < end {
                let child_bound = bounds[child];
                entry_count += child_bound.len;
                bound = union(bound, child_bound);
                child = tree.subtree_end_of(child);
            }
            debug_assert_eq!(
                bound.len, entry_count,
                "the runs of a measured subtree must be contiguous"
            );
            bounds[idx] = bound;
        }
    }
}

fn union(a: Span, b: Span) -> Span {
    if a.len == 0 {
        return b;
    }
    if b.len == 0 {
        return a;
    }
    let start = a.start.min(b.start);
    let end = (a.start + a.len).max(b.start + b.len);
    Span::new(start, end - start)
}
