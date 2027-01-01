//! The layout walk: [`LayoutEngine`], its between-frame scratch, and the
//! snapshot check deciding whether last frame's measurements still apply.

use crate::common::tracy;
use crate::layout::cache::MeasureCache;
use crate::layout::cache::measure_snapshot::SubtreeKey;
use crate::layout::frame_layout::FrameLayout;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::layout_scratch::LayoutScratch;
use crate::layout::measure_cols::{self, MeasureCols};
use crate::layout::pass::LayoutPass;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetIdSet;
use crate::primitives::text::interned_text::InternedText;
use crate::scene::forest::Forest;
use crate::scene::plane::Plane;
use crate::scene::tree::Tree;
use crate::text::shaper::TextShaper;
use crate::text::system::TextSystem;
use std::mem;

/// Persistent layout engine with per-frame scratch and a cross-frame measure cache.
#[derive(Debug)]
pub struct LayoutEngine {
    pub scratch: LayoutScratch,
    pub text: TextSystem,
    pub cache: MeasureCache,
    last_roots: Vec<RootRun>,
}

/// One root as a run laid it out: its subtree, the exact extent it was measured against, its plane,
/// and the slot it was arranged into (outside its margin). Kept in paint order.
#[derive(Clone, Copy, Debug)]
struct RootRun {
    key: SubtreeKey,
    available: Size,
    plane: Plane,
    slot: Rect,
}

/// How this run's roots compare with the last run's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastRun {
    /// A root's subtree or offer differs, or the roots do: last frame's measures may not apply.
    Differs,
    /// Every subtree and offer is the last run's, but a root moved plane or place.
    Moved,
    /// The last run's output is this run's.
    Same,
}

impl LayoutEngine {
    pub fn new(shaper: TextShaper) -> Self {
        Self {
            scratch: LayoutScratch::default(),
            text: TextSystem::new(shaper),
            cache: MeasureCache::default(),
            last_roots: Vec::new(),
        }
    }

    /// Drop the measures kept and the last run's roots, so the next run starts cold.
    pub fn forget(&mut self) {
        self.cache.forget_all();
        self.last_roots.clear();
    }

