//! [`Curve`]: a tone curve through the points a person sets, and the box they set them in.

use std::array;

use palantir::glam::Vec2;
use palantir::{Click, CursorIcon, PointerButton, Rect, Sense, Shape, Size, Stroke, WidgetId};

use crate::app::{Action, Ui};
use crate::chart;
use crate::develop::DevelopAction;
use crate::look::{self, DIM, INK, NIGHT};
use crate::pictures::print::{TONES, Tones};
use crate::plan::Filter;
use crate::recipe::Channel;

/// A smooth rise through its points, which never passes a point's height between two of them:
/// Steffen's monotone cubic (<https://ui.adsabs.harvard.edu/abs/1990A%26A...239..443S>). Refused: a
/// natural spline, which swings past them and turns a tone back. Both axes run 0 to 1; the points
/// stand in the order of their `x`, the first at 0 and the last at 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Curve {
    points: [Vec2; Self::POINTS_MAX],
    count: usize,
}

impl Default for Curve {
    fn default() -> Self {
        Self::through(&[Vec2::ZERO, Vec2::ONE])
    }
}

impl Curve {
    pub(crate) const POINTS_MAX: usize = 8;
    /// How close two points may stand along x.
    const APART: f32 = 0.03;

    pub(crate) fn through(points: &[Vec2]) -> Self {
        assert!(points.len() >= 2);
        assert!(points.is_sorted_by(|a, b| a.x < b.x));
        let mut held = [Vec2::ZERO; Self::POINTS_MAX];
        held[..points.len()].copy_from_slice(points);
        Self {
            points: held,
            count: points.len(),
        }
    }

    pub(crate) fn points(&self) -> &[Vec2] {
        &self.points[..self.count]
    }

    /// Move the point `idx` toward `to`, as far as its neighbors let it; an end keeps its `x`.
    pub(crate) fn move_point(&mut self, idx: usize, to: Vec2) {
        let x = if idx == 0 {
            0.0
        } else if idx + 1 == self.count {
            1.0
        } else {
            let low = self.points[idx - 1].x + Self::APART;
            let high = self.points[idx + 1].x - Self::APART;
            to.x.min(high).max(low)
        };
        self.points[idx] = Vec2::new(x, to.y.clamp(0.0, 1.0));
    }

    /// Take the point near a press, or put one there; a double click takes it away. The index is that of
    /// the point now held.
    pub(crate) fn grab(&mut self, plane: Plane, press: Click) -> Option<usize> {
        /// How near a press takes hold of a point, in px.
        const REACH: f32 = 14.0;
        let near = |&point: &Vec2| plane.place(point).distance(press.local) <= REACH;
        let near = self.points().iter().position(near);
        if let Some(idx) = near
            && press.count == 2
        {
            self.remove(idx);
            return None;
        }
        near.or_else(|| self.insert(plane.tone(press.local)))
    }

    /// Put a point at `at` and return its index; `None` where the curve is full or a point is too
    /// close.
    pub(crate) fn insert(&mut self, at: Vec2) -> Option<usize> {
        let idx = self.points().iter().position(|point| point.x > at.x)?;
        let room = idx > 0
            && at.x - self.points[idx - 1].x >= Self::APART
            && self.points[idx].x - at.x >= Self::APART;
        if self.count == Self::POINTS_MAX || !room {
            return None;
        }
        self.points.copy_within(idx..self.count, idx + 1);
        self.count += 1;
        self.points[idx] = Vec2::new(at.x, at.y.clamp(0.0, 1.0));
        Some(idx)
    }

    /// Take the point `idx` away; the two ends stay.
    pub(crate) fn remove(&mut self, idx: usize) {
        if idx == 0 || idx + 1 == self.count {
            return;
        }
        self.points.copy_within(idx + 1..self.count, idx);
        self.count -= 1;
        // The spare places hold one value, so equal curves compare equal.
        self.points[self.count] = Vec2::ZERO;
    }

    pub(crate) fn at(&self, x: f32) -> f32 {
        let points = self.points();
        let x = x.clamp(0.0, 1.0);
        let next = points.partition_point(|point| point.x <= x);
        let Some(&to) = points.get(next) else {
            return points[self.count - 1].y;
        };
        let from = points[next - 1];
        let width = to.x - from.x;
        let t = (x - from.x) / width;
        let (rise_from, rise_to) = (self.slope(next - 1) * width, self.slope(next) * width);
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * from.y
            + (t3 - 2.0 * t2 + t) * rise_from
            + (3.0 * t2 - 2.0 * t3) * to.y
            + (t3 - t2) * rise_to
    }

    /// Steffen's slope at the point `idx`: the parabola's through it and its neighbors, no steeper
    /// than twice the flatter side, and 0 where the sides turn.
    fn slope(&self, idx: usize) -> f32 {
        let points = self.points();
        let side = |a: usize| {
            let step = points[a + 1] - points[a];
            (step.x, step.y / step.x)
        };
        if idx == 0 {
            return side(0).1;
        }
        if idx + 1 == self.count {
            return side(idx - 1).1;
        }
        let ((width_a, a), (width_b, b)) = (side(idx - 1), side(idx));
        if a * b <= 0.0 {
            return 0.0;
        }
        let middle = (a * width_b + b * width_a) / (width_a + width_b);
        let steepest = 2.0 * a.abs().min(b.abs());
        middle.clamp(-steepest, steepest)
    }
}

/// The square of tones in its box, y up.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    size: Size,
}

impl Plane {
    /// Room for a point that stands on an edge.
    const INSET: f32 = 8.0;

    pub(crate) const fn of(size: Size) -> Self {
        Self { size }
    }

    const fn span(self) -> Vec2 {
        Vec2::new(
            self.size.w - 2.0 * Self::INSET,
            self.size.h - 2.0 * Self::INSET,
        )
    }

