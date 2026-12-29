//! [`Placings`]: how the placed widgets of one plane put their children.

use std::any::Any;
use std::fmt;
use std::hash::{Hash as _, Hasher as _};

use bytemuck::Pod;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::primitives::layout::placed_children::{Place, PlacedChildren};
use crate::scene::tree::node_id::NodeId;

/// How one placed widget puts its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacingDef {
    /// The viewport whose content the fn reads; valid for the pass that resolved it.
    pub(crate) viewport: Option<NodeId>,
    /// Of the props' bytes, the fn and the viewport's id: with the size and the viewport's content,
    /// all the rects follow from.
    pub(super) hash: ContentHash,
    /// The props and the fn: a row of a list.
    list: u32,
    row: u32,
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
/// props the program places by. Refused: the props as bytes in one buffer, which takes unsafe code to
/// call the fn of their type again.
#[derive(Default)]
pub(crate) struct Placings {
    pub(super) defs: Vec<PlacingDef>,
    lists: Vec<Box<dyn PlacingList>>,
}

// Manual: a `dyn PlacingList` has no `Debug`; the count is the shape worth reporting.
impl fmt::Debug for Placings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Placings")
            .field("defs", &self.defs)
            .field("lists", &self.lists.len())
            .finish()
    }
}

/// The placings by one type of props, whatever the type.
trait PlacingList: Any {
    fn clear(&mut self);
    fn place(&self, row: usize, children: &mut PlacedChildren<'_>);
}

struct Placing<P> {
    props: P,
    place: Place<P>,
}

impl<P: Pod> PlacingList for Vec<Placing<P>> {
    fn clear(&mut self) {
        self.clear();
    }

    fn place(&self, row: usize, children: &mut PlacedChildren<'_>) {
        let Placing { props, place } = &self[row];
        place(props, children);
    }
}

/// The viewport a placed widget names, by its id and by the node this pass recorded it as.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacingViewport {
    pub(crate) id: WidgetId,
    pub(crate) node: NodeId,
}

impl Placings {
    pub(super) fn clear_props(&mut self) {
        for list in &mut self.lists {
            list.clear();
        }
    }

    pub(super) fn push<P: Pod>(
        &mut self,
        viewport: Option<PlacingViewport>,
        props: P,
        place: Place<P>,
    ) -> PlacingId {
        let mut hasher = Hasher::new();
        hasher.write(bytemuck::bytes_of(&props));
        place.hash(&mut hasher);
        viewport.map(|viewport| viewport.id).hash(&mut hasher);
        let list = self.list_of::<P>();
        let rows: &mut dyn Any = self.lists[list].as_mut();
        let rows = rows
            .downcast_mut::<Vec<Placing<P>>>()
            .expect("the list found is of these props");
        let def = PlacingDef {
            viewport: viewport.map(|viewport| viewport.node),
            hash: ContentHash::finish(&hasher),
            list: list as u32,
            row: rows.len() as u32,
        };
        rows.push(Placing { props, place });
        let id = PlacingId::from_idx(self.defs.len());
        self.defs.push(def);
        id
    }

    fn list_of<P: Pod>(&mut self) -> usize {
        let found = self.lists.iter().position(|list| {
            let list: &dyn Any = list.as_ref();
            list.is::<Vec<Placing<P>>>()
        });
        found.unwrap_or_else(|| {
            self.lists.push(Box::new(Vec::<Placing<P>>::new()));
            self.lists.len() - 1
        })
    }

    #[inline]
    pub(crate) fn def(&self, id: PlacingId) -> PlacingDef {
        self.defs[id.idx()]
    }

    pub(crate) fn place(&self, id: PlacingId, children: &mut PlacedChildren<'_>) {
        let PlacingDef { list, row, .. } = self.def(id);
        self.lists[list as usize].place(row as usize, children);
    }
}
