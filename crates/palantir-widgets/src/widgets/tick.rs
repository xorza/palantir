//! The tick of a checkbox and of a menu row.

use glam::Vec2;
use palantir_core::widget::Recorder;
use palantir_core::{LineCap, LineJoin, RgbaF32, Shape, Stroke};

use crate::widgets::domain;

/// Paint a tick through `points`, fractions of a box `side` wide, in that box: a stroke `width`
/// wide of `color`.
pub(crate) fn paint(ui: &mut Recorder, points: [Vec2; 3], side: f32, width: f32, color: RgbaF32) {
    let points = points.map(|p| p * side);
    ui.add_shape(
        Shape::polyline(&points),
        Stroke::new(color, domain::length_at_least(width, 0.0))
            .with_cap(LineCap::Round)
            .with_join(LineJoin::Round),
    );
}
