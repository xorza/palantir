//! [`BuildCtx`]: what a frame that paints builds with.

use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
use crate::renderer::frontend::Frontend;

/// What a frame that paints builds with, past its record: the frontend every window composes
/// through, the backend's pool with the placements its shadow cutouts plan in, whose row table its
/// gradients take rows in, and the display frame its submit will belong to, which a build that
/// paints moves the pool to first. Refused: the pool moved before every build, which a still frame
/// left a frame ahead of the last it drew, so a purge took what that frame drew.
#[derive(Debug)]
pub(crate) struct BuildCtx<'f, 'p> {
    pub(crate) frontend: &'f mut Frontend,
    pub(crate) placing: CutoutPlacing<'p>,
    pub(crate) frame: u64,
}
