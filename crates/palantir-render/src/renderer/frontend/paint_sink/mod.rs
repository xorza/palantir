//! The encoder's output surface.
//!
//! [`PaintSink`] is the one interface the [`Encoder`] paints through. In production the only sink
//! of a painted frame is `ComposeSession`, which composes each call straight into a
//! `RenderBuffer`; `DrawnSink` keeps a widget's draws for a test to read, and tests and benches
//! add a capturing sink (`capture`).
//!
//! A sink implements the raw half, one method per payload kind. The encoder calls the provided
//! [`PaintSink::draw`] gate, which fades a [`PaintPayload`], tests `is_noop` and forwards it with
//! its turn or does nothing, so there is one gate for every kind. A payload holds no turn: the
//! turn is the paint animation's, which the gate alone hands the sink.
//!
//! The encoder is generic over the sink, not `&mut dyn PaintSink`, so the gates inline.
//!
//! ## The payloads are a seam
//!
//! The encoder lowers each shape to a `Draw*Payload` and paints it through [`PaintSink`], not
//! straight into the `RenderBuffer`, so the composer can be driven alone: `PaintCapture` records
//! one frame's stream once, and the composer's tests and benches replay it with no scene, layout
//! or encoder in front. Refused: lowering into the rows directly, as egui's tessellator writes
//! its meshes and vello's encoding its scene, which makes every composer test build a scene and
//! every composer bench time the encoder too. Cost: the payload types, and the sink the encoder
//! is generic over, which a shipped build compiles twice, for `ComposeSession` and `DrawnSink`.
//!
//! ## Noop policy
//!
//! The canonical statement of the pipeline's tier policy; other tiers point here and document
//! only which values they consider invisible.
//!
//! 1. **Primitives** (`RgbaF32`, `Border`, `Shadow`, `Brush`, ...) answer whether a value is
//!    invisible.
//! 2. **Authoring shapes** (a draw that paints nothing at `RecordStore::record`;
//!    `Chrome::is_noop` at `Tree::open_node`) skip lowering work, which a payload-level gate
//!    cannot, since the work has already happened.
//! 3. **Lowered payloads** ([`PaintPayload::is_noop`], called from the [`PaintSink::draw`] gate)
//!    are the single correctness gate; callers do not pre-check for it. The encoder skips a shape
//!    its paint animation has faded out before it lowers it, an optimization of tier 2's kind.
//!
//! Tier 2 is an optimization, tier 3 correctness. The gate is bypassable (`sink.fill(payload,
//! spin)` compiles anywhere); `PaintCapture::replay` does so because its input already passed.
//!
//! Exception: a polyline asserts its geometry before gating ([`PaintPayload::check`]).
//! `RecordStore::record` drops those conditions at tier 2 and nothing between the tiers can
//! invalidate them, so a degenerate polyline here is a broken contract. The gate still drops the
//! payload's own no-ops.
//!
//! [`Encoder`]: crate::renderer::frontend::encoder::Encoder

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
use palantir_core::TranslateScale;
use palantir_core::parts::{NodeId, Tree};

/// Sink for one frame's lowered paint operations, in authoring order. The required methods are
/// what a sink implements, each draw with its paint animation's turn, `None` when still; the
/// provided [`Self::draw`] gate is what the encoder paints through, and no sink overrides it.
pub(crate) trait PaintSink {
    /// The draws until the next call are those of `node`, a node of `tree`. Only a sink that says
    /// who drew what reads it.
    #[inline]
    fn painter(&mut self, tree: &Tree, node: NodeId) {
        let _ = (tree, node);
    }

    /// Push a clip region. `payload.corners` is zero for a rect clip.
    fn push_clip(&mut self, payload: PushClipPayload);

    fn pop_clip(&mut self);

    fn push_transform(&mut self, transform: TranslateScale);

    fn pop_transform(&mut self);

    /// Paint a fill and a border over a box or a triangle.
    fn fill(&mut self, payload: DrawClosedPayload<ClosedFill>, spin: Option<Spin>);

    /// Paint a box's drop or inset shadow.
    fn shadow(&mut self, payload: DrawShadowPayload, spin: Option<Spin>);

    fn text(&mut self, payload: DrawTextPayload, spin: Option<Spin>);

    /// Paint a mesh against vertices and indices already staged in
    /// `RecordStore.mesh_vertices` and `RecordStore.mesh_idxs`.
    fn mesh(&mut self, payload: DrawMeshPayload, spin: Option<Spin>);

    /// Paint a stroke along a cubic, an arc or a polyline; a polyline's points and colors are
    /// already staged, their counts checked upstream.
    fn stroke(&mut self, payload: DrawStrokePayload, spin: Option<Spin>);

    /// Paint an image over a box or a triangle, and the `GpuView` it composites, if any.
    fn image(&mut self, payload: DrawClosedPayload<ClosedImage>, spin: Option<Spin>);

    /// Paint a baked icon: the sink records which icon at which logical rect; the backend
    /// rasterizes it once the physical size is known.
    fn icon(&mut self, payload: DrawIconPayload, spin: Option<Spin>);

    /// Paint an effect over a box or a triangle: an app's paint, or a box's material.
    fn effect(&mut self, payload: DrawClosedPayload<ClosedEffect>, spin: Option<Spin>);

    /// The gate the encoder paints through: fade and turn `payload` by `animation`, drop it where
    /// it paints nothing, else hand it to the method of its kind. A parameter, so an encoder arm
    /// cannot forget to fade or to turn. A draw at full opacity takes no fade, the one test of it
    /// for every kind.
    #[inline]
    fn draw(&mut self, payload: impl PaintPayload, animation: DrawAnimation)
    where
        Self: Sized,
    {
        let DrawAnimation { alpha, spin } = animation;
        payload.check();
        let payload = if alpha == 1.0 {
            payload
        } else {
            payload.faded(alpha)
        };
        if payload.is_noop() {
            return;
        }
        payload.paint(spin, self);
    }
}

/// What a paint animation does to one draw this frame, as the gate ([`PaintSink::draw`]) applies
/// it: its opacity, `1.0` when still, and its turn. Refused: a turn passed by hand in each arm;
/// `PaintMod`, the cursor's sample, which holds the rotation and the time, not the pivot a draw
/// turns about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrawAnimation {
    pub(crate) alpha: f32,
    pub(crate) spin: Option<Spin>,
}

impl DrawAnimation {
    /// No fade and no turn.
    pub(crate) const STILL: Self = Self {
        alpha: 1.0,
        spin: None,
    };
}

/// A lowered draw: it fades, says whether it paints, and names the [`PaintSink`] method that
/// takes it, so one gate ([`PaintSink::draw`]) serves every kind.
pub(crate) trait PaintPayload: Sized {
    fn faded(self, by: f32) -> Self;

    /// Whether it paints nothing, the one correctness gate (module docs, tier 3).
    fn is_noop(&self) -> bool;

    /// Hand it, turned by `spin`, to the method of `sink` that takes its kind.
    fn paint(self, spin: Option<Spin>, sink: &mut impl PaintSink);

    /// Assert what upstream guarantees of it, ahead of the gate; nothing by default.
    fn check(&self) {}
}

#[cfg(test)]
mod tests;
