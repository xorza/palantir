//! One shaped-text run draw.

use crate::renderer::frontend::paint_sink::{PaintPayload, PaintSink};
use crate::renderer::frontend::payload::spin::Spin;
use palantir_core::parts::{RgbaF16, ShapedTextRef};
use palantir_core::{Rect, Spacing};

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawTextPayload {
    /// The measured block, which places the glyphs.
    pub rect: Rect,
    /// How far the glyphs' ink reaches past `rect`, in its units; the run's scissor covers it.
    pub ink: Spacing,
    pub color: RgbaF16,
    pub text: ShapedTextRef,
}

impl PaintPayload for DrawTextPayload {
    /// This draw with alpha scaled by `by`, for the [`PaintSink`] gate.
    #[inline]
    fn faded(self, by: f32) -> Self {
        Self {
            color: self.color.faded(by),
            ..self
        }
    }

    /// Paints nothing for a zero-extent rect or fully transparent color.
    #[inline]
    fn is_noop(&self) -> bool {
        self.rect.is_paint_empty() || self.color.is_noop()
    }

    fn paint(self, spin: Option<Spin>, sink: &mut impl PaintSink) {
        sink.text(self, spin);
    }
}
