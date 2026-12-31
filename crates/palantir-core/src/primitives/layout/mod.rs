//! The vocabulary a node declares layout in (sizing, alignment, clipping, panned axes, overlay
//! placement), the bounds screens the pass math trusts, and the [`offer`] a measure's answer holds
//! under.
//!
//! The passes in [`crate::layout`] read it; the little behavior here is how a child takes a slot,
//! overlay placement beside an anchor, and what counts as a usable bound.

pub(crate) mod align;
pub(crate) mod anchor;
pub(crate) mod axis;
pub(crate) mod bounds_extras;
pub(crate) mod clip_mode;
pub(crate) mod layout_child;
pub(crate) mod layout_core;
pub(crate) mod len_req;
pub(crate) mod measured;
pub(crate) mod node_layout;
pub(crate) mod node_settings;
pub(crate) mod offer;
pub(crate) mod packed_layout_meta;
pub(crate) mod placed_child;
pub(crate) mod placement;
pub(crate) mod room;
pub(crate) mod scroll_axes;
pub(crate) mod sizing;
pub(crate) mod visibility;
