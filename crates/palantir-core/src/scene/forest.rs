//! The recorded half of the scene: one arena per plane, plus the per-frame identity tracker and the
//! stack of what is open, which recording needs.

use crate::common::non_max::NonMaxU32;
use crate::common::tracy;
use crate::panels::layout::Layout;
use crate::panels::layout_store::EntryOf;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::node_layout::{LayoutId, NodeLayout};
use crate::primitives::layout::placement::Placement;
use crate::scene::endpoint::Endpoint;
use crate::scene::id_recipe::{IdKind, IdRecipe};
use crate::scene::layer::Layer;
use crate::scene::node::Node;
use crate::scene::node::inherited::Inherited;
use crate::scene::per_plane::PerPlane;
use crate::scene::plane::Plane;
use crate::scene::record_stack::{PendingRoot, RecordStack};
use crate::scene::seen_ids::{ResolvedId, SeenIds};
use crate::scene::tree::layout_def::ViewportAt;
use crate::scene::tree::paint_animations::PaintAnimationEntry;
use crate::scene::tree::{NodeChrome, Tree};
use crate::shape::draw::Draw;
use crate::shape::paint_animation::PaintAnimation;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::record_store::Resolve;
use crate::text::family_keys::FamilyKeys;
use bytemuck::NoUninit;
use std::mem;

/// A sense a row or an overlay asks of a widget.
#[derive(Clone, Copy, Debug)]
struct AskedSense {
    id: WidgetId,
    sense: Sense,
}

/// One arena per [`Plane`]; recording dispatches to `trees[cur_plane]`.
#[derive(Debug, Default)]
pub struct Forest {
    pub trees: PerPlane<Tree>,
    /// Variable-sized payloads referenced by shape records; retained across `PaintOnly` frames.
    pub record_store: RecordStore,
    /// What is open while a pass records.
    stack: RecordStack,
    /// What rows and overlays ask their widgets to sense, one a row. Added once the record is done,
    /// so a row recorded ahead of its widget counts as one after it, and ahead of the rollups, which
    /// hash it.
    asked: Vec<AskedSense>,
    /// Per-frame `WidgetId` tracker, here so every path to `open_node` gets the check.
    pub ids: SeenIds,
}

impl Forest {
    pub const NO_OPEN_NODE: &str = "a shape is drawn inside an open node";

    pub(crate) fn new(families: FamilyKeys) -> Self {
        Self {
            record_store: RecordStore::new(families),
            ..Self::default()
        }
    }

    /// Active plane for the next `open_node`; `Main` outside `Recorder::layer` scopes.
    #[inline]
    pub(crate) const fn cur_plane(&self) -> Plane {
        self.stack.plane()
    }

    pub fn total_nodes(&self) -> usize {
        self.trees.iter().map(|tree| tree.cur.nodes.len()).sum()
    }

    /// Stores the layout of the widget about to open into the current plane's tree, with the
    /// viewport beside it resolved to the node recorded this pass.
    ///
    /// The widget records into a parent that holds the viewport: layout and the cascade skip a
    /// subtree whose own inputs held, which its parent's do not while the viewport's content
    /// changes. Refused: such a layout anywhere after its viewport, with which each subtree around
    /// it would carry what it reads, to be skipped no more.
    #[track_caller]
    pub(crate) fn push_layout<L: Layout>(
        &mut self,
        viewport: Option<WidgetId>,
        layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>,
    ) -> LayoutId {
        let plane = self.cur_plane();
        let viewport = viewport.map(|id| {
            let Some(viewport) = self.ids.endpoint(id) else {
                panic!(
                    "a layout stands beside the viewport {id:?}, not recorded earlier this frame"
                );
            };
            // Layout reads the content from the widget's own plane.
            assert_eq!(
                viewport.plane, plane,
                "a layout and the viewport {id:?} beside it record on one layer",
            );
            let node = viewport.node;
            let meta = self.trees[plane].cur.nodes.layout()[node.idx()].meta;
            assert!(
                meta.pans().is_any(),
                "a layout stands beside {id:?}, which pans no axis and is no viewport",
            );
            // The viewport came after the open parent did, so it is inside.
            let parent = self.stack.parent();
            assert!(
                parent.is_some_and(|parent| parent.node.idx() < node.idx()),
                "a layout beside a viewport is recorded in no parent of it",
            );
            ViewportAt { id, node }
        });
        self.trees[plane].push_layout(viewport, layout, list)
    }

