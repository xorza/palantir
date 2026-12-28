//! One baked-icon draw.

use crate::renderer::frontend::paint_sink::{PaintPayload, PaintSink};
use crate::renderer::frontend::payload::spin::Spin;
use palantir_core::Rect;
use palantir_core::parts::{IconRef, RgbaF16};

/// One baked-icon draw, in logical px; physical box, raster size and atlas slot are decided
/// downstream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawIconPayload {
    pub(crate) rect: Rect,
    pub(crate) icon: IconRef,
    /// Whole tint for a tintable icon, alpha only for a color one.
    pub(crate) tint: RgbaF16,
    /// Draw a color icon as its own luminance.
    pub(crate) desaturate: bool,
}

impl PaintPayload for DrawIconPayload {
    /// This draw with alpha scaled by `by`, for the [`PaintSink`] gate.
    #[inline]
    fn faded(self, by: f32) -> Self {
        Self {
            tint: self.tint.faded(by),
            ..self
        }
    }

    /// Paints nothing for a zero-extent rect or fully transparent tint.
    #[inline]
    fn is_noop(&self) -> bool {
        self.rect.is_paint_empty() || self.tint.is_noop()
    }

    fn paint(self, spin: Option<Spin>, sink: &mut impl PaintSink) {
        sink.icon(self, spin);
    }
}
