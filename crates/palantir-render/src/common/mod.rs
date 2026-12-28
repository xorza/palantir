//! What the renderer keeps its resources in, and how it waits on wgpu's requests. A leaf, as core's
//! `common` is.

pub(crate) mod clock_sweep;
pub(crate) mod executor;
pub(crate) mod expiry_window;
pub(crate) mod generational_slab;
pub(crate) mod keyed_slab;
