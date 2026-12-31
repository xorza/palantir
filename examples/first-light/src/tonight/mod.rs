//! Tonight: the night at the telescope, in charts that follow one clock. Playing it asks for each
//! frame; stopped, it asks for none.

mod chart;

use std::array;
use std::f32::consts::PI;

use palantir::glam::Vec2;
use palantir::{
    Align, BarMode, Button, Configure, Grid, GridCell, InternedStr, Justify, LineCap, LineJoin,
    Panel, PointerButton, ProgressBar, Rect, RgbaF32, Scroll, Sense, Shape, Size, SizeSpec, Sizing,
    Slider, Stroke, Text, Track, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::night::{self, Clock, HOURS, Night, NightAction, PLAN};
use crate::tonight::chart::{Chart, GUTTER};

fn seeing_id() -> WidgetId {
    WidgetId::from_hash("first_light::tonight::seeing")
}

/// The narrowest the cards stand two in a row.
const PAIRED_W: f32 = 900.0;
/// A card's height when they stand one under another.
const STACKED_H: f32 = 280.0;

pub(crate) fn show(ui: &mut Ui, k: Kit, night: &Night) {
    if night.is_playing() {
        ui.request_repaint();
    }
    let at = night.at();
    transport(ui, k, night);

    let body = WidgetId::from_hash("first_light::tonight::body");
    let paired = ui.tracked_size(body).is_none_or(|size| size.w >= PAIRED_W);
    Panel::zstack()
        .id(body)
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            if paired {
                Panel::vstack()
                    .id_salt("pairs")
                    .size(SizeSpec::FILL)
                    .gap(M.space.xl)
                    .show(ui, |ui| {
                        row(ui, "sky", |ui| {
                            seeing(ui, k, at, (Sizing::fill(2.0), Sizing::FILL));
                            altitude(ui, k, at, (Sizing::FILL, Sizing::FILL));
                        });
                        row(ui, "mount", |ui| {
                            guiding(ui, k, at, (Sizing::FILL, Sizing::FILL));
                            frames(ui, k, at, (Sizing::FILL, Sizing::FILL));
                        });
                    });
            } else {
                Scroll::vertical()
                    .id_salt("stack")
                    .size(SizeSpec::FILL)
                    .bar_mode(BarMode::Overlay)
                    .padding((0.0, 0.0, M.space.lg, 0.0))
                    .gap(M.space.xl)
                    .show(ui, |ui| {
                        let size = (Sizing::FILL, Sizing::fixed(STACKED_H));
                        seeing(ui, k, at, size);
                        altitude(ui, k, at, size);
                        guiding(ui, k, at, size);
                        frames(ui, k, at, size);
                    });
            }
        });
}

fn row(ui: &mut Ui, salt: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(salt)
        .size(SizeSpec::FILL)
        .gap(M.space.xl)
        .show(ui, body);
}

fn transport(ui: &mut Ui, k: Kit, night: &Night) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .gap(M.space.lg)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let label = if night.is_playing() {
                "Pause"
            } else {
                "Play the night"
            };
            let play = Button::new().label(label).min_size((PLAY_W, 0.0));
            play.show(ui)
                .on_click(ui, |_| Action::Night(NightAction::Toggle));
            Slider::new(night.at(), 0.0..=f64::from(HOURS))
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, seek);
            let Clock { hour, minute } = Clock::at(night.at());
            let clock = fmt!(ui, "{hour:02}:{minute:02}");
            Text::new(clock)
                .style(&k.t.mono(k.t.ink).with_font_size(M.text.title))
                .show(ui);
        });
}

const fn seek(at: f32) -> Action {
    Action::Night(NightAction::Seek(at))
}

/// The transport's button, as wide for either label.
const PLAY_W: f32 = 120.0;

/// What stands over a card's body: its title, with a word at the right.
#[derive(Debug)]
struct Head {
    title: &'static str,
    aside: InternedStr,
}

