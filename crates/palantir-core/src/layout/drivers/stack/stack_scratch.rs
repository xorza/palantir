//! The stack driver's depth-shared pools.

use crate::layout::depth_scratch::DepthScratch;
use crate::layout::fill_item::FillItem;
use crate::layout::hug_item::HugItem;
use crate::scene::tree::node_id::NodeId;

/// The pools one stack shares its main axis through: an entry per `Fill` child and one per other
/// child, each depth working on its own tail.
#[derive(Debug, Default)]
pub(crate) struct StackScratch {
    pub(super) fill: DepthScratch<FillItem<NodeId>>,
    pub(super) hug: DepthScratch<HugItem<NodeId>>,
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::layout::drivers::stack::stack_scratch::StackScratch;

    impl StackScratch {
        pub const fn scratch_bytes(&self) -> usize {
            let Self { fill, hug } = self;
            fill.scratch_bytes() + hug.scratch_bytes()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::layout::drivers::stack::stack_scratch::StackScratch;

    impl StackScratch {
        /// Whether both pools drained, as a stack's exit leaves them.
        pub fn is_empty(&self) -> bool {
            self.fill.is_empty() && self.hug.is_empty()
        }
    }
}
