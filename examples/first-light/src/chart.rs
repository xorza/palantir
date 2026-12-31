//! What the drawn parts share: a box at its own size, a line and the light under it.

use palantir::Recording;
use palantir::glam::Vec2;
use palantir::{
    Canvas, Configure, LineJoin, Mesh, Response, RgbaF32, Sense, Shape, Size, SizeSpec, Stroke,
    WidgetId,
};

use crate::action::Ui;

/// Record a box under `id` that fills what its parent has left, and draw in it. The size is the one
/// it is shown at: a resize records once more, so no frame draws for another size.
pub(crate) fn show(
    ui: &mut Ui,
    id: WidgetId,
    sense: Sense,
    draw: impl FnOnce(&mut Ui, Size),
) -> Response {
    let size = ui.tracked_size(id);
    Canvas::new()
        .id(id)
        .size(SizeSpec::FILL)
        .sense(sense)
        .show(ui, |canvas| {
            if let Some(size) = size {
                draw(canvas.ui(), size);
            }
        })
        .response
}

pub(crate) fn line(ui: &mut Ui, points: &[Vec2], color: RgbaF32, width: f32) {
    if points.len() > 1 {
        let stroke = Stroke::new(color, width).with_join(LineJoin::Round);
        ui.add_shape(Shape::polyline(points), stroke);
    }
}

/// Fill from `points` down to `foot` in `color`, which fades out on the way.
pub(crate) fn fill_under(ui: &mut Ui, id: WidgetId, points: &[Vec2], foot: f32, color: RgbaF32) {
    // Kept in the window under `id`, so a frame allocates no new one.
    ui.with_state(id, |ui, fill: &mut Mesh| {
        fill.clear();
        for (idx, &point) in points.iter().enumerate() {
            let top = fill.add_vertex(point, color);
            let under = fill.add_vertex(Vec2::new(point.x, foot), color.with_alpha(0.0));
            if idx > 0 {
                fill.add_triangle(top - 2, top, under);
                fill.add_triangle(top - 2, under, under - 2);
            }
        }
        ui.add_shape(Shape::mesh(fill), RgbaF32::WHITE);
    });
}
