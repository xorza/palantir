//! A node's pre-order subtree bound.

/// Exclusive pre-order end of a node's subtree.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, bytemuck::NoUninit)]
pub struct SubtreeEnd(u32);

impl SubtreeEnd {
    /// Of a node just opened, with no child yet; [`Self::merge_child`] folds each in.
    #[inline]
    pub(crate) const fn new_open(id: u32) -> Self {
        Self(id + 1)
    }

    #[inline]
    pub const fn end(self) -> u32 {
        self.0
    }

    /// Whether the node at pre-order index `i` has children: its subtree ends right after it
    /// exactly when it has none. Shared by the cascade's skip cursor and
    /// [`Tree::has_children`](crate::scene::tree::Tree::has_children).
    #[inline]
    pub(crate) const fn has_children(self, i: usize) -> bool {
        self.end() as usize != i + 1
    }

    /// Folds a just-closed child into this parent end: the larger end.
    #[inline]
    pub(crate) const fn merge_child(&mut self, child: Self) {
        if child.0 > self.0 {
            self.0 = child.0;
        }
    }
}
