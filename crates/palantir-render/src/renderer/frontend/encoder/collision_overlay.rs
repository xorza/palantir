//! The explicit-`WidgetId` collision overlay, in every build: a duplicate id shares a widget's
//! state between two call sites, and a bug that shows beats one that only logs
//! (`Forest::report_explicit_collision`).

use crate::renderer::frontend::FrameScene;
use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
use crate::renderer::frontend::payload::brush_source::BrushSource;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
use palantir_core::parts::{LoweredBorder, PlacedBox, PlacedClosed, RgbaF16};
use palantir_core::{Border, Corners, RgbaF32};

/// Magenta, distinct from the red damage-rect overlay. Painted unclipped after every layer.
const BORDER: Border = Border::new(RgbaF32::srgb(1.0, 0.0, 1.0), 3.0);

/// Final pass: a magenta outline per explicit-id collision recorded this frame, over everything,
/// with no scissor or transform, so each outline is the node's unclipped screen rect. `NodeId`s are
/// precomputed at recording time (`SeenIds.cur`).
pub(super) fn emit(scene: &FrameScene<'_>, out: &mut impl PaintSink) {
    for record in &scene.forest.collisions {
        for endpoint in [record.first, record.second] {
            let rect = scene.layout[endpoint.plane].rect[endpoint.node.idx()];
            let entry = scene.cascade.entry(endpoint);
            let screen = entry.transform.apply_rect(rect);
            out.draw(
                DrawClosedPayload {
                    geometry: PlacedClosed::Box(PlacedBox {
                        rect: screen,
                        corners: Corners::ZERO,
                    }),
                    paint: ClosedFill::new(
                        BrushSource::Solid(RgbaF16::TRANSPARENT),
                        LoweredBorder::lower(BORDER),
                    ),
                },
                DrawAnimation::STILL,
            );
        }
    }
}
