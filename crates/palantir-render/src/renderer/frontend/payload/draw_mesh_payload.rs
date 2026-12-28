//! One indexed-triangle mesh draw.

use crate::renderer::frontend::paint_sink::{PaintPayload, PaintSink};
use crate::renderer::frontend::payload::spin::Spin;
use glam::Vec2;
use palantir_core::parts::{FitMap, RgbaF16};
use palantir_core::{Rect, Span};

/// Mesh draw payload: spans into the window's [`RecordStore`] (`meshes`) of vertices as recorded;
/// the composer folds `fit` and `origin` into the per-instance transform, so the vertex stream
/// stays content-stable.
///
/// [`RecordStore`]: palantir_core::parts::RecordStore
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawMeshPayload {
    /// Owner-local AABB of `vertices`, fitted.
    pub bbox: Rect,
    pub origin: Vec2,
    /// Maps a vertex into the owner-local frame.
    pub fit: FitMap,
    pub tint: RgbaF16,
    pub vertices: Span,
    pub idxs: Span,
}

impl PaintPayload for DrawMeshPayload {
    /// This draw with alpha scaled by `by`, for the [`PaintSink`] gate.
    #[inline]
    fn faded(self, by: f32) -> Self {
        Self {
            tint: self.tint.faded(by),
            ..self
        }
    }

    /// Paints nothing with empty vertices, under one triangle, a non-multiple-of-3 index count, or
    /// a transparent tint.
    #[inline]
    fn is_noop(&self) -> bool {
        self.vertices.len == 0
            || self.idxs.len < 3
            || !self.idxs.len.is_multiple_of(3)
            || self.tint.is_noop()
    }

    fn paint(self, spin: Option<Spin>, sink: &mut impl PaintSink) {
        sink.mesh(self, spin);
    }
}