impl Head {
    fn show(self, ui: &mut Ui, k: Kit, size: (Sizing, Sizing), body: impl FnOnce(&mut Ui)) {
        Panel::vstack()
            .id_salt(self.title)
            .size(size)
            .padding(M.space.lg)
            .gap(M.space.md)
            .chrome(k.t.card())
            .show(ui, |ui| {
                Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                    Text::new(self.title)
                        .style(&k.t.strong())
                        .size(SizeSpec::FILL_W)
                        .show(ui);
                    Text::new(self.aside).style(&k.t.dim()).show(ui);
                });
                body(ui);
            });
    }
}

/// The points a chart of the whole night has, one each 5 minutes.
const SEEING_STEPS: usize = 96;

fn seeing(ui: &mut Ui, k: Kit, at: f32, size: (Sizing, Sizing)) {
    let aside = fmt!(ui, "{:.2}″ now", night::seeing(at));
    let head = Head {
        title: "Seeing",
        aside,
    };
    head.show(ui, k, size, |ui| {
        let mut width = None;
        let shown = Chart::show(ui, seeing_id(), Sense::DRAG, 1.0..=2.2, |ui, chart| {
            width = Some(chart.size().w);
            for (level, name) in [(1.0, "1.0″"), (1.4, "1.4″"), (1.8, "1.8″"), (2.2, "2.2″")]
            {
                chart.level(ui, k, level, name);
            }
            let now = chart.place(at / HOURS, night::seeing(at));
            let mut points: [Vec2; SEEING_STEPS + 2] = array::from_fn(|step| {
                let along = step.min(SEEING_STEPS) as f32 / SEEING_STEPS as f32;
                chart.place(along, night::seeing(along * HOURS))
            });
            // What is still to come, faint, under what was.
            line(ui, &points[..=SEEING_STEPS], k.t.border, 1.5);
            let passed = points.partition_point(|point| point.x < now.x);
            points[passed] = now;
            line(ui, &points[..=passed], k.t.ink, 2.0);
            let foot = Vec2::new(now.x, chart.size().h);
            ui.add_shape(Shape::line(now, foot), Stroke::new(k.t.border, 1.0));
            dot(ui, k, now);
        });
        if let Some(width) = width {
            let to = move |x| seek(Chart::along(width, x) * HOURS);
            shown
                .on_press(ui, PointerButton::Left, move |press| to(press.local.x))
                .on_drag(ui, PointerButton::Left, move |drag| to(drag.local.x));
        }
        // Each label's middle stands at its hour, so the first and the last reach past the chart.
        Panel::hstack()
            .size(SizeSpec::FILL_W)
            .margin((GUTTER - 0.5 * HOUR_W, 0.0, 0.0, 0.0))
            .justify(Justify::SpaceBetween)
            .show(ui, |ui| {
                for label in ["21:00", "23:00", "01:00", "03:00", "05:00"] {
                    Text::new(label)
                        .style(&k.t.caption())
                        .size((HOUR_W, Sizing::HUG))
                        .text_align(Align::CENTER)
                        .show(ui);
                }
            });
    });
}

const HOUR_W: f32 = 36.0;

fn line(ui: &mut Ui, points: &[Vec2], color: RgbaF32, width: f32) {
    if points.len() > 1 {
        let stroke = Stroke::new(color, width).with_join(LineJoin::Round);
        ui.add_shape(Shape::polyline(points), stroke);
    }
}

/// The mark of now: a ring on the ground, so the line under it ends at its edge.
fn dot(ui: &mut Ui, k: Kit, at: Vec2) {
    let ring = Rect::from_center_size(at, Size::new(10.0, 10.0));
    ui.add_shape(Shape::circle().at(ring), k.t.ground);
    ui.add_shape(Shape::circle().at(ring), Stroke::new(k.t.ink, 2.0));
}

