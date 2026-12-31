//! [`WidgetLayout`]: what a widget's inside is laid out by, given to its record.

use crate::panels::layers::Layers;
use crate::panels::layout::Layout;
use crate::panels::layout_store::EntryOf;
use crate::panels::layout_with::LayoutWith;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::scene::forest::Forest;

/// How the inside of a widget is laid out, the argument of [`Widget::record`] that says so:
///
/// - [`Leaf`], for a widget as large as the text it draws;
/// - [`Layers`], each child over the one before;
/// - any [`Layout`] that reads no list, one of your own among them, by itself;
/// - a [`Layout`] with what it reads beside its settings, by [`Layout::with_list`] or
///   [`Layout::beside`].
///
/// Sealed: a panel of your own is a [`Layout`].
///
/// [`Widget::record`]: crate::widget::Widget::record
pub trait WidgetLayout: sealed::Store {}

impl<L: sealed::Store> WidgetLayout for L {}

/// A widget with no children, as large as the text it draws. Any other shape takes the size the
/// widget has. A widget recorded in its body panics; an overlay opened there does not, as it is no
/// child.
#[derive(Clone, Copy, Debug)]
pub struct Leaf;

pub(crate) mod sealed {
    use crate::primitives::layout::node_layout::NodeLayout;
    use crate::scene::forest::Forest;

    #[expect(
        unnameable_types,
        reason = "sealed: code outside the crate may use it, never name or implement it"
    )]
    pub trait Store {
        /// Puts what a pass reads of the layout into the plane `forest` records.
        #[track_caller]
        fn store(self, forest: &mut Forest) -> NodeLayout;
    }
}

impl sealed::Store for Leaf {
    #[inline]
    fn store(self, _: &mut Forest) -> NodeLayout {
        NodeLayout::Leaf
    }
}

impl sealed::Store for Layers {
    #[inline]
    fn store(self, _: &mut Forest) -> NodeLayout {
        NodeLayout::Layers(self.child_align)
    }
}

impl<L: Layout<List = ()>> sealed::Store for L {
    #[track_caller]
    fn store(self, forest: &mut Forest) -> NodeLayout {
        LayoutWith::new(self, []).store(forest)
    }
}

impl<L: Layout, I: IntoIterator<Item = EntryOf<L>>> sealed::Store for LayoutWith<L, I> {
    #[track_caller]
    fn store(self, forest: &mut Forest) -> NodeLayout {
        let Self {
            layout,
            list,
            viewport,
        } = self;
        NodeLayout::Stored(forest.push_layout(viewport, layout, list))
    }
}
