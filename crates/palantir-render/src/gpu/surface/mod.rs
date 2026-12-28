//! Where a frame lands: render targets, window swapchains and their manager, the retained
//! backbuffer and how a frame leaves it, readbacks, and scissors.

pub(crate) mod backbuffer;
pub(crate) mod capture;
pub(crate) mod damage_canvas;
pub(crate) mod owned_target;
pub(crate) mod present_damage;
pub(crate) mod render_target;
pub(crate) mod surface_manager;
pub(crate) mod texel_readback;
pub(crate) mod window_surface;