fn altitude(ui: &mut Ui, k: Kit, at: f32, size: (Sizing, Sizing)) {
    let aside = if at < night::TRANSIT_H {
        ui.intern("rising")
    } else {
        ui.intern("past its peak")
    };
    let head = Head {
        title: "Altitude",
        aside,
    };
    let degrees = night::altitude_deg(at);
    head.show(ui, k, size, |ui| {
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            let id = WidgetId::from_hash("first_light::tonight::altitude");
            Chart::show(ui, id, Sense::NONE, 0.0..=90.0, |ui, chart| {
                let size = chart.size();
                let radius = (0.5 * size.w - 12.0).min(size.h - 20.0).max(0.0);
                let center = Vec2::new(0.5 * size.w, size.h.midpoint(radius));
                let round = Rect::from_center_size(center, Size::new(2.0 * radius, 2.0 * radius));
                // Half a turn over the horizon, 0 at the left end and 90 degrees at the right.
                let reach = degrees / 90.0 * PI;
                for (sweep, color) in [(PI, k.t.border), (reach, k.t.ink)] {
                    let stroke = Stroke::new(color, 10.0).with_cap(LineCap::Round);
                    ui.add_shape(Shape::arc(PI, sweep).at(round), stroke);
                }
                let tip = center + radius * Vec2::new(-reach.cos(), -reach.sin());
                dot(ui, k, tip);
            });
            let degrees = fmt!(ui, "{degrees:.0}°");
            Text::new(degrees)
                .style(&k.t.title().with_font_size(36.0))
                .align(Align::CENTER)
                .margin((0.0, 48.0, 0.0, 0.0))
                .show(ui);
        });
        let Clock { hour, minute } = Clock::at(night::TRANSIT_H);
        let peak = fmt!(
            ui,
            "M 31, the Andromeda Galaxy, highest at {hour:02}:{minute:02}"
        );
        Text::new(peak).style(&k.t.caption()).show(ui);
    });
}

/// How far back the guider's chart goes.
const GUIDE_POINTS: u32 = 60;

/// What the mount turns about, each with a line of its own.
#[derive(Clone, Copy, Debug)]
enum GuideAxis {
    Ra,
    Dec,
}

impl GuideAxis {
    const fn label(self) -> &'static str {
        match self {
            Self::Ra => "right ascension",
            Self::Dec => "declination",
        }
    }

    const fn color(self, k: Kit) -> RgbaF32 {
        match self {
            Self::Ra => k.swatch.teal,
            Self::Dec => k.swatch.orange,
        }
    }

    const fn of(self, stray: night::Stray) -> f32 {
        match self {
            Self::Ra => stray.ra,
            Self::Dec => stray.dec,
        }
    }
}

fn guiding(ui: &mut Ui, k: Kit, at: f32, size: (Sizing, Sizing)) {
    let steps = at * 3600.0 / night::GUIDE_STEP_S;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a point's index, whole and positive"
    )]
    let last = steps.floor() as u32;
    let shown = last.saturating_sub(GUIDE_POINTS)..=last;
    let mut squares = 0.0;
    let mut count = 0.0;
    for idx in shown.clone() {
        let stray = night::stray(idx);
        squares += stray.ra * stray.ra + stray.dec * stray.dec;
        count += 1.0;
    }
    let aside = fmt!(ui, "{:.2}″ rms", (squares / count).sqrt());
    let head = Head {
        title: "Guiding, the last 20 minutes",
        aside,
    };
    head.show(ui, k, size, |ui| {
        let id = WidgetId::from_hash("first_light::tonight::guiding");
        Chart::show(ui, id, Sense::NONE, -1.0..=1.0, |ui, chart| {
            for (level, name) in [(-1.0, "−1″"), (0.0, "0"), (1.0, "+1″")] {
                chart.level(ui, k, level, name);
            }
            for axis in [GuideAxis::Ra, GuideAxis::Dec] {
                let mut points = [Vec2::ZERO; GUIDE_POINTS as usize + 1];
                let mut count = 0;
                for idx in shown.clone() {
                    #[expect(clippy::cast_precision_loss, reason = "a night holds 1440 points")]
                    let ago = (steps - idx as f32) / GUIDE_POINTS as f32;
                    let along = 1.0 - ago;
                    points[count] = chart.place(along.max(0.0), axis.of(night::stray(idx)));
                    count += 1;
                }
                line(ui, &points[..count], axis.color(k), 2.0);
            }
        });
        let key = Panel::hstack().gap(M.space.lg);
        key.margin((GUTTER, 0.0, 0.0, 0.0)).show(ui, |ui| {
            for axis in [GuideAxis::Ra, GuideAxis::Dec] {
                Text::new(axis.label())
                    .style(&k.t.caption().with_color(axis.color(k)))
                    .show(ui);
            }
        });
    });
}

