//! The tab widgets: the chip row alone, and the page view over it.
//!
//! [`TabStrip`](tab_strip::TabStrip) is shared with the dock, which records it for every pane, so
//! every strip is one control with one theme. [`TabbedView`](tabbed_view::TabbedView) is a strip
//! over a content area, a peer of [`DockView`](crate::DockView), not a step
//! toward it.

pub(crate) mod tabs_theme;

pub(crate) mod reindex;
pub(crate) mod tab_carry;
pub(crate) mod tab_chip;
pub(crate) mod tab_item;
pub(crate) mod tab_key;
pub(crate) mod tab_move;
pub(crate) mod tab_operation;
pub(crate) mod tab_strip;
pub(crate) mod tabbed_view;

#[cfg(test)]
mod tests;
