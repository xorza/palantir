//! [`LayoutDef`]: what one widget is laid out by, and where it is kept.

use std::any::TypeId;
use std::hash::{Hash as _, Hasher as _};

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::common::type_slots::{Slot, TypeSlots};
use crate::panels::layout::Layout;
use crate::panels::layout_store::{EntryOf, LayoutStore, LayoutsOf, ListedLayout};
use crate::primitives::identity::widget_id::WidgetId;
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

/// Where the layout of one widget is kept, of whatever type.
#[derive(Clone, Copy)]
pub(crate) struct StoredLayout<'t> {
    pub(crate) store: &'t dyn LayoutStore,
    pub(crate) idx: usize,
}

/// The viewport a layout stands beside, by its id and by the node this pass recorded it as.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewportAt {
    pub(crate) id: WidgetId,
    pub(crate) node: NodeId,
}

impl LayoutDef {
    /// Puts `layout` and its `list` into the store of its type in `stores`.
    pub(super) fn store<L: Layout>(
        stores: &mut TypeSlots<dyn LayoutStore>,
        viewport: Option<ViewportAt>,
        layout: L,
        list: impl IntoIterator<Item = EntryOf<L>>,
    ) -> Self {
        let (store, LayoutsOf { layouts, entries }) =
            stores.store_of::<LayoutsOf<L>>(|layouts| layouts);
        let start = entries.len();
        entries.extend(list);
        let list = Span::try_from(start..entries.len()).expect("a plane's lists end within u32");
        let mut hasher = Hasher::new();
        #[expect(clippy::disallowed_methods, reason = "hashed, and nothing is erased")]
        TypeId::of::<L>().hash(&mut hasher);
        hasher.write(bytemuck::bytes_of(&layout));
        list.len.hash(&mut hasher);
        hasher.write(bytemuck::cast_slice(&entries[list.range()]));
        viewport.map(|viewport| viewport.id).hash(&mut hasher);
        let idx = layouts.len() as u32;
        layouts.push(ListedLayout { layout, list });
        Self {
            viewport: viewport.map(|viewport| viewport.node),
            hash: ContentHash::finish(&hasher),
            layout: Slot { store, idx },
        }
    }

    #[inline]
    pub(super) fn layout<'t>(&self, stores: &'t TypeSlots<dyn LayoutStore>) -> StoredLayout<'t> {
        StoredLayout {
            store: stores.get(self.layout.store),
            idx: self.layout.idx as usize,
        }
    }
}
