//! [`StoredLayouts`]: the layouts the widgets of one plane were given.

use std::any::{Any, TypeId};
use std::hash::{Hash as _, Hasher as _};

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::common::type_slots::{Slot, TypeSlots};
use crate::panels::given::Given;
use crate::panels::layout::Layout;
use crate::panels::layout_list::sealed::StoredList;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::own_size::OwnSize;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::work_pool::WorkPool;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::node_layout::LayoutId;
use crate::scene::tree::node_id::NodeId;

/// What one widget is laid out by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LayoutDef {
    /// The viewport whose content the layout reads; valid for the pass that resolved it.
    pub(crate) viewport: Option<NodeId>,
    /// Of the layout's type, its bytes and its list's, and the viewport's id: with the size and the
    /// viewport's content, all the rects follow from.
    pub(super) hash: ContentHash,
    layout: Slot,
}

impl LayoutDef {
    /// Panics unless the widget records into a `parent` that holds the viewport it reads.
    ///
    /// Layout and the cascade skip a subtree whose own inputs held, which its parent's do not while
    /// the viewport's content changes. Refused: such a layout anywhere after its viewport, with
    /// which each subtree around it would carry what it reads, to be skipped no more.
    pub(super) fn check_parent(self, parent: Option<NodeId>) {
        if let Some(viewport) = self.viewport {
            assert!(
                parent.is_some_and(|parent| parent.idx() < viewport.idx()),
                "a layout beside a viewport is recorded in no parent of it",
            );
        }
    }
}

/// The layouts of a plane, cleared as a pass opens, capacity kept: at most one store a type of
/// layout in the program. Refused: the layouts as bytes in one buffer, which takes unsafe code
/// to read as their type again.
#[derive(Debug, Default)]
pub(crate) struct StoredLayouts {
    pub(super) defs: Vec<LayoutDef>,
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

/// [`LayoutsOf`] with its type left out: [`Given`] of the layout at an index.
trait LayoutStore: Any {
    fn clear(&mut self);
    fn measure(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured;
    fn content_size(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32>;
    fn place(
        &self,
        idx: usize,
        own: OwnSize<'_>,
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

    fn measure(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured {
        self.given(idx).measure(own, children)
    }

    fn content_size(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        self.given(idx).content_size(own, children, axis, req)
    }

    fn place(
        &self,
        idx: usize,
        own: OwnSize<'_>,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        self.given(idx).place(own, works, kept, children);
    }
}

/// The layout of one widget, of whatever type.
#[derive(Clone, Copy)]
pub(crate) struct StoredLayout<'t> {
    pub(crate) def: &'t LayoutDef,
    store: &'t dyn LayoutStore,
}

impl StoredLayout<'_> {
    const fn idx(&self) -> usize {
        self.def.layout.idx as usize
    }

    pub(crate) fn measure(
        &self,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
    ) -> Measured {
        self.store.measure(self.idx(), own, children)
    }

    pub(crate) fn content_size(
        &self,
        own: OwnSize<'_>,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        self.store
            .content_size(self.idx(), own, children, axis, req)
    }

    pub(crate) fn place(
        &self,
        own: OwnSize<'_>,
        works: &mut WorkPool,
        kept: &[u32],
        children: &mut PlacedChildren<'_>,
    ) {
        self.store.place(self.idx(), own, works, kept, children);
    }
}

/// The viewport a layout stands beside, by its id and by the node this pass recorded it as.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewportAt {
    pub(crate) id: WidgetId,
    pub(crate) node: NodeId,
}

impl StoredLayouts {
    pub(super) fn clear_layouts(&mut self) {
        for store in self.stores.iter_mut() {
            store.clear();
        }
    }

    pub(super) fn push<L: Layout>(
        &mut self,
        viewport: Option<ViewportAt>,
        layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>,
    ) -> LayoutId {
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
        let def = LayoutDef {
            viewport: viewport.map(|viewport| viewport.node),
            hash: ContentHash::finish(&hasher),
            layout: Slot {
                store,
                idx: layouts.len() as u32,
            },
        };
        layouts.push(ListedLayout { layout, list });
        let id = LayoutId::from_idx(self.defs.len());
        self.defs.push(def);
        id
    }

    #[inline]
    pub(crate) fn def(&self, id: LayoutId) -> &LayoutDef {
        &self.defs[id.idx()]
    }

    #[inline]
    pub(crate) fn layout(&self, id: LayoutId) -> StoredLayout<'_> {
        let def = self.def(id);
        StoredLayout {
            def,
            store: self.stores.get(def.layout.store),
        }
    }
}
