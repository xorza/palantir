//! [`PaintCtx`]: what a painting host lends a frame.

use palantir_render::parts::{Frontend, WgpuBackend};

/// What a painting host lends a frame: its one frontend, for as long as the built frame lives, and
/// its backend, for the build alone.
#[derive(Debug)]
pub(crate) struct PaintCtx<'f, 'b> {
    pub(crate) frontend: &'f mut Frontend,
    pub(crate) backend: &'b mut WgpuBackend,
}
