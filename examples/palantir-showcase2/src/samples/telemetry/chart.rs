//! [`Chart`]: a box that charts are drawn in, at its own size.

use std::ops::RangeInclusive;

use palantir::glam::Vec2;
use palantir::{Canvas, Configure, Response, Sense, Shape, Size, SizeSpec, Stroke, WidgetId};

use crate::action::Ui;
use crate::look::kit::Kit;

/// The room at a chart's left for the names of its levels.
pub(super) const GUTTER: f32 = 36.0;

/// The room at its right for half the name of its last hour.
pub(super) const END: f32 = 18.0;

/// A box of the layout and the values it spans from its lower edge to its upper one; along it, 0 to
/// 1 runs from the gutter to the room at the end.
#[derive(Clone, Copy, Debug)]
pub(super) struct Chart {
    size: Size,
    low: f32,
    high: f32,
}

impl Chart {
    /// Record the box under `id` and draw in it. Its size decides where a point goes, so it is
    /// tracked: a resize records once more, and no frame shows a chart of another size.
    pub(super) fn show(
        ui: &mut Ui,
        id: WidgetId,
        sense: Sense,
        span: RangeInclusive<f32>,
        draw: impl FnOnce(&mut Ui, Self),
    ) -> Response {
        let size = ui.tracked_size(id);
        Canvas::new()
            .id(id)
            .size(SizeSpec::FILL)
            .sense(sense)
            .show(ui, |canvas| {
                if let Some(size) = size {
                    let (low, high) = span.into_inner();
                    draw(canvas.ui(), Self { size, low, high });
                }
            })
            .response
    }

    pub(super) const fn size(&self) -> Size {
        self.size
    }

    pub(super) fn place(&self, along: f32, value: f32) -> Vec2 {
        let up = (value - self.low) / (self.high - self.low);
        Vec2::new(
            GUTTER + along * (self.size.w - GUTTER - END),
            (1.0 - up) * self.size.h,
        )
    }

    /// How far along a chart `width` px wide its point `x` lies.
    pub(super) const fn along(width: f32, x: f32) -> f32 {
        ((x - GUTTER) / (width - GUTTER - END)).clamp(0.0, 1.0)
    }

    /// A level line across the chart, its name in the gutter.
    pub(super) fn level(&self, ui: &mut Ui, k: Kit, value: f32, name: &'static str) {
        let style = k.t.caption();
        let origin = Vec2::new(0.0, self.place(0.0, value).y - 0.7 * style.font_size);
        ui.add_shape(
            Shape::text(name, style.font()).at_origin(origin),
            k.t.ink_faint,
        );
        let ends = [0.0, 1.0].map(|along| self.place(along, value));
        ui.add_shape(
            Shape::line(ends[0], ends[1]),
            Stroke::new(k.t.hairline, 1.0),
        );
    }
}

#[cfg(test)]
mod tests {
    use palantir::Size;
    use palantir::glam::Vec2;

    use crate::samples::telemetry::chart::{Chart, END, GUTTER};

    /// On 200 px beside the gutter × 100 px, over 1 to 3: 1 lies on the lower edge, 3 on the upper, 2
    /// halfway; and a point's place along is where it was put.
    #[test]
    fn a_value_has_its_place() {
        let chart = Chart {
            size: Size::new(GUTTER + 200.0 + END, 100.0),
            low: 1.0,
            high: 3.0,
        };
        assert_eq!(chart.place(0.0, 1.0), Vec2::new(GUTTER, 100.0));
        assert_eq!(chart.place(1.0, 3.0), Vec2::new(GUTTER + 200.0, 0.0));
        assert_eq!(chart.place(0.25, 2.0), Vec2::new(GUTTER + 50.0, 50.0));
        assert_eq!(Chart::along(GUTTER + 200.0 + END, GUTTER + 50.0), 0.25);
        assert_eq!(Chart::along(GUTTER + 200.0 + END, 0.0), 0.0);
    }
}
