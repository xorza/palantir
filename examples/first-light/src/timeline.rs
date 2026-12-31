//! The strip at the foot of every view: play, the hour, and the whole night to drag along.

use std::array;

use palantir::glam::Vec2;
use palantir::{
    Button, Configure, Panel, Rect, RgbaF32, Sense, Shape, Size, SizeSpec, Sizing, Slider,
    SliderColors, SliderTheme, Stroke, Text, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::chart;
use crate::look::{self, DIM, GOLD, INK};
use crate::night::{self, Clock, HOURS, Night, NightAction};
use crate::settings::Settings;

/// What the strip shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Strip {
    /// The frames, and how high the target stands over them.
    Tall,
    /// The frames alone, for a view that needs the room.
    Low,
}

pub(crate) fn play_id() -> WidgetId {
    WidgetId::from_hash("first_light::timeline::play")
}

pub(crate) fn seek_id() -> WidgetId {
    WidgetId::from_hash("first_light::timeline::seek")
}

pub(crate) fn show(ui: &mut Ui, night: &Night, settings: &Settings, strip: Strip) {
    if night.is_playing() {
        ui.request_repaint();
    }
    let height = match strip {
        Strip::Tall => 148.0,
        Strip::Low => 84.0,
    };
    look::glass(
        ui,
        "timeline",
        (Sizing::FILL, Sizing::fixed(height)),
        |ui| {
            Panel::hstack()
                .size(SizeSpec::FILL)
                .gap(18.0)
                .child_align(VAlign::Center)
                .show(ui, |ui| {
                    play(ui, night.is_playing());
                    hour(ui, night.at(), settings);
                    Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
                        let id = WidgetId::from_hash("first_light::timeline::chart");
                        chart::show(ui, id, Sense::NONE, |ui, size| {
                            the_night(ui, size, night.at(), settings, strip);
                        });
                        Slider::new(night.at(), 0.0..=f64::from(HOURS))
                            .id(seek_id())
                            .style(&UNSEEN)
                            .size(SizeSpec::FILL)
                            .show(ui)
                            .on_change(ui, |at| Action::Night(NightAction::Seek(at)));
                    });
                });
        },
    );
}

/// A slider lies over the drawing and takes the drag and the arrow keys; what it stands at is drawn
/// there already.
const UNSEEN: SliderTheme = SliderTheme {
    enabled: NO_COLORS,
    disabled: NO_COLORS,
    knob_diameter: 1.0,
    track_thickness: 0.0,
};
const NO_COLORS: SliderColors = SliderColors {
    track: RgbaF32::TRANSPARENT,
    fill: RgbaF32::TRANSPARENT,
    knob: RgbaF32::TRANSPARENT,
};

fn play(ui: &mut Ui, is_playing: bool) {
    Panel::zstack().id_salt("play").size(48.0).show(ui, |ui| {
        Button::new()
            .id(play_id())
            .size(SizeSpec::FILL)
            .show(ui)
            .on_click(ui, |_| Action::Night(NightAction::Toggle));
        let id = WidgetId::from_hash("first_light::timeline::sign");
        chart::show(ui, id, Sense::NONE, |ui, _| {
            if is_playing {
                for x in [17.0, 26.0] {
                    let bar = Rect::new(x, 16.0, 5.0, 16.0);
                    ui.add_shape(Shape::rect().at(bar).corners(1.5), INK);
                }
            } else {
                let [top, foot, tip] = [(19.0, 15.0), (19.0, 33.0), (34.0, 24.0)].map(Vec2::from);
                ui.add_shape(Shape::triangle(top, foot, tip), INK);
            }
        });
    });
}

fn hour(ui: &mut Ui, at: f32, settings: &Settings) {
    Panel::vstack()
        .id_salt("hour")
        .size((86.0, Sizing::HUG))
        .show(ui, |ui| {
            let Clock { hour, minute } = Clock::at(at);
            let hour = fmt!(ui, "{hour:02}:{minute:02}");
            Text::new(hour).style(&look::LARGE).show(ui);
            // Adding zero drops the sign of a height that rounds to none.
            let up = night::altitude_deg(settings.latitude_deg, at).round() + 0.0;
            let up = fmt!(ui, "{up:.0}° up");
            Text::new(up).style(&look::SMALL).show(ui);
        });
}