    /// Resolves `recipe` against the open parent into the id this frame records under.
    ///
    /// Parent mixing and disambiguation must happen together: without the first the id moves with
    /// record order, without the second it collides. Parent-scoped idents pass their inputs to the
    /// tracker so an unchanged frame never hashes the raw id.
    #[inline]
    pub(crate) fn widget_id(&mut self, recipe: IdRecipe) -> ResolvedId {
        let parent = self.cur_parent_id();
        match recipe {
            IdRecipe::Scoped(scoped) => self.ids.resolve_scoped(scoped, parent),
            IdRecipe::Verbatim(id) => self.ids.resolve(id, IdKind::Verbatim),
        }
    }

    pub(crate) fn pre_record(&mut self) {
        self.record_store.clear();
        self.stack.clear();
        self.asked.clear();
        self.ids.pre_record();
        for tree in &mut self.trees {
            tree.pre_record();
        }
    }

    pub(crate) fn post_record(&mut self) {
        tracy::zone!();
        self.stack.assert_closed();
        self.add_asked();
        for tree in &mut self.trees {
            tree.post_record();
        }
    }

    /// Have the widget `id` sense `sense` too, wherever in this pass it records; one that does not
    /// record senses nothing.
    #[inline]
    pub(crate) fn ask_sense(&mut self, id: WidgetId, sense: Sense) {
        if sense != Sense::NONE {
            self.asked.push(AskedSense { id, sense });
        }
    }

    fn add_asked(&mut self) {
        for ask in &self.asked {
            let Some(at) = self.ids.endpoint(ask.id) else {
                continue;
            };
            self.trees[at.plane].cur.nodes.cols_mut().attrs[at.node.idx()].ask_sense(ask.sense);
        }
    }

    /// Opens a node whose id was resolved by [`crate::widget::Widget::resolve`], and records its
    /// endpoint (also emitting any pending explicit collision pair).
    #[inline]
    #[track_caller]
    pub(crate) fn open_node(
        &mut self,
        resolved: ResolvedId,
        node: &Node,
        layout: NodeLayout,
        node_chrome: NodeChrome<'_>,
    ) {
        let plane = self.cur_plane();
        let node_id = self.trees[plane].open_node(
            &mut self.stack,
            node.cols(resolved.id(), layout),
            node_chrome,
            &mut self.record_store,
        );
        let endpoint = Endpoint {
            plane,
            node: node_id,
        };
        self.ids.record_endpoint(resolved, endpoint);
    }

    /// Has the children the open node records from now on carry `value`, and answers the row they
    /// carried, for [`Self::set_child_data`] to put back.
    ///
    /// # Panics
    ///
    /// With no node open.
    #[track_caller]
    pub(crate) fn push_child_data<T: NoUninit>(&mut self, value: T) -> Option<NonMaxU32> {
        let plane = self.cur_plane();
        let row = self.trees[plane].cur.child_data.push(value);
        self.set_child_data(Some(row))
    }

    /// Has the children the open node records from now on carry `row`, and answers the one before.
    #[track_caller]
    pub(crate) fn set_child_data(&mut self, row: Option<NonMaxU32>) -> Option<NonMaxU32> {
        let open = self
            .stack
            .parent_mut()
            .expect("child data is given inside an open node");
        mem::replace(&mut open.child_data, row)
    }

    #[inline]
    pub(crate) fn close_node(&mut self) {
        let plane = self.cur_plane();
        self.trees[plane].close_node(&mut self.stack);
    }

    /// Record `draw` into the active node, its names resolved in `resolve`. Answers whether it
    /// paints; one that does not is not pushed.
    #[track_caller]
    pub(crate) fn add_draw(&mut self, draw: Draw<'_>, resolve: Resolve<'_>) -> bool {
        let plane = self.open_plane();
        let Some(record) = self.record_store.record(draw, resolve) else {
            return false;
        };
        self.push_record(plane, record);
        true
    }

    /// The plane whose open node a shape goes into, checked before the shape records, so a shape
    /// that paints nothing is refused as one that paints is.
    ///
    /// # Panics
    ///
    /// With no node open.
    #[track_caller]
    fn open_plane(&self) -> Plane {
        assert!(self.stack.parent().is_some(), "{}", Self::NO_OPEN_NODE);
        self.cur_plane()
    }

    fn push_record(&mut self, plane: Plane, record: ShapeRecord) {
        let tree = &mut self.trees[plane];
        let frame = self
            .stack
            .parent_mut()
            .expect("`open_plane` found an open node");
        tree.push_shape(record, frame);
        frame.paint_rows += 1;
    }

