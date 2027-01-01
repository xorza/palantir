//! A composer and its buffer, kept across frames as the frontend keeps them.

use crate::internals::paint_capture::PaintCapture;
use crate::renderer::frontend::composer::Composer;
use crate::renderer::frontend::internals::TEST_TEXTURE_LIMIT;
use crate::renderer::render_buffer::RenderBuffer;
use palantir_core::Display;
use palantir_core::parts::{FrameStamp, RecordStore, TextureLimit};
use std::time::Duration;

/// One composer, output buffer and record store reused by every [`Self::compose`], so
/// multi-frame tests and the bench exercise production's buffer reuse.
#[derive(Debug)]
pub(crate) struct ComposeRig {
    pub(crate) composer: Composer,
    pub out: RenderBuffer,
    pub store: RecordStore,
    pub(crate) display: Display,
}

impl ComposeRig {
    /// A rig at the deviceless test texture cap.
    pub(crate) fn new(display: Display) -> Self {
        Self::with_texture_limit(display, TEST_TEXTURE_LIMIT)
    }

    pub(crate) fn with_texture_limit(display: Display, texture_limit: TextureLimit) -> Self {
        let mut composer = Composer::default();
        composer.attach_device(texture_limit);
        Self {
            composer,
            out: RenderBuffer::default(),
            store: RecordStore::default(),
            display,
        }
    }

    /// Compose `recorded` as one frame into [`Self::out`].
    pub(crate) fn compose(&mut self, recorded: &PaintCapture) {
        self.composer
            .begin(
                FrameStamp::new(self.display, Duration::ZERO),
                &self.store,
                &mut self.out,
            )
            .replay_from(recorded);
    }
}
