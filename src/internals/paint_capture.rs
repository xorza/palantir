//! Capturing [`PaintSink`] for tests and benches: [`PaintCapture`] holds the call sequence as
//! owned values, and [`PaintCapture::replay`] feeds it to another sink so the compose bench can
//! time compose alone. "Capture", not "record", which the crate spends on authoring. It sits below
//! the `draw` no-op gate, so equal captures mean equal painted operations.

use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::renderer::frontend::paint_sink::PaintSink;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::ClosedEffect;
use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
use crate::renderer::frontend::payload::draw_closed_payload::closed_image::ClosedImage;
use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
use crate::renderer::frontend::payload::draw_shadow_payload::DrawShadowPayload;
use crate::renderer::frontend::payload::draw_stroke_payload::DrawStrokePayload;
use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
use crate::renderer::frontend::payload::spin::Spin;

/// One recorded [`PaintSink`] call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PaintCall {
    PushClip(PushClipPayload),
    PushTransform(TranslateScale),
    Fill(DrawClosedPayload<ClosedFill>, Option<Spin>),
    Shadow(DrawShadowPayload, Option<Spin>),
    Text(DrawTextPayload, Option<Spin>),
    Mesh(DrawMeshPayload, Option<Spin>),
    Stroke(DrawStrokePayload, Option<Spin>),
    Icon(DrawIconPayload, Option<Spin>),
    Image(DrawClosedPayload<ClosedImage>, Option<Spin>),
    Effect(DrawClosedPayload<ClosedEffect>, Option<Spin>),
    PopClip,
    PopTransform,
}

impl PaintCall {
    /// Pushes this call into `sink` through the required half; see [`PaintCapture::replay`].
    fn replay_into(&self, sink: &mut impl PaintSink) {
        match *self {
            Self::PushClip(clip) => sink.push_clip(clip),
            Self::PushTransform(transform) => sink.push_transform(transform),
            Self::Fill(payload, spin) => sink.fill(payload, spin),
            Self::Shadow(payload, spin) => sink.shadow(payload, spin),
            Self::Text(payload, spin) => sink.text(payload, spin),
            Self::Mesh(payload, spin) => sink.mesh(payload, spin),
            Self::Stroke(payload, spin) => sink.stroke(payload, spin),
            Self::Icon(payload, spin) => sink.icon(payload, spin),
            Self::Image(payload, spin) => sink.image(payload, spin),
            Self::Effect(payload, spin) => sink.effect(payload, spin),
            Self::PopClip => sink.pop_clip(),
            Self::PopTransform => sink.pop_transform(),
        }
    }
}

impl PaintSink for PaintCapture {
    fn push_clip(&mut self, clip: PushClipPayload) {
        self.calls.push(PaintCall::PushClip(clip));
    }

    fn push_transform(&mut self, transform: TranslateScale) {
        self.calls.push(PaintCall::PushTransform(transform));
    }

    fn fill(&mut self, payload: DrawClosedPayload<ClosedFill>, spin: Option<Spin>) {
        self.calls.push(PaintCall::Fill(payload, spin));
    }

    fn shadow(&mut self, payload: DrawShadowPayload, spin: Option<Spin>) {
        self.calls.push(PaintCall::Shadow(payload, spin));
    }

    fn text(&mut self, payload: DrawTextPayload, spin: Option<Spin>) {
        self.calls.push(PaintCall::Text(payload, spin));
    }

    fn mesh(&mut self, payload: DrawMeshPayload, spin: Option<Spin>) {
        self.calls.push(PaintCall::Mesh(payload, spin));
    }

    fn stroke(&mut self, payload: DrawStrokePayload, spin: Option<Spin>) {
        self.calls.push(PaintCall::Stroke(payload, spin));
    }

    fn icon(&mut self, payload: DrawIconPayload, spin: Option<Spin>) {
        self.calls.push(PaintCall::Icon(payload, spin));
    }

