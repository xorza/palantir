//! [`PlaceCtx`]: what a layout has at hand as it puts the children of a widget.

use crate::panels::layout::Layout;
use crate::panels::own_size::OwnSize;
use crate::panels::placed_children::PlacedChildren;

/// What [`Layout::place`] reads and works in.
#[derive(Debug)]
pub struct PlaceCtx<'a, 'c, L: Layout> {
    /// The size the widget was set to.
    pub own: OwnSize<'a>,
    /// The list the widget was given.
    pub list: &'a L::List,
    /// What the last [`Layout::measure`] left, which may have run in an earlier frame and for
    /// another size than the widget got. So keep what holds at any size: what a column needs, not
    /// how wide it is.
    pub kept: &'a L::Kept,
    /// As an earlier run left it, one of another widget too.
    pub work: &'a mut L::Work,
    /// The children, each to be put in its rect.
    pub children: &'a mut PlacedChildren<'c>,
}
