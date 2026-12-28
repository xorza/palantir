//! [`BuildCtx`]: what a frame that paints builds with, of the host's device.

use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
use crate::renderer::frontend::Frontend;

/// What a frame that paints builds with, past its record: the frontend every window composes
/// through, the backend's pool with the placements its shadow cutouts plan in, whose row table its
/// gradients take rows in, and the display frame its submit will belong to, which a build that
/// paints moves the pool to first. Refused: the pool moved before every build, which a still frame
/// left a frame ahead of the last it drew, so a purge took what that frame drew.
#[derive(Debug)]
pub(super) struct BuildCtx<'f, 'p> {
    pub(super) frontend: &'f mut Frontend,
    pub(super) placing: CutoutPlacing<'p>,
    pub(super) display_frame: u64,
}