    fn image(&mut self, payload: DrawClosedPayload<ClosedImage>, spin: Option<Spin>) {
        self.calls.push(PaintCall::Image(payload, spin));
    }

    fn effect(&mut self, payload: DrawClosedPayload<ClosedEffect>, spin: Option<Spin>) {
        self.calls.push(PaintCall::Effect(payload, spin));
    }

    fn pop_clip(&mut self) {
        self.calls.push(PaintCall::PopClip);
    }

    fn pop_transform(&mut self) {
        self.calls.push(PaintCall::PopTransform);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PaintCapture {
    pub(crate) calls: Vec<PaintCall>,
}

impl PaintCapture {
    /// Pushes the sequence into `sink` through the required half, below the
    /// no-op gate, so replay reproduces the stream exactly. Only sound for
    /// calls that came from a recording.
    pub(crate) fn replay(&self, sink: &mut impl PaintSink) {
        for call in &self.calls {
            call.replay_into(sink);
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::internals::paint_capture::{PaintCall, PaintCapture};
    use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
    use crate::renderer::frontend::payload::draw_closed_payload::closed_image::ClosedImage;
    use crate::renderer::frontend::payload::draw_stroke_payload::DrawStrokePayload;
    use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
    use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;

    /// Typed reads of one call's payload.
    impl PaintCall {
        pub(crate) const fn kind(&self) -> &'static str {
            match self {
                Self::PushClip(_) => "PushClip",
                Self::PushTransform(_) => "PushTransform",
                Self::Fill(..) => "Fill",
                Self::Shadow(..) => "Shadow",
                Self::Text(..) => "Text",
                Self::Mesh(..) => "Mesh",
                Self::Stroke(..) => "Stroke",
                Self::Icon(..) => "Icon",
                Self::Image(..) => "Image",
                Self::Effect(..) => "Effect",
                Self::PopClip => "PopClip",
                Self::PopTransform => "PopTransform",
            }
        }

        pub(crate) fn as_push_clip(&self) -> Option<&PushClipPayload> {
            match self {
                Self::PushClip(payload) => Some(payload),
                _ => None,
            }
        }

        pub(crate) fn as_text(&self) -> Option<&DrawTextPayload> {
            match self {
                Self::Text(payload, _) => Some(payload),
                _ => None,
            }
        }

        pub(crate) fn as_stroke(&self) -> Option<&DrawStrokePayload> {
            match self {
                Self::Stroke(payload, _) => Some(payload),
                _ => None,
            }
        }

        pub(crate) fn as_image(&self) -> Option<&DrawClosedPayload<ClosedImage>> {
            match self {
                Self::Image(payload, _) => Some(payload),
                _ => None,
            }
        }
    }

    impl PaintCapture {
        /// The calls' kinds in order, so order assertions can tell a parent and child from siblings.
        pub(crate) fn kinds(&self) -> Vec<&'static str> {
            self.calls.iter().map(PaintCall::kind).collect()
        }

        /// Asserts `right` painted the same sequence, reporting the first divergence.
        pub(crate) fn assert_same(&self, right: &Self) {
            let left = self;
            for (i, (l, r)) in left.calls.iter().zip(&right.calls).enumerate() {
                // Compares rendered `Debug`, not `PartialEq`: `NaN != NaN` would fail
                // identical frames and `-0.0 == 0.0` would hide a sign-of-zero drift.
                let (left, right) = (format!("{l:?}"), format!("{r:?}"));
                assert!(
                    left == right,
                    "paint call {i} differs: {} vs {}\n  left:  {left}\n  right: {right}",
                    l.kind(),
                    r.kind(),
                );
            }
            assert_eq!(
                left.calls.len(),
                right.calls.len(),
                "paint call counts differ ({} vs {}); the common prefix matched",
                left.calls.len(),
                right.calls.len(),
            );
        }
    }
}
