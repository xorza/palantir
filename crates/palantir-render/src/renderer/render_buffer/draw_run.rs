//! A frame's draws in the order they paint: each a span of one lane's rows under one scissor.

use crate::renderer::render_buffer::paint_tier::PaintTier;
use palantir_core::Span;
use palantir_core::parts::URect;

/// The rows a draw lands in: the quads, the text runs, or one [`PaintTier`]'s rows.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Quad,
    Text,
    Tier(PaintTier),
}

impl Lane {
    pub(crate) const COUNT: usize = 2 + PaintTier::COUNT;

    pub(crate) const fn idx(self) -> usize {
        match self {
            Self::Quad => 0,
            Self::Text => 1,
            Self::Tier(tier) => 2 + tier.idx(),
        }
    }
}

/// A span of one lane's rows the backend draws under one scissor. The composer lists a frame's
/// runs in the order they paint, so the backend replays them as listed, skipping a run whose
/// pixels miss the damage and cutting each scissor by it; a backdrop's barrier is a run's index.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRun {
    pub lane: Lane,
    /// The lane's rows it draws, never empty.
    pub rows: Span,
    /// What cuts its draws, `None` where nothing does: such a run draws under any scissor that
    /// holds its [`Self::bounds`].
    pub scissor: Option<URect>,
    /// The pixels its rows paint, inside its scissor.
    pub bounds: URect,
    /// Its place among the runs of its lane, which the raster backends key the batch they
    /// prepare for it by.
    pub batch: u32,
}
