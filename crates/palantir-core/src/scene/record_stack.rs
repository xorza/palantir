//! [`RecordStack`]: the layers and the nodes open while a pass records, off
//! [`Tree`](crate::scene::tree::Tree) so that a later pass holding `&Tree` cannot reach them.

use crate::common::non_max::NonMaxU32;
use crate::primitives::layout::placement::Placement;
use crate::scene::node::inherited::Inherited;
use crate::scene::plane::Plane;
use crate::scene::tree::node_id::NodeId;
use std::mem;

/// One entry on the recording ancestor stack: the open node's `NodeId` plus what it inherits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenFrame {
    pub(crate) node: NodeId,
    pub(crate) inherited: Inherited,
    /// Paint-arena rows this node's span holds so far: the chrome row (seeded to 1 at open) plus
    /// one per direct shape or child, mirroring `cascade::compute_paint_rect`, so an animated
    /// shape records its row at add time.
    pub(crate) paint_rows: u32,
    /// What the children it opens now are recorded with, a row of
    /// [`ChildData`](crate::panels::child_data::ChildData).
    pub(crate) child_data: Option<NonMaxU32>,
    /// Laid out as a [`Leaf`](crate::widget::Leaf), which takes no child.
    pub(crate) leaf: bool,
}

/// What the innermost open layer gives each root recorded in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingRoot {
    /// Where its roots sit on the surface.
    pub(crate) placement: Placement,
    /// What the scope it was raised from hands down. A side plane is a tree of its own, so a popup
    /// raised in a disabled or hidden panel would otherwise be live.
    pub(crate) inherited: Inherited,
}

/// The main content, or one open `Recorder::layer` scope.
#[derive(Clone, Copy, Debug)]
struct OpenLayer {
    plane: Plane,
    /// `None` for main content, which fills the surface.
    root: Option<PendingRoot>,
    /// Where its nodes start among the open ones.
    first_frame: usize,
}

impl OpenLayer {
    const MAIN: Self = Self {
        plane: Plane::MAIN,
        root: None,
        first_frame: 0,
    };
}

/// Every open layer and every open node, each in the order it opened: a layer opened inside a node
/// closes before it, so the nodes of the innermost layer are always the last.
#[derive(Debug)]
pub(crate) struct RecordStack {
    /// The innermost layer, apart from the ones it opened over as each node asks for it.
    layer: OpenLayer,
    below: Vec<OpenLayer>,
    frames: Vec<OpenFrame>,
}

impl Default for RecordStack {
    fn default() -> Self {
        Self {
            layer: OpenLayer::MAIN,
            below: Vec::new(),
            frames: Vec::new(),
        }
    }
}

impl RecordStack {
    pub(crate) fn clear(&mut self) {
        self.layer = OpenLayer::MAIN;
        self.below.clear();
        self.frames.clear();
    }

    /// The plane the next node opens in; [`Plane::MAIN`] with no layer open.
    #[inline]
    pub(crate) const fn plane(&self) -> Plane {
        self.layer.plane
    }

    /// What the innermost layer gives a root; `None` for main content.
    #[inline]
    pub(crate) const fn root(&self) -> Option<PendingRoot> {
        self.layer.root
    }

    /// The node the next one opens in; `None` for a root of the innermost layer.
    #[inline]
    pub(crate) fn parent(&self) -> Option<&OpenFrame> {
        if self.frames.len() == self.layer.first_frame {
            return None;
        }
        self.frames.last()
    }

    #[inline]
    pub(crate) fn parent_mut(&mut self) -> Option<&mut OpenFrame> {
        if self.frames.len() == self.layer.first_frame {
            return None;
        }
        self.frames.last_mut()
    }

