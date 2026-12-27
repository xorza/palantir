//! [`ToneView`]: the curve a person bends and the count of the print's tones.

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    Configure, CursorIcon, LineJoin, Mesh, Panel, Rect, RgbaF32, Sense, Shape, Size, SizeSpec,
    Stroke, WidgetId,
};

use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::samples::develop::curve::Curve;
use crate::samples::develop::print::TONES;
use crate::samples::develop::recipe::Channel;

pub(super) fn curve_id() -> WidgetId {
    WidgetId::from_hash("showcase::develop::curve")
}

fn histogram_id() -> WidgetId {
    WidgetId::from_hash("showcase::develop::histogram")
}

/// Its buffers are kept, so a frame allocates none.
#[derive(Debug, Default)]
pub(super) struct ToneView {
    /// The point the press holds.
    grabbed: Option<usize>,
    line: Vec<Vec2>,
    fill: Mesh,
}

/// The curve's square of tones in its box, y up.
#[derive(Clone, Copy, Debug)]
struct Plane {
    size: Size,
}

impl Plane {
    /// Room for a point that stands on an edge.
    const INSET: f32 = 8.0;

    const fn span(self) -> Vec2 {
        Vec2::new(
            self.size.w - 2.0 * Self::INSET,
            self.size.h - 2.0 * Self::INSET,
        )
    }

    fn place(self, tone: Vec2) -> Vec2 {
        Vec2::splat(Self::INSET) + Vec2::new(tone.x, 1.0 - tone.y) * self.span()
    }

    fn tone(self, at: Vec2) -> Vec2 {
        let share = (at - Vec2::splat(Self::INSET)) / self.span();
        Vec2::new(share.x, 1.0 - share.y)
    }
}

impl ToneView {
    /// How near a press takes hold of a point, in px.
    const REACH: f32 = 14.0;
    const STEPS: u8 = 64;

    /// What the pointer does to `curve`: a press takes the point near it, or puts one there; it goes
    /// where the pointer goes, and a double click takes it away.
    pub(super) fn edit(&mut self, ui: &Ui, curve: &mut Curve) {
        let response = ui.response_for(curve_id());
        let (Some(at), Some(rect)) = (response.pointer_local, response.layout_rect) else {
            self.grabbed = None;
            return;
        };
        if !response.is_pressed() {
            self.grabbed = None;
            return;
        }
        let plane = Plane { size: rect.size };
        if response.left.pressed() {
            let near = curve
                .points()
                .iter()
                .position(|&point| plane.place(point).distance(at) <= Self::REACH);
            if let Some(idx) = near
                && response.left.press_count() == 2
            {
                curve.remove(idx);
                self.grabbed = None;
                return;
            }
            self.grabbed = near.or_else(|| curve.insert(plane.tone(at)));
        }
        if let Some(idx) = self.grabbed {
            curve.move_point(idx, plane.tone(at));
        }
    }

    pub(super) fn curve(&mut self, ui: &mut Ui, k: Kit, curve: &Curve, channel: Channel) {
        let size = ui.tracked_size(curve_id());
        let shown = Panel::canvas()
            .id(curve_id())
            .size(SizeSpec::FILL)
            .sense(Sense::DRAG)
            .show(ui, |ui| {
                let Some(size) = size else { return };
                let plane = Plane { size };
                let fine = Stroke::new(k.t.hairline, 1.0);
                for quarter in 0..=4_u8 {
                    let at = f32::from(quarter) / 4.0;
                    for (from, to) in [
                        (Vec2::new(at, 0.0), Vec2::new(at, 1.0)),
                        (Vec2::new(0.0, at), Vec2::new(1.0, at)),
                    ] {
                        ui.add_shape(Shape::line(plane.place(from), plane.place(to)), fine);
                    }
                }
                self.line.clear();
                self.line.extend((0..=Self::STEPS).map(|step| {
                    let x = f32::from(step) / f32::from(Self::STEPS);
                    plane.place(Vec2::new(x, curve.at(x)))
                }));
                let ink = match channel {
                    Channel::All => k.t.ink,
                    Channel::Red => k.swatch.red,
                    Channel::Green => k.swatch.lime,
                    Channel::Blue => k.swatch.teal,
                };
                let stroke = Stroke::new(ink, 2.0).with_join(LineJoin::Round);
                ui.add_shape(Shape::polyline(&self.line), stroke);
                for (idx, &point) in curve.points().iter().enumerate() {
                    let held = self.grabbed == Some(idx);
                    let width = if held { 12.0 } else { 9.0 };
                    let round = Rect::from_center_size(plane.place(point), Size::new(width, width));
                    ui.add_shape(Shape::circle().at(round), k.t.ground);
                    ui.add_shape(Shape::circle().at(round), Stroke::new(ink, 2.0));
                }
            })
            .response;
        if shown.is_pressed() {
            ui.request_cursor(CursorIcon::Grabbing);
        } else if shown.hovered() {
            ui.request_cursor(CursorIcon::Crosshair);
        }
    }

    /// The three channels' counts over each other, dark at the left.
    pub(super) fn histogram(&mut self, ui: &mut Ui, k: Kit, tones: &[[u32; TONES]; 3]) {
        let size = ui.tracked_size(histogram_id());
        Panel::canvas()
            .id(histogram_id())
            .size(SizeSpec::FILL)
            .margin(M.space.md)
            .show(ui, |ui| {
                let Some(size) = size else { return };
                // The two ends hold what a print cuts off, which would flatten all the rest.
                let most = tones
                    .iter()
                    .flat_map(|tones| &tones[1..TONES - 1])
                    .fold(1, |most, &count| most.max(count));
                let inks = [k.swatch.red, k.swatch.lime, k.swatch.teal];
                for (tones, ink) in tones.iter().zip(inks) {
                    self.fill_under(size, tones, most);
                    ui.add_shape(Shape::mesh(&self.fill), ink.with_alpha(0.5));
                }
            });
    }

    fn fill_under(&mut self, size: Size, tones: &[u32; TONES], most: u32) {
        self.fill.clear();
        let mut before = None;
        for (tone, &count) in tones.iter().enumerate() {
            let x = size.w * tone as f32 / (TONES - 1) as f32;
            // By the root, so one tone a sky is full of does not hide the others.
            let share = (count as f32 / most as f32).min(1.0).sqrt();
            let top = Vec2::new(x, size.h * (1.0 - share));
            let top = self.fill.add_vertex(top, RgbaF32::WHITE);
            let foot = self.fill.add_vertex(Vec2::new(x, size.h), RgbaF32::WHITE);
            if let Some((top_before, foot_before)) = before {
                self.fill.add_triangle(top_before, top, foot);
                self.fill.add_triangle(top_before, foot, foot_before);
            }
            before = Some((top, foot));
        }
    }
}