    fn place(self, tone: Vec2) -> Vec2 {
        Vec2::splat(Self::INSET) + Vec2::new(tone.x, 1.0 - tone.y) * self.span()
    }

    pub(crate) fn tone(self, at: Vec2) -> Vec2 {
        let share = (at - Vec2::splat(Self::INSET)) / self.span();
        Vec2::new(share.x, 1.0 - share.y)
    }
}

pub(crate) fn id() -> WidgetId {
    WidgetId::from_hash("first_light::curve")
}

/// The curve of `channel` over the count of the print's tones, dark at the left.
pub(crate) fn show(ui: &mut Ui, curve: &Curve, channel: Channel, tones: &Tones) {
    let shown = chart::show(ui, id(), Sense::DRAG, |ui, size| {
        let plane = Plane::of(size);
        ui.add_shape(Shape::rect().corners(10.0), NIGHT.with_alpha(0.45));
        histogram(ui, plane, tones);
        for (from, to) in [(Vec2::ZERO, Vec2::ONE), (Vec2::ZERO, Vec2::X)] {
            let ends = [plane.place(from), plane.place(to)];
            chart::line(ui, &ends, DIM.with_alpha(0.25), 1.0);
        }
        let line: [Vec2; 65] = array::from_fn(|step| {
            let x = step as f32 / 64.0;
            plane.place(Vec2::new(x, curve.at(x)))
        });
        let color = match channel {
            Channel::All => INK,
            Channel::Red => look::filter(Filter::Red),
            Channel::Green => look::filter(Filter::Green),
            Channel::Blue => look::filter(Filter::Blue),
        };
        chart::line(ui, &line, color, 2.0);
        for &point in curve.points() {
            let dot = Rect::from_center_size(plane.place(point), Size::new(10.0, 10.0));
            ui.add_shape(Shape::circle().at(dot), NIGHT);
            ui.add_shape(Shape::circle().at(dot), Stroke::new(color, 2.0));
        }
    });
    if shown.is_pressed() {
        ui.request_cursor(CursorIcon::Grabbing);
    } else if shown.is_hovered() {
        ui.request_cursor(CursorIcon::Crosshair);
    }
    if let Some(size) = ui.tracked_size(id()) {
        let plane = Plane::of(size);
        shown
            .on_press(ui, PointerButton::Left, move |press| {
                Action::Develop(DevelopAction::Grab(plane, press))
            })
            .on_drag(ui, PointerButton::Left, move |drag| {
                Action::Develop(DevelopAction::Carry(plane, drag.local))
            });
    }
}

fn histogram(ui: &mut Ui, plane: Plane, tones: &Tones) {
    // The two ends hold what a print cuts off, which would flatten all the rest.
    let inner = tones.iter().flat_map(|tones| &tones[1..TONES - 1]);
    let most = inner.fold(1, |most, &count| most.max(count));
    // Each covers the ones before it, so where all three stand an equal part of each shows: gray.
    let layers = [
        (Filter::Red, 0.5),
        (Filter::Green, 1.0 / 3.0),
        (Filter::Blue, 0.25),
    ];
    for (tones, (filter, strength)) in tones.iter().zip(layers) {
        let tops: [Vec2; TONES] = array::from_fn(|tone| {
            // By the root, so one tone a sky is full of does not hide the others.
            let share = (tones[tone] as f32 / most as f32).min(1.0).sqrt();
            plane.place(Vec2::new(tone as f32 / (TONES - 1) as f32, share))
        });
        let foot = plane.place(Vec2::ZERO).y;
        let color = look::filter(filter).with_alpha(strength);
        chart::fill_under(ui, id().with(filter), &tops, foot, color);
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec2;

    use crate::curve::Curve;

    /// Two ends make a line; a third point is met, and the curve stays between its points.
    #[test]
    fn it_meets_its_points_and_stays_between_them() {
        let line = Curve::default();
        for x in [0.0, 0.25, 0.5, 1.0] {
            assert_eq!(line.at(x), x);
        }
        let bent = Curve::through(&[Vec2::ZERO, Vec2::new(0.5, 0.75), Vec2::ONE]);
        assert_eq!(bent.at(0.5), 0.75);
        assert_eq!(bent.at(1.0), 1.0);
        let mut last = 0.0;
        for step in 1..=100_u8 {
            let y = bent.at(f32::from(step) / 100.0);
            assert!((last..=1.0).contains(&y), "{step}: {last} to {y}");
            last = y;
        }
    }

    /// The ends keep their x and stay; a point between keeps clear of its neighbors.
    #[test]
    fn a_point_moves_between_its_neighbors() {
        let mut curve = Curve::default();
        assert_eq!(curve.insert(Vec2::new(0.5, 0.25)), Some(1));
        assert_eq!(curve.insert(Vec2::new(0.51, 0.5)), None, "too close");
        curve.move_point(1, Vec2::new(4.0, -3.0));
        assert_eq!(curve.points()[1], Vec2::new(1.0 - Curve::APART, 0.0));
        curve.move_point(0, Vec2::new(0.4, 0.1));
        assert_eq!(curve.points()[0], Vec2::new(0.0, 0.1));
        curve.remove(0);
        curve.remove(1);
        assert_eq!(curve, Curve::through(&[Vec2::new(0.0, 0.1), Vec2::ONE]));
    }

    #[test]
    fn it_takes_points_until_it_is_full() {
        let mut curve = Curve::default();
        for idx in 1..Curve::POINTS_MAX - 1 {
            let x = idx as f32 * 0.1;
            assert_eq!(curve.insert(Vec2::new(x, x)), Some(idx));
        }
        assert_eq!(curve.insert(Vec2::new(0.9, 0.9)), None);
    }
}
