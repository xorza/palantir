//! [`Placings`]: the layouts of the placed widgets of one plane.

use std::any::{Any, TypeId};
use std::hash::{Hash as _, Hasher as _};

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::common::type_slots::{Slot, TypeSlots};
use crate::panels::layout::Layout;
use crate::panels::layout_list::sealed::StoredList;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::run_layout::{Given, RunLayout};
use crate::panels::work_pool::WorkPool;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_mode::PlacingId;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::scene::tree::node_id::NodeId;

/// How one placed widget puts its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacingDef {
    /// The viewport whose content the layout reads; valid for the pass that resolved it.
    pub(crate) viewport: Option<NodeId>,
    /// Of the layout's type, its bytes and its list's, and the viewport's id: with the size and the
    /// viewport's content, all the rects follow from.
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

/// The placed widgets of a plane, cleared as a pass opens, capacity kept: at most one store a type
/// of layout in the program. Refused: the layouts as bytes in one buffer, which takes unsafe code
/// to read as their type again.
#[derive(Debug, Default)]
pub(crate) struct Placings {
    pub(super) defs: Vec<PlacingDef>,
    stores: TypeSlots<dyn LayoutStore>,
}

/// The layouts of one type, and the entries of all their lists in one run.
struct LayoutsOf<L: Layout> {
    layouts: Vec<ListedLayout<L>>,
    entries: Vec<EntryOf<L>>,
}

/// A layout and where its list stands in [`LayoutsOf::entries`].
struct ListedLayout<L> {
    layout: L,
    list: Span,
}

/// An entry of the list `L` reads.
pub(crate) type EntryOf<L> = <<L as Layout>::List as StoredList>::Entry;

impl<L: Layout> LayoutsOf<L> {
    const EMPTY: Self = Self {
        layouts: Vec::new(),
        entries: Vec::new(),
    };

    fn given(&self, idx: usize) -> Given<'_, L> {
        let ListedLayout { layout, list } = &self.layouts[idx];
        Given {
            layout,
            list: L::List::of(&self.entries[list.range()]),
        }
    }
}

/// [`LayoutsOf`] with its type left out: [`RunLayout`] for the layout at an index.
trait LayoutStore: Any {
    fn clear(&mut self);
    fn run_measure(&self, idx: usize, children: &mut MeasuredChildren<'_>) -> Measured;
    fn run_content_size(
        &self,
        idx: usize,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32>;
    fn run_place(
        &self,
        idx: usize,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    );
}

impl<L: Layout> LayoutStore for LayoutsOf<L> {
    fn clear(&mut self) {
        self.layouts.clear();
        self.entries.clear();
    }

    fn run_measure(&self, idx: usize, children: &mut MeasuredChildren<'_>) -> Measured {
        self.given(idx).run_measure(children)
    }

    fn run_content_size(
        &self,
        idx: usize,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        self.given(idx).run_content_size(children, axis, req)
    }

    fn run_place(
        &self,
        idx: usize,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        self.given(idx).run_place(works, kept, children);
    }
}

/// The layout an app gave a widget.
pub(crate) struct PlacedLayout<'t> {
    store: &'t dyn LayoutStore,
    idx: usize,
}

impl RunLayout for PlacedLayout<'_> {
    fn run_measure(&self, children: &mut MeasuredChildren<'_>) -> Measured {
        self.store.run_measure(self.idx, children)
    }

    fn run_content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        self.store.run_content_size(self.idx, children, axis, req)
    }

    fn run_place(&self, works: &mut WorkPool, kept: &[u32], children: &mut PlacedChildren<'_>) {
        self.store.run_place(self.idx, works, kept, children);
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
        for store in self.stores.iter_mut() {
            store.clear();
        }
    }

    pub(super) fn push<L: Layout>(
        &mut self,
        viewport: Option<PlacingViewport>,
        layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>,
    ) -> PlacingId {
        let (store, LayoutsOf { layouts, entries }) = self
            .stores
            .store_of::<LayoutsOf<L>>(|| Box::new(LayoutsOf::<L>::EMPTY), |store| store);
        let start = entries.len();
        entries.extend(list);
        let list = Span::try_from(start..entries.len()).expect("a plane's lists end within u32");
        let mut hasher = Hasher::new();
        TypeId::of::<L>().hash(&mut hasher);
        hasher.write(bytemuck::bytes_of(&layout));
        list.len.hash(&mut hasher);
        hasher.write(bytemuck::cast_slice(&entries[list.range()]));
        viewport.map(|viewport| viewport.id).hash(&mut hasher);
        let def = PlacingDef {
            viewport: viewport.map(|viewport| viewport.node),
            hash: ContentHash::finish(&hasher),
            layout: Slot {
                store,
                idx: layouts.len() as u32,
            },
        };
        layouts.push(ListedLayout { layout, list });
        let id = PlacingId::from_idx(self.defs.len());
        self.defs.push(def);
        id
    }

    #[inline]
    pub(crate) fn def(&self, id: PlacingId) -> PlacingDef {
        self.defs[id.idx()]
    }

    pub(crate) fn layout(&self, id: PlacingId) -> PlacedLayout<'_> {
        let Slot { store, idx } = self.def(id).layout;
        PlacedLayout {
            store: self.stores.get(store),
            idx: idx as usize,
        }
    }
}
