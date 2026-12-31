//! Tonight: the night at the telescope, in charts that follow the bar's clock under the settings the
//! mount keeps.

mod chart;

use std::array;
use std::f32::consts::PI;

use palantir::glam::Vec2;
use palantir::{
    Align, BarMode, Canvas, Configure, Grid, GridCell, ImageHandle, ImagePaint, InternedStr,
    Justify, LineCap, LineJoin, Panel, PointerButton, ProgressBar, Rect, RgbaF32, Scroll, Sense,
    Shape, Size, SizeSpec, Sizing, Stroke, Text, TextWrap, Track, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::look::{Look, M};
use crate::night::{self, Clock, HOURS, Night, NightAction};
use crate::pictures::plate::SIZE;
use crate::settings::config::{Config, Filter};
use crate::tonight::chart::{Chart, GUTTER};

fn seeing_id() -> WidgetId {
    WidgetId::from_hash("first_light::tonight::seeing")
}

/// The narrowest the charts stand beside the picture.
const BESIDE_W: f32 = 900.0;
/// The charts' column beside it.
const CHARTS_W: f32 = 400.0;
/// The frames' card under it, a line for each filter.
const FRAMES_H: f32 = 190.0;
/// A card's height when they stand one under another.
const STACKED_H: f32 = 280.0;

/// The night by `config` as `night` stands, and `picture`, of the graph's [`SIZE`], once there is
/// one.
pub(crate) fn show(ui: &mut Ui, night: &Night, config: &Config, picture: Option<ImageHandle>) {
    let look = &ui.theme_part::<Look>();
    let at = night.at();
    let body = WidgetId::from_hash("first_light::tonight::body");
    let beside = ui.tracked_size(body).is_none_or(|size| size.w >= BESIDE_W);
    Panel::zstack()
        .id(body)
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            if beside {
                Panel::hstack()
                    .id_salt("beside")
                    .size(SizeSpec::FILL)
                    .gap(M.space.xl)
                    .show(ui, |ui| {
                        column(ui, "picture", Sizing::FILL, |ui| {
                            so_far(ui, look, picture, SizeSpec::FILL);
                            let size = (Sizing::FILL, Sizing::fixed(FRAMES_H));
                            frames(ui, look, config, at, size);
                        });
                        column(ui, "charts", Sizing::fixed(CHARTS_W), |ui| {
                            altitude(ui, look, config, at, SizeSpec::FILL);
                            seeing(ui, look, at, SizeSpec::FILL);
                            guiding(ui, look, config, at, SizeSpec::FILL);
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
                        so_far(ui, look, picture, size);
                        frames(ui, look, config, at, size);
                        altitude(ui, look, config, at, size);
                        seeing(ui, look, at, size);
                        guiding(ui, look, config, at, size);
                    });
            }
        });
}

fn column(ui: &mut Ui, salt: &'static str, width: Sizing, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt(salt)
        .size((width, Sizing::FILL))
        .gap(M.space.xl)
        .show(ui, body);
}

/// The picture whole, as large as its card holds.
fn so_far(ui: &mut Ui, look: &Look, picture: Option<ImageHandle>, size: impl Into<SizeSpec>) {
    let head = Head {
        title: "The picture so far",
        aside: ui.intern("The Andromeda Galaxy"),
    };
    head.show(ui, look, size, |ui| {
        let Some(picture) = picture else {
            Text::new("No picture yet").style(&look.text.dim).show(ui);
            return;
        };
        let id = WidgetId::from_hash("first_light::tonight::picture");
        let room = ui.tracked_size(id);
        Canvas::new()
            .id(id)
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let Some(room) = room else { return };
                let own = SIZE.as_vec2();
                let scale = (room.w / own.x).min(room.h / own.y);
                let middle = 0.5 * Vec2::new(room.w, room.h);
                let shown = Size::new(scale * own.x, scale * own.y);
                let area = Rect::from_center_size(middle, shown);
                let paint = ImagePaint::new(picture);
                canvas.ui().add_shape(Shape::rect().at(area), paint);
            });
    });
}

const fn seek(at: f32) -> Action {
    Action::Night(NightAction::Seek(at))
}

/// What stands over a card's body: its title, with a word at the right.
#[derive(Debug)]
struct Head {
    title: &'static str,
    aside: InternedStr,
}

