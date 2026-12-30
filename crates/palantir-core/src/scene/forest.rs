//! The recorded half of the scene: one arena per plane, plus the per-frame identity tracker and
//! plane stack that recording needs.

use crate::common::non_max::NonMaxU32;
use crate::common::tracy;
use crate::panels::layout::Layout;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::node_layout::{LayoutId, NodeLayout};
use crate::primitives::layout::placement::Placement;
use crate::scene::endpoint::Endpoint;
use crate::scene::id_recipe::{IdKind, IdRecipe};
use crate::scene::layer::Layer;
use crate::scene::node::Node;
use crate::scene::node::inherited::Inherited;
use crate::scene::per_plane::PerPlane;
use crate::scene::plane::Plane;
use crate::scene::seen_ids::{CollisionRecord, ResolvedId, SeenIds};
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::paint_animations::PaintAnimationEntry;
use crate::scene::tree::recording_scratch::{PendingRoot, RecordingScratch};
use crate::scene::tree::stored_layouts::{EntryOf, ViewportAt};
use crate::scene::tree::{NodeChrome, Tree};
use crate::shape::draw::Draw;
use crate::shape::paint_animation::PaintAnimation;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::record_store::Resolve;
use crate::text::family_keys::FamilyKeys;
use bytemuck::NoUninit;
use std::mem;

/// One arena per [`Plane`]; recording dispatches to `trees[cur_plane]`.
#[derive(Debug, Default)]
pub struct Forest {
    pub trees: PerPlane<Tree>,
    /// Variable-sized payloads referenced by shape records; retained across `PaintOnly` frames.
    pub record_store: RecordStore,
    /// Per-plane recording-only state, kept off `Tree` so downstream passes can't reach it.
    scratch: PerPlane<RecordingScratch>,
    /// Per-frame `WidgetId` tracker, here so every path to `open_node` gets the check.
    pub ids: SeenIds,
    /// Explicit-id collisions this frame, read by `collision_overlay::emit`.
    pub collisions: Vec<CollisionRecord>,
    /// Planes of the active side-layer scopes; empty for the `Main` baseline. Each ranks strictly
    /// above the one below it (see [`Self::push_layer`]), so a `pending` root is single-occupancy.
    plane_stack: Vec<Plane>,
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
    pub(crate) fn cur_plane(&self) -> Plane {
        self.plane_stack.last().copied().unwrap_or(Plane::MAIN)
    }

    pub fn total_nodes(&self) -> usize {
        self.trees.iter().map(|tree| tree.records.len()).sum()
    }

    /// Stores the layout of the widget about to open into the current plane's tree, with the
    /// viewport beside it resolved to the node recorded this pass.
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
            let meta = self.trees[plane].records.layout()[node.idx()].meta;
            assert!(
                meta.pans().is_any(),
                "a layout stands beside {id:?}, which pans no axis and is no viewport",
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
        self.plane_stack.clear();
        self.ids.pre_record();
        self.collisions.clear();
        for tree in &mut self.trees {
            tree.pre_record();
        }
        for scratch in &mut self.scratch {
            scratch.clear();
        }
    }

    pub(crate) fn post_record(&mut self) {
        tracy::zone!();
        let active = self.cur_plane();
        debug_assert_eq!(
            active,
            Plane::MAIN,
            "post_record called with active plane {active:?} — Recorder::layer body forgot to return",
        );
        for (tree, scratch) in self.trees.iter_mut().zip(&self.scratch) {
            debug_assert!(
                scratch.open_frames.is_empty(),
                "post_record: a plane has {} node(s) still open — a widget builder forgot close_node",
                scratch.open_frames.len(),
            );
            tree.post_record();
        }
    }

    /// Opens a node whose id was resolved by [`crate::widget::Widget::resolve`], and records its
    /// endpoint (also emitting any pending explicit collision pair).
    #[inline]
    pub(crate) fn open_node(
        &mut self,
        resolved: ResolvedId,
        node: &Node,
        layout: NodeLayout,
        node_chrome: NodeChrome<'_>,
    ) {
        let plane = self.cur_plane();
        let store = &mut self.record_store;
        let tree = &mut self.trees[plane];
        let scratch = &mut self.scratch[plane];
        let node_id = tree.open_node(
            scratch,
            node.cols(resolved.id(), layout),
            node_chrome,
            store,
        );
        let endpoint = Endpoint {
            plane,
            node: node_id,
        };
        let collisions = &mut self.collisions;
        self.ids.record_endpoint(resolved, endpoint, |collision| {
            report_explicit_collision(collision);
            collisions.push(collision);
        });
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
        let row = self.trees[plane].child_data.push(value);
        self.set_child_data(Some(row))
    }

    /// Has the children the open node records from now on carry `row`, and answers the one before.
    #[track_caller]
    pub(crate) fn set_child_data(&mut self, row: Option<NonMaxU32>) -> Option<NonMaxU32> {
        let plane = self.cur_plane();
        let open = self.scratch[plane]
            .open_frames
            .last_mut()
            .expect("child data is given inside an open node");
        mem::replace(&mut open.child_data, row)
    }

    #[inline]
    pub(crate) fn close_node(&mut self) {
        let plane = self.cur_plane();
        let tree = &mut self.trees[plane];
        let scratch = &mut self.scratch[plane];
        tree.close_node(scratch);
    }

    /// Record `draw` into the active node, its names resolved in `resolve`. `None`, and nothing
    /// pushed, where it paints nothing.
    #[track_caller]
    pub(crate) fn add_draw(&mut self, draw: Draw<'_>, resolve: Resolve<'_>) -> Option<AddedSlot> {
        let plane = self.open_plane();
        let record = self.record_store.record(draw, resolve)?;
        Some(self.push_record(plane, record))
    }

