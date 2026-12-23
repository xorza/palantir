//! The explicit-`WidgetId` collision overlay, in every build: a duplicate id shares a widget's
//! state between two call sites, and a bug that shows beats one that only logs
//! (`Forest::report_explicit_collision`).

use crate::primitives::color::RgbaF32;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::paint::border::Border;
use crate::renderer::frontend::FrameScene;
use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
use crate::renderer::frontend::payload::brush_source::BrushSource;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
use crate::shape::geometry::box_geometry::PlacedBox;
use crate::shape::geometry::closed_geometry::PlacedClosed;
use crate::shape::paint::lowered_border::LoweredBorder;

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
