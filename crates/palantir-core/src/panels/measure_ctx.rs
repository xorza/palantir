//! [`MeasureCtx`]: what a layout has at hand as it sizes a widget.

use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::own_size::OwnSize;

/// What [`Layout::measure`] and [`Layout::content_size`] read and work in.
#[derive(Debug)]
pub struct MeasureCtx<'a, 'c, L: Layout> {
    /// The size the widget was set to.
    pub own: OwnSize<'a>,
    /// The list the widget was given.
    pub list: &'a L::List,
    /// What [`Layout::place`] gets, empty as a run begins. A run for a content size keeps nothing,
    /// whatever it leaves here.
    pub kept: &'a mut L::Kept,
    /// As an earlier run left it, one of another widget too.
    pub work: &'a mut L::Work,
    /// The children, each to be measured once.
    pub children: &'a mut MeasuredChildren<'c>,
}