impl Head {
    fn show(self, ui: &mut Ui, look: &Look, size: impl Into<SizeSpec>, body: impl FnOnce(&mut Ui)) {
        Panel::vstack()
            .id_salt(self.title)
            .size(size)
            .padding(M.space.lg)
            .gap(M.space.md)
            .chrome(look.card.clone())
            .show(ui, |ui| {
                Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                    Text::new(self.title)
                        .style(&look.text.strong)
                        .size(SizeSpec::FILL_W)
                        .show(ui);
                    Text::new(self.aside).style(&look.text.dim).show(ui);
                });
                body(ui);
            });
    }
}

/// The points a chart of the whole night has, one each 5 minutes.
const SEEING_STEPS: usize = 96;

fn seeing(ui: &mut Ui, look: &Look, at: f32, size: impl Into<SizeSpec>) {
    let aside = fmt!(ui, "{:.2}″ now", night::seeing(at));
    let head = Head {
        title: "Seeing",
        aside,
    };
    head.show(ui, look, size, |ui| {
        let mut width = None;
        let shown = Chart::show(ui, seeing_id(), Sense::DRAG, 1.0..=2.2, |ui, chart| {
            width = Some(chart.size().w);
            for (level, name) in [(1.0, "1.0″"), (1.4, "1.4″"), (1.8, "1.8″"), (2.2, "2.2″")]
            {
                chart.level(ui, look, level, name);
            }
            let now = chart.place(at / HOURS, night::seeing(at));
            let mut points: [Vec2; SEEING_STEPS + 2] = array::from_fn(|step| {
                let along = step.min(SEEING_STEPS) as f32 / SEEING_STEPS as f32;
                chart.place(along, night::seeing(along * HOURS))
            });
            // What is still to come, faint, under what was.
            line(ui, &points[..=SEEING_STEPS], look.border, 1.5);
            let passed = points.partition_point(|point| point.x < now.x);
            points[passed] = now;
            line(ui, &points[..=passed], look.ink, 2.0);
            let foot = Vec2::new(now.x, chart.size().h);
            ui.add_shape(Shape::line(now, foot), Stroke::new(look.border, 1.0));
            dot(ui, look, now);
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
                        .style(&look.text.caption)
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
fn dot(ui: &mut Ui, look: &Look, at: Vec2) {
    let ring = Rect::from_center_size(at, Size::new(10.0, 10.0));
    ui.add_shape(Shape::circle().at(ring), look.ground);
    ui.add_shape(Shape::circle().at(ring), Stroke::new(look.ink, 2.0));
}

fn altitude(ui: &mut Ui, look: &Look, config: &Config, at: f32, size: impl Into<SizeSpec>) {
    let aside = if !night::clear(config).is_some_and(|hours| hours.contains(&at)) {
        ui.intern("too low to shoot")
    } else if at < night::TRANSIT_H {
        ui.intern("rising")
    } else {
        ui.intern("past its peak")
    };
    let head = Head {
        title: "Altitude",
        aside,
    };
    let degrees = night::altitude_deg(config.latitude_deg, at);
    head.show(ui, look, size, |ui| {
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            let id = WidgetId::from_hash("first_light::tonight::altitude");
            Chart::show(ui, id, Sense::NONE, 0.0..=90.0, |ui, chart| {
                let size = chart.size();
                let radius = (0.5 * size.w - 12.0).min(size.h - 20.0).max(0.0);
                let center = Vec2::new(0.5 * size.w, size.h.midpoint(radius));
                let round = Rect::from_center_size(center, Size::new(2.0 * radius, 2.0 * radius));
                // Half a turn over the horizon, 0 at the left end and 90 degrees at the right.
                let turned = |degrees: f32| degrees.max(0.0) / 90.0 * PI;
                let out = |turn: f32| Vec2::new(-turn.cos(), -turn.sin());
                let reach = turned(degrees);
                for (sweep, color) in [(PI, look.border), (reach, look.ink)] {
                    let stroke = Stroke::new(color, 10.0).with_cap(LineCap::Round);
                    ui.add_shape(Shape::arc(PI, sweep).at(round), stroke);
                }
                // The mount's limit, a notch across the arc.
                let limit = out(turned(config.horizon_deg));
                let notch = [-10.0, 10.0].map(|off| center + (radius + off) * limit);
                ui.add_shape(
                    Shape::line(notch[0], notch[1]),
                    Stroke::new(look.ink_dim, 2.0),
                );
                dot(ui, look, center + radius * out(reach));
            });
            // Adding zero drops the sign of a height that rounds to none.
            let degrees = fmt!(ui, "{:.0}°", degrees.round() + 0.0);
            Text::new(degrees)
                .style(&look.text.title.with_font_size(36.0))
                .align(Align::CENTER)
                .margin((0.0, 48.0, 0.0, 0.0))
                .show(ui);
        });
        let Clock { hour, minute } = Clock::at(night::TRANSIT_H);
        let peak = fmt!(ui, "From {}, highest at {hour:02}:{minute:02}", config.name);
        Text::new(peak)
            .style(&look.text.caption)
            .size(SizeSpec::FILL_W)
            .text_wrap(TextWrap::WrapWithOverflow)
            .show(ui);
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

    const fn color(self, look: &Look) -> RgbaF32 {
        match self {
            Self::Ra => look.swatch.teal,
            Self::Dec => look.swatch.orange,
        }
    }

    const fn of(self, stray: night::Stray) -> f32 {
        match self {
            Self::Ra => stray.ra,
            Self::Dec => stray.dec,
        }
    }
}

fn guiding(ui: &mut Ui, look: &Look, config: &Config, at: f32, size: impl Into<SizeSpec>) {
    let steps = at * 3600.0 / night::GUIDE_STEP_S;
    let shown = night::guide_points(config, at, GUIDE_POINTS);
    let aside = match night::rms(shown.clone()) {
        Some(rms) if night::is_guided(config, at) => fmt!(ui, "{rms:.2}″ rms"),
        _ => ui.intern("parked"),
    };
    let head = Head {
        title: "Guiding, the last 20 minutes",
        aside,
    };
    head.show(ui, look, size, |ui| {
        let id = WidgetId::from_hash("first_light::tonight::guiding");
        Chart::show(ui, id, Sense::NONE, -1.0..=1.0, |ui, chart| {
            for (level, name) in [(-1.0, "−1″"), (0.0, "0"), (1.0, "+1″")] {
                chart.level(ui, look, level, name);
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
                line(ui, &points[..count], axis.color(look), 2.0);
            }
        });
        let key = Panel::hstack().gap(M.space.lg);
        key.margin((GUTTER, 0.0, 0.0, 0.0)).show(ui, |ui| {
            for axis in [GuideAxis::Ra, GuideAxis::Dec] {
                Text::new(axis.label())
                    .style(&look.text.caption.with_color(axis.color(look)))
                    .show(ui);
            }
        });
    });
}

fn frames(ui: &mut Ui, look: &Look, config: &Config, at: f32, size: impl Into<SizeSpec>) {
    let taken = night::taken(config, at);
    let aside = fmt!(ui, "{} of {}", taken.all(), config.plan.frames());
    let head = Head {
        title: "Frames",
        aside,
    };
    head.show(ui, look, size, |ui| {
        Grid::new()
            .cols(&[Track::HUG, Track::HUG, Track::FILL, Track::HUG])
            .rows(&[Track::FILL; Filter::ALL.len()])
            .gap(M.space.lg)
            .size(SizeSpec::FILL)
            .show(ui, |grid| {
                for (row, filter) in (0..).zip(Filter::ALL) {
                    let (run, taken) = (config.plan.run(filter), taken.of(filter));
                    let cell = |col| GridCell::at(row, col);
                    grid.cell(cell(0), |ui| {
                        Text::new(filter.label())
                            .id_salt((filter, "filter"))
                            .style(&look.text.body)
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    let exposure = fmt!(grid.ui(), "{} s", run.exposure_s);
                    grid.cell(cell(1), |ui| {
                        Text::new(exposure)
                            .id_salt((filter, "exposure"))
                            .style(&look.text.dim)
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    grid.cell(cell(2), |ui| {
                        // A run of no frames is done, its bar empty.
                        let share = f32::from(taken) / f32::from(run.frames.max(1));
                        ProgressBar::new(share)
                            .id_salt((filter, "bar"))
                            .align(VAlign::Center)
                            .show(ui)
                    });
                    let count = fmt!(grid.ui(), "{taken} of {}", run.frames);
                    grid.cell(cell(3), |ui| {
                        Text::new(count)
                            .id_salt((filter, "count"))
                            .style(&look.text.mono)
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
        h.click("Play");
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
}
