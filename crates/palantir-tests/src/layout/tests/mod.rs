//! The layouts against each other and against text that wraps. A test on `LayoutRig` has no widget
//! default to move an expectation; one that reads paint calls or the shaper's cache across frames
//! runs a `Harness`.

pub(crate) mod arrange_axis;
pub(crate) mod as_two_widgets;
pub(crate) mod convergence;
pub(crate) mod fill_propagation;
pub(crate) mod measure_cache;
pub(crate) mod no_overlap;
pub(crate) mod placing;
pub(crate) mod random_trees;
pub(crate) mod stretch_semantics;
pub(crate) mod support;
pub(crate) mod text_wrap;
pub(crate) mod viewport;
