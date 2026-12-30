//! [`NodeRuns`]: what the nodes of a tree have in one arena.

use crate::common::span::Span;
use crate::scene::tree::Tree;

/// What the nodes of a tree or a subtree have in one arena, a run each.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeRuns<'a, T> {
    /// By node, its run in the arena; the nodes past the end have none.
    pub(super) spans: &'a [Span],
    /// All of theirs, `base` entries into the arena.
    pub(super) entries: &'a [T],
    pub(super) base: u32,
}

impl<T: Copy> NodeRuns<'_, T> {
    /// Adds the entries to `entries`, and points `spans`, by node, at them there.
    pub(super) fn append_to(&self, entries: &mut Vec<T>, spans: &mut [Span]) {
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
        entries: &mut Vec<T>,
        spans: &mut Vec<Span>,
        bounds: &mut Vec<Span>,
    ) {
        let node_count = tree.records.len();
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