    /// Animate at paint time the shape recorded last, which the open node holds: its hash takes
    /// `animation`, and the tree lists it unless the node is effectively invisible. An animation
    /// that moves nothing the shape recorded, as a clock over an effect's still fallback, leaves it
    /// still: listed, it would run a frame at every refresh.
    pub(crate) fn animate_last(&mut self, animation: PaintAnimation) {
        let plane = self.cur_plane();
        let frame = self
            .stack
            .parent()
            .expect("a shape was recorded into the open node");
        let tree = &mut self.trees[plane];
        let shape_idx = tree.shapes.len() - 1;
        if !tree.shapes[shape_idx].reads_time() && !animation.drives_channel() {
            return;
        }
        let shape_idx = shape_idx as u32;
        tree.cur.fold_paint_animation(shape_idx, &animation);
        if !frame.inherited.invisible {
            tree.paint_animations.push_entry(PaintAnimationEntry {
                animation,
                shape_idx,
                row: frame.paint_rows - 1,
                node: frame.node,
            });
        }
    }

    /// Append a `GpuView`'s shape to the active node ([`ShapeRecord::gpu_view`]); it never paints
    /// nothing.
    #[track_caller]
    pub(crate) fn add_gpu_view(&mut self, id: TextureId, epoch: u64) {
        let plane = self.open_plane();
        self.push_record(plane, ShapeRecord::gpu_view(id, epoch));
    }

    /// Open a side-layer scope for an overlay asking for `layer`. It records in the higher of
    /// `layer` and the current plane's layer, one plane above when they match, so it paints above
    /// whatever opened it.
    pub(crate) fn push_layer(&mut self, layer: Layer, placement: Placement) {
        let active = self.cur_plane();
        let plane = Self::plane_above(active, layer);
        self.trees.ensure(plane);
        let root = PendingRoot {
            placement,
            inherited: self.stack.inherited(),
        };
        self.stack.push_layer(plane, root);
    }

    /// The plane an overlay asking for `layer` opened from `active` records into.
    fn plane_above(active: Plane, layer: Layer) -> Plane {
        if layer > active.layer {
            return Plane::base(layer);
        }
        let depth = active.depth.checked_add(1).expect(
            "Recorder::layer nested past 255 overlays in one layer — an overlay opening itself in its own body?",
        );
        Plane {
            layer: active.layer,
            depth,
        }
    }

    pub(crate) fn pop_layer(&mut self) {
        self.stack.pop_layer();
    }

    /// What the next node recorded inherits; the cascade reports it a frame late.
    #[inline]
    pub(crate) fn inherited(&self) -> Inherited {
        self.stack.inherited()
    }

    /// `WidgetId` of the innermost open node in the active plane, or `None` before any.
    #[inline]
    pub(crate) fn cur_parent_id(&self) -> Option<WidgetId> {
        let parent = self.stack.parent()?;
        Some(self.trees[self.cur_plane()].cur.nodes.widget_id()[parent.node.idx()])
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::scene::forest::Forest;
    use crate::scene::plane::Plane;
    use crate::shape::record::ShapeRecord;

    impl Forest {
        /// The bytes of text the node carrying `id` on `plane` recorded this pass, its
        /// descendants' included; 0 where no node carries it.
        pub fn text_len_of(&self, plane: impl Into<Plane>, id: WidgetId) -> usize {
            let tree = &self.trees[plane.into()];
            let Some(node) = tree
                .cur
                .nodes
                .widget_id()
                .iter()
                .position(|node_id| *node_id == id)
            else {
                return 0;
            };
            tree.shapes[tree.cur.nodes.shape_span()[node].range()]
                .iter()
                .map(|record| match record {
                    ShapeRecord::Text { text, .. } => text.span.len as usize,
                    _ => 0,
                })
                .sum()
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::scene::forest::{AskedSense, Forest};
    use crate::scene::plane::Plane;
    use crate::scene::tree::node_id::NodeId;

    impl Forest {
        /// The stack of what is open and the senses asked; the rest is what record hands later
        /// phases.
        pub const fn scratch_bytes(&self) -> usize {
            let Self {
                trees: _,
                record_store: _,
                stack,
                asked,
                ids: _,
            } = self;
            stack.scratch_bytes() + asked.capacity() * size_of::<AskedSense>()
        }

        pub fn node_for_widget_id(&self, plane: impl Into<Plane>, id: WidgetId) -> NodeId {
            let idx = self.trees[plane.into()]
                .cur
                .nodes
                .widget_id()
                .iter()
                .position(|widget_id| *widget_id == id)
                .unwrap_or_else(|| panic!("no node found for widget_id {id:?}"));
            NodeId(idx as u32)
        }
    }
}