fn frames(ui: &mut Ui, k: Kit, at: f32, size: (Sizing, Sizing)) {
    let taken = night::taken(at);
    let all: u16 = taken.iter().sum();
    let aside = fmt!(ui, "{all} of {}", night::FRAMES);
    let head = Head {
        title: "Frames",
        aside,
    };
    head.show(ui, k, size, |ui| {
        Grid::new()
            .cols(&[Track::HUG, Track::HUG, Track::FILL, Track::HUG])
            .rows(&[Track::FILL; PLAN.len()])
            .gap(M.space.lg)
            .size(SizeSpec::FILL)
            .show(ui, |grid| {
                for (row, (run, taken)) in (0..).zip(PLAN.iter().zip(taken)) {
                    let cell = |col| GridCell::at(row, col);
                    grid.cell(cell(0), |ui| {
                        Text::new(run.filter)
                            .id_salt((run.filter, "filter"))
                            .style(&k.t.body())
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    let exposure = fmt!(grid.ui(), "{} s", run.exposure_s);
                    grid.cell(cell(1), |ui| {
                        Text::new(exposure)
                            .id_salt((run.filter, "exposure"))
                            .style(&k.t.dim())
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    grid.cell(cell(2), |ui| {
                        ProgressBar::new(f32::from(taken) / f32::from(run.frames))
                            .id_salt((run.filter, "bar"))
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    let count = fmt!(grid.ui(), "{taken} of {}", run.frames);
                    grid.cell(cell(3), |ui| {
                        Text::new(count)
                            .id_salt((run.filter, "count"))
                            .style(&k.t.mono(k.t.ink))
                            .align(Align::RIGHT)
                            .show(ui)
                    });
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, PointerButton};

    use crate::first_light::FirstLight;
    use crate::tonight::chart::{END, GUTTER};
    use crate::tonight::seeing_id;
    use crate::view::View;

    /// A press on the seeing chart goes to its hour and stops the night: a quarter along it is 2 h,
    /// and a drag from there to the middle 4 h.
    #[test]
    fn the_seeing_chart_scrubs() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Tonight, h.assets());
        h.session(&mut app).settle().unwrap();
        h.click("Play the night");
        h.frame_app(&mut app);
        let chart = h.layout_rect(seeing_id()).unwrap();
        let along = |share: f32| {
            let span = chart.size.w - GUTTER - END;
            Vec2::new(chart.min.x + GUTTER + share * span, chart.center().y)
        };
        let stands_at = |app: &FirstLight, hour: f32| {
            let at = app.night().at();
            assert!((at - hour).abs() < 1e-5, "{at} for {hour}");
            assert!(!app.night().is_playing());
        };
        assert!(app.night().is_playing());
        h.press(along(0.25), PointerButton::Left);
        h.frame_app(&mut app);
        stands_at(&app, 2.0);
        h.hover(along(0.5));
        h.frame_app(&mut app);
        stands_at(&app, 4.0);
    }

    /// At rest no frame follows; playing, each asks for the next, and pausing ends that.
    #[test]
    fn only_a_playing_night_asks_for_frames() {
        for size in [UVec2::new(1440, 900), UVec2::new(1000, 680)] {
            let mut h = Harness::builder(size).mono().actions().build();
            let mut app = FirstLight::open(View::Tonight, h.assets());
            h.session(&mut app).settle().unwrap();
            assert!(!h.frame_app(&mut app).repaint_requested, "{size}");
            h.click("Play the night");
            for _ in 0..3 {
                h.frame_app(&mut app);
            }
            assert!(h.frame_app(&mut app).repaint_requested, "{size}");
            h.click("Pause");
            h.session(&mut app).settle().unwrap();
            assert!(!h.frame_app(&mut app).repaint_requested, "{size}");
        }
    }
}
