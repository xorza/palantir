//! [`Placings`]: the layouts of the placed widgets of one plane.

use std::any::{Any, TypeId};
use std::hash::{Hash as _, Hasher as _};

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::type_slots::{Slot, TypeSlots};
use crate::panels::layout::Layout;
use crate::panels::run_layout::RunLayout;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::scene::tree::node_id::NodeId;

/// How one placed widget puts its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacingDef {
    /// The viewport whose content the layout reads; valid for the pass that resolved it.
    pub(crate) viewport: Option<NodeId>,
    /// Of the layout's type and bytes and the viewport's id: with the size and the viewport's
    /// content, all the rects follow from.
    pub(super) hash: ContentHash,
    layout: Slot,
}

impl PlacingDef {
    /// Panics unless the widget records into a `parent` that holds the viewport it reads.
    ///
    /// Layout and the cascade skip a subtree whose own inputs held, which its parent's do not while
    /// the viewport's content changes. Refused: a placed widget anywhere after its viewport, with
    /// which each subtree around it would carry what it reads, to be skipped no more.
    pub(super) fn check_parent(self, parent: Option<NodeId>) {
        if let Some(viewport) = self.viewport {
            assert!(
                parent.is_some_and(|parent| parent.idx() < viewport.idx()),
                "a placed widget is recorded in no parent of the viewport it names",
            );
        }
    }
}

/// The placed widgets of a plane, cleared as a pass opens, capacity kept: at most one list a type of
/// layout in the program. Refused: the layouts as bytes in one buffer, which takes unsafe code to
/// read as their type again.
#[derive(Debug, Default)]
pub(crate) struct Placings {
    pub(super) defs: Vec<PlacingDef>,
    lists: TypeSlots<dyn PlacingList>,
}

/// The layouts of one type, whatever the type.
trait PlacingList: Any {
    fn clear(&mut self);
    fn layout(&self, idx: usize) -> &dyn RunLayout;
}

impl<L: Layout> PlacingList for Vec<L> {
    fn clear(&mut self) {
        self.clear();
    }

    fn layout(&self, idx: usize) -> &dyn RunLayout {
        &self[idx]
    }
}

/// The viewport a placed widget names, by its id and by the node this pass recorded it as.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacingViewport {
    pub(crate) id: WidgetId,
    pub(crate) node: NodeId,
}

impl Placings {
    pub(super) fn clear_layouts(&mut self) {
        for list in self.lists.iter_mut() {
            list.clear();
        }
    }

    pub(super) fn push<L: Layout>(
        &mut self,
        viewport: Option<PlacingViewport>,
        layout: L,
    ) -> PlacingId {
        let mut hasher = Hasher::new();
        TypeId::of::<L>().hash(&mut hasher);
        hasher.write(bytemuck::bytes_of(&layout));
        viewport.map(|viewport| viewport.id).hash(&mut hasher);
        let (store, layouts) = self
            .lists
            .store_of::<Vec<L>>(|| Box::new(Vec::<L>::new()), |list| list);
        let def = PlacingDef {
            viewport: viewport.map(|viewport| viewport.node),
            hash: ContentHash::finish(&hasher),
            layout: Slot {
                store,
                idx: layouts.len() as u32,
            },
        };
        layouts.push(layout);
        let id = PlacingId::from_idx(self.defs.len());
        self.defs.push(def);
        id
    }

    #[inline]
    pub(crate) fn def(&self, id: PlacingId) -> PlacingDef {
        self.defs[id.idx()]
    }

    pub(crate) fn layout(&self, id: PlacingId) -> &dyn RunLayout {
        let Slot { store, idx } = self.def(id).layout;
        self.lists.get(store).layout(idx as usize)
    }
}