    /// What the next node inherits; the cascade's answer is one frame stale, so without this a
    /// child of a disabled panel paints alive on its first frame.
    #[inline]
    pub(crate) fn inherited(&self) -> Inherited {
        match (self.parent(), self.layer.root) {
            (Some(parent), _) => parent.inherited,
            (None, Some(root)) => root.inherited,
            (None, None) => Inherited::ROOT,
        }
    }

    pub(crate) fn push_layer(&mut self, plane: Plane, root: PendingRoot) {
        let opened = OpenLayer {
            plane,
            root: Some(root),
            first_frame: self.frames.len(),
        };
        self.below.push(mem::replace(&mut self.layer, opened));
    }

    pub(crate) fn pop_layer(&mut self) {
        let below = self
            .below
            .pop()
            .expect("pop_layer without matching push_layer");
        let OpenLayer {
            plane, first_frame, ..
        } = mem::replace(&mut self.layer, below);
        debug_assert_eq!(
            self.frames.len(),
            first_frame,
            "Recorder::layer body left nodes open in {plane:?}",
        );
    }

    #[inline]
    pub(crate) fn push(&mut self, frame: OpenFrame) {
        self.frames.push(frame);
    }

    /// Takes the innermost node off; `None` with none open in the innermost layer.
    #[inline]
    pub(crate) fn pop(&mut self) -> Option<OpenFrame> {
        if self.frames.len() == self.layer.first_frame {
            return None;
        }
        self.frames.pop()
    }

    /// Panics in a debug build unless every layer and every node closed.
    pub(crate) fn assert_closed(&self) {
        debug_assert!(
            self.below.is_empty(),
            "{} layer(s) still open: a Recorder::layer body forgot to return",
            self.below.len(),
        );
        debug_assert!(
            self.frames.is_empty(),
            "{} node(s) still open: a widget builder forgot close_node",
            self.frames.len(),
        );
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::internals::heap;
    use crate::scene::record_stack::RecordStack;

    impl RecordStack {
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                layer: _,
                below,
                frames,
            } = self;
            heap::vec_bytes(below) + heap::vec_bytes(frames)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::layout::placement::Placement;
    use crate::scene::layer::Layer;
    use crate::scene::node::inherited::Inherited;
    use crate::scene::plane::Plane;
    use crate::scene::record_stack::{OpenFrame, PendingRoot, RecordStack};
    use crate::scene::tree::node_id::NodeId;

    /// A layer opened inside a node starts with no parent and inherits what it was raised in; the
    /// node is the parent again once the layer closes, and nothing in the layer pops it.
    #[test]
    fn a_layer_hides_the_nodes_it_was_opened_in() {
        let disabled = Inherited {
            disabled: true,
            invisible: false,
        };
        let frame = |node, inherited| OpenFrame {
            node: NodeId(node),
            inherited,
            paint_rows: 0,
            child_data: None,
            leaf: false,
        };
        let mut stack = RecordStack::default();
        let at = |stack: &RecordStack| {
            let parent = stack.parent().map(|parent| parent.node.0);
            (stack.plane(), parent, stack.inherited())
        };
        assert_eq!(at(&stack), (Plane::MAIN, None, Inherited::ROOT));

        stack.push(frame(3, disabled));
        assert_eq!(at(&stack), (Plane::MAIN, Some(3), disabled));

        let popup = Plane::base(Layer::Popup);
        let root = PendingRoot {
            placement: Placement::default(),
            inherited: disabled,
        };
        stack.push_layer(popup, root);
        assert_eq!(at(&stack), (popup, None, disabled));
        assert!(stack.pop().is_none(), "a node of the layer below");

        stack.push(frame(0, Inherited::ROOT));
        assert_eq!(at(&stack), (popup, Some(0), Inherited::ROOT));
        assert_eq!(stack.pop().map(|open| open.node.0), Some(0));

        stack.pop_layer();
        assert_eq!(at(&stack), (Plane::MAIN, Some(3), disabled));
        assert_eq!(stack.pop().map(|open| open.node.0), Some(3));
        stack.assert_closed();
    }
}