    /// A pass over `tree` for its content sizes, whose texts resolve against `interned_text`.
    pub(super) const fn intrinsic_pass<'a>(
        &'a mut self,
        tree: &'a Tree,
        interned_text: InternedText<'a>,
    ) -> IntrinsicPass<'a> {
        IntrinsicPass {
            tree,
            interned_text,
            last: &self.cache.prev,
            scratch: &mut self.scratch,
            text: &mut self.text,
        }
    }

    /// How `forest`'s roots at `surface` compare with the last run's. Equal subtree and offer
    /// arrange to the same slot size, so the slot holds iff the origin placement resolves to is
    /// where the last run put it.
    fn compare_last_run(&self, forest: &Forest, surface: Rect) -> LastRun {
        let mut last = self.last_roots.iter();
        let mut same = LastRun::Same;
        for (plane, tree) in forest.trees.iter_paint_order() {
            for slot in &tree.roots {
                let Some(run) = last.next() else {
                    return LastRun::Differs;
                };
                if run.key != SubtreeKey::of(tree, slot.first_node)
                    || !measure_cols::same_offer(run.available, slot.available(surface))
                {
                    return LastRun::Differs;
                }
                if run.plane != plane || run.slot.min != slot.origin(run.slot.size, surface) {
                    same = LastRun::Moved;
                }
            }
        }
        if last.next().is_some() {
            return LastRun::Differs;
        }
        same
    }

    /// Run measure and arrange for every root of every plane's tree against `surface`, in paint
    /// order.
    pub fn run(&mut self, forest: &Forest, surface: Rect, out: &mut FrameLayout) {
        tracy::zone!();
        // First, so a run kept whole still leaves a slot for a plane that grew empty: the
        // cascade and the encoder index every plane the forest holds.
        out.cover(forest);
        let interned_text = forest.record_store.text.interned();
        // Once per run: `resize_for` runs inside the plane loop and would wipe earlier counts.
        self.scratch.counters.begin_pass();
        self.text.begin_run();
        // Before the snapshot check, which cannot see what this answers:
        // `TextSystem::sync_fonts` drops the reuse rows and reports the frame
        // the snapshot must go on.
        if self.text.sync_fonts() {
            self.forget();
        }
        let last_run = self.compare_last_run(forest, surface);
        let cache_rebuild = last_run == LastRun::Differs;
        if last_run == LastRun::Same {
            self.scratch.counters.kept_last_run();
            return;
        }
        if cache_rebuild {
            self.cache.begin_frame();
        }
        // Put back at the end, so after a run that panicked the next compares with none.
        let mut roots = mem::take(&mut self.last_roots);
        roots.clear();
        for (plane, tree) in forest.trees.iter_paint_order() {
            let plane_out = &mut out[plane];
            plane_out.resize_for(tree);
            if tree.cur.nodes.is_empty() {
                plane_out.finish(tree, &MeasureCols::default());
                continue;
            }
            self.scratch.resize_for(tree);
            let mut pass = LayoutPass::new(self.intrinsic_pass(tree, interned_text), plane_out);
            for root in &tree.roots {
                let slot = pass.lay_out_root(root, surface);
                roots.push(RootRun {
                    key: SubtreeKey::of(tree, root.first_node),
                    available: root.available(surface),
                    plane,
                    slot,
                });
            }
            pass.shape_container_text();
            if cache_rebuild {
                self.cache.cur.capture_tree(tree, &self.scratch, plane_out);
            }
            plane_out.finish(tree, &self.scratch.measure);
        }
        if cache_rebuild {
            self.cache.end_frame();
        }
        self.last_roots = roots;
    }

    /// Close the frame for the text runs: drop the rows of the widgets `removed` names.
    pub fn end_frame(&mut self, removed: &WidgetIdSet) {
        self.text.end_frame(removed);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::engine::LayoutEngine;
    use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
    use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::scene::forest::Forest;
    use crate::scene::plane::Plane;
    use crate::scene::tree::node_id::NodeId;

    impl LayoutEngine {
        /// Make the next run lay the forest out again while keeping the subtrees, to drive the
        /// snapshot restore on an unchanged frame: every root's slot moves to a place no origin
        /// equals.
        pub fn forget_last_run(&mut self) {
            for run in &mut self.last_roots {
                run.slot.min = glam::Vec2::NAN;
            }
        }

        /// `IntrinsicPass::query` on `forest`'s main tree, interning its text.
        pub fn main_intrinsic(
            &mut self,
            forest: &Forest,
            node: NodeId,
            query: IntrinsicQuery,
        ) -> IntrinsicSizes {
            let interned_text = forest.record_store.text.interned();
            let mut pass = self.intrinsic_pass(&forest.trees[Plane::MAIN], interned_text);
            *pass.query(node, query)
        }

        pub fn scratch_bytes(&self) -> usize {
            self.scratch.scratch_bytes()
        }

        /// Last run's measured `desired` column.
        pub fn captured_desired(&self) -> &[Size] {
            self.cache.captured_desired()
        }

        /// Last run's `available` column, what each node was offered.
        pub fn captured_available(&self) -> &[Size] {
            self.cache.captured_available()
        }

        /// The widgets whose measure the last run restored from the cache, in walk order.
        pub fn cache_hits(&self) -> &[WidgetId] {
            self.scratch.counters.cache_hits()
        }

        pub fn has_text_entry(&self, widget_id: WidgetId, ordinal: u16) -> bool {
            self.text.has_entry(widget_id, ordinal)
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::layout::engine::LayoutEngine;
    use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;

    impl LayoutEngine {
        /// Drop every cached intrinsic and zero the compute counter.
        pub(crate) fn forget_intrinsics(&mut self) {
            self.scratch
                .measure
                .intrinsics
                .fill(IntrinsicSizes::UNKNOWN);
            self.scratch.counters.reset_intrinsic_computes();
        }
    }
}