    /// The plane whose open node a shape goes into, checked before the shape records, so a shape
    /// that paints nothing is refused as one that paints is.
    ///
    /// # Panics
    ///
    /// With no node open.
    #[track_caller]
    fn open_plane(&self) -> Plane {
        let plane = self.cur_plane();
        assert!(
            !self.scratch[plane].open_frames.is_empty(),
            "{}",
            Self::NO_OPEN_NODE,
        );
        plane
    }

    fn push_record(&mut self, plane: Plane, record: ShapeRecord) -> AddedSlot {
        let tree = &mut self.trees[plane];
        let frame = self.scratch[plane]
            .open_frames
            .last_mut()
            .expect("`open_plane` found an open node");
        let reads_time = record.reads_time();
        let shape_idx = tree.push_shape(record, frame);
        let slot = AddedSlot {
            plane,
            shape_idx,
            row: frame.paint_rows,
            node: frame.node,
            invisible: frame.inherited.invisible,
            reads_time,
        };
        frame.paint_rows += 1;
        slot
    }

    /// Animate the shape in `slot` at paint time: its hash takes `animation`, and the tree lists
    /// it unless its node is effectively invisible. An animation that moves nothing the shape
    /// recorded, as a clock over an effect's still fallback, leaves it still: listed, it would run
    /// a frame at every refresh.
    pub(crate) fn animate(&mut self, slot: AddedSlot, animation: PaintAnimation) {
        let AddedSlot {
            plane,
            shape_idx,
            row,
            node,
            invisible,
            reads_time,
        } = slot;
        if !reads_time && !animation.drives_channel() {
            return;
        }
        let tree = &mut self.trees[plane];
        tree.shapes.fold_paint_animation(shape_idx, &animation);
        if !invisible {
            tree.paint_animations.push_entry(PaintAnimationEntry {
                animation,
                shape_idx,
                row,
                node,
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
        self.scratch.ensure(plane);
        let inherited = self.scratch[active].inherited();
        let scratch = &mut self.scratch[plane];
        debug_assert!(
            scratch.open_frames.is_empty(),
            "Recorder::layer({layer:?}) chose {plane:?}, which has a node open",
        );
        scratch.pending = Some(PendingRoot {
            placement,
            layer,
            inherited,
        });
        self.plane_stack.push(plane);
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
        let plane = self
            .plane_stack
            .pop()
            .expect("pop_layer without matching push_layer");
        let scratch = &mut self.scratch[plane];
        debug_assert!(
            scratch.open_frames.is_empty(),
            "Recorder::layer body left {} node(s) open in {:?}",
            scratch.open_frames.len(),
            plane,
        );
        scratch.pending = None;
    }

    #[inline]
    fn cur_tree(&self) -> &Tree {
        &self.trees[self.cur_plane()]
    }

    #[inline]
    fn cur_scratch(&self) -> &RecordingScratch {
        &self.scratch[self.cur_plane()]
    }

    /// What the next node recorded inherits; the cascade reports it a frame late.
    #[inline]
    pub(crate) fn inherited(&self) -> Inherited {
        self.cur_scratch().inherited()
    }

    /// `WidgetId` of the innermost open node in the active plane, or `None` before any.
    #[inline]
    pub(crate) fn cur_parent_id(&self) -> Option<WidgetId> {
        let tree = self.cur_tree();
        self.cur_scratch()
            .open_frames
            .last()
            .map(|f| tree.records.widget_id()[f.node.idx()])
    }
}

/// Outlined from [`Forest::open_node`]: the `log::error!` expansion would enlarge its frame.
#[cold]
#[inline(never)]
fn report_explicit_collision(collision: CollisionRecord) {
    let CollisionRecord { first, second } = collision;
    log::error!(
        "explicit WidgetId collision between {:?} node {:?} and {:?} node {:?} — \
         disambiguated; per-widget state will not survive between the colliding call sites",
        first.plane,
        first.node,
        second.plane,
        second.node,
    );
}

/// Where [`Forest::add_draw`] put a shape, which [`Forest::animate`] needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AddedSlot {
    plane: Plane,
    shape_idx: u32,
    row: u32,
    node: NodeId,
    /// Whether the owner is effectively invisible, which lists no animation.
    invisible: bool,
    reads_time: bool,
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
                .records
                .widget_id()
                .iter()
                .position(|node_id| *node_id == id)
            else {
                return 0;
            };
            tree.shapes.records[tree.records.shape_span()[node].range()]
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
    use crate::internals::heap;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::scene::forest::Forest;
    use crate::scene::plane::Plane;
    use crate::scene::tree::node_id::NodeId;
    use crate::scene::tree::recording_scratch::RecordingScratch;

    impl Forest {
        /// Record's ancestor stacks and plane stack; the rest is what record hands later phases.
        pub fn scratch_bytes(&self) -> usize {
            let Self {
                trees: _,
                record_store: _,
                scratch,
                ids: _,
                collisions: _,
                plane_stack,
            } = self;
            let open_frames: usize = scratch
                .iter()
                .map(
                    |RecordingScratch {
                         open_frames,
                         pending: _,
                     }| heap::vec_bytes(open_frames),
                )
                .sum();
            open_frames + heap::vec_bytes(plane_stack)
        }

        pub fn node_for_widget_id(&self, plane: impl Into<Plane>, id: WidgetId) -> NodeId {
            let idx = self.trees[plane.into()]
                .records
                .widget_id()
                .iter()
                .position(|widget_id| *widget_id == id)
                .unwrap_or_else(|| panic!("no node found for widget_id {id:?}"));
            NodeId(idx as u32)
        }
    }
}