/// The points of the target's path, one each 5 minutes.
const STEPS: usize = 96;

/// The target's path over the horizon, a tick for each frame of the plan where it ends, and the hours.
/// What is still to come is faint.
fn the_night(ui: &mut Ui, size: Size, at: f32, settings: &Settings, strip: Strip) {
    let x = |hour: f32| hour / HOURS * size.w;
    let names = size.h - 16.0;
    let ticks = names - 18.0;
    let mut now = Vec2::new(x(at), ticks + 6.0);
    if strip == Strip::Tall {
        let foot = ticks - 6.0;
        let path = |hour: f32| {
            let up = night::altitude_deg(settings.latitude_deg, hour).max(0.0) / 90.0;
            Vec2::new(x(hour), foot - up * (foot - 4.0))
        };
        now = path(at);
        let mut points: [Vec2; STEPS + 2] =
            array::from_fn(|step| path(step.min(STEPS) as f32 / STEPS as f32 * HOURS));
        let id = WidgetId::from_hash("first_light::timeline::path");
        chart::fill_under(ui, id, &points[..=STEPS], foot, GOLD.with_alpha(0.12));
        chart::line(ui, &points[..=STEPS], GOLD.with_alpha(0.4), 1.5);
        let passed = points.partition_point(|point| point.x < now.x);
        points[passed] = now;
        chart::line(ui, &points[..=passed], GOLD, 2.5);
    }
    for (filter, end) in night::frames(settings) {
        let tick = Rect::new(x(end) - 4.0, ticks, 4.0, 12.0);
        let strength = if end <= at { 1.0 } else { 0.3 };
        let color = look::filter(filter).with_alpha(strength);
        ui.add_shape(Shape::rect().at(tick).corners(2.0), color);
    }
    for (hour, name) in [
        (0.0, "21:00"),
        (2.0, "23:00"),
        (4.0, "01:00"),
        (6.0, "03:00"),
        (8.0, "05:00"),
    ] {
        const NAME_W: f32 = 34.0;
        let from = (x(hour) - 0.5 * NAME_W).clamp(0.0, (size.w - NAME_W).max(0.0));
        let name = Shape::text(name, look::SMALL.font()).at_origin(Vec2::new(from, names));
        ui.add_shape(name, DIM);
    }
    let foot = Vec2::new(now.x, ticks + 14.0);
    ui.add_shape(
        Shape::line(Vec2::new(now.x, 0.0), foot),
        Stroke::new(INK, 1.5),
    );
    let dot = Rect::from_center_size(now, Size::new(14.0, 14.0));
    ui.add_shape(Shape::circle().at(dot), INK);
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, Key, PointerButton};

    use crate::first_light::FirstLight;
    use crate::timeline::{play_id, seek_id};
    use crate::view::View;

    /// A press on the strip goes to its hour and stops the night: a quarter along it is 2 h, and a drag
    /// from there to the middle 4 h. An arrow key then goes a hundredth of the night on.
    #[test]
    fn the_strip_takes_a_drag_and_a_key() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        for view in View::ALL {
            let mut app = FirstLight::open(view, h.assets());
            h.session(&mut app).settle().unwrap();
            h.click(play_id());
            h.frame_app(&mut app);
            assert!(app.night().is_playing(), "{view:?}");
            let strip = h.layout_rect(seek_id()).unwrap();
            let along =
                |share: f32| Vec2::new(strip.min.x + share * strip.size.w, strip.center().y);
            let stands_at = |app: &FirstLight, hour: f32| {
                let at = app.night().at();
                // The knob is 1 px wide, a hundredth of an hour at most.
                assert!((at - hour).abs() < 0.01, "{at} for {hour}");
                assert!(!app.night().is_playing());
            };
            h.press(along(0.25), PointerButton::Left);
            h.frame_app(&mut app);
            stands_at(&app, 2.0);
            h.hover(along(0.5));
            h.frame_app(&mut app);
            stands_at(&app, 4.0);
            h.release(PointerButton::Left);
            h.frame_app(&mut app);
            h.key(Key::ArrowRight);
            h.frame_app(&mut app);
            stands_at(&app, 4.08);
        }
    }
}
