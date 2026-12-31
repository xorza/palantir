//! Tonight: the picture so far, whole and bare, with what the night gives it in two small cards.

use std::array;

use palantir::glam::Vec2;
use palantir::{
    Block, Chrome, Configure, Panel, RgbaF32, Sense, Shape, Size, SizeSpec, Sizing, Text, VAlign,
    WidgetId, fmt,
};

use crate::action::Ui;
use crate::chart;
use crate::look::{self, DIM, GOLD, INK};
use crate::night::{self, HOURS};
use crate::settings::config::{Config, Filter};

pub(crate) fn show(ui: &mut Ui, at: f32, config: &Config) {
    Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
        title(ui, at, config);
        Panel::vstack()
            .id_salt("cards")
            .size((300.0, Sizing::HUG))
            .gap(14.0)
            .show(ui, |ui| {
                seeing(ui, at);
                guiding(ui, at, config);
            });
    });
}

fn title(ui: &mut Ui, at: f32, config: &Config) {
    let taken = night::taken(config, at);
    let minutes = night::gathered(config, at).seconds_all() / 60;
    Panel::vstack()
        .id_salt("title")
        .size(SizeSpec::FILL)
        .padding(8.0)
        .gap(8.0)
        .show(ui, |ui| {
            Text::new("Andromeda Galaxy").style(&look::TITLE).show(ui);
            let light = fmt!(
                ui,
                "{} of {} frames, {minutes} minutes of light",
                taken.all(),
                config.plan.frames()
            );
            Text::new(light).style(&look::BODY).show(ui);
            Panel::wrap_hstack()
                .size(SizeSpec::FILL_W)
                .gap(20.0)
                .line_gap(6.0)
                .show(ui, |ui| {
                    for filter in Filter::ALL {
                        let count = fmt!(
                            ui,
                            "{} {} of {}",
                            filter.label(),
                            taken.of(filter),
                            config.plan.run(filter).frames
                        );
                        Panel::hstack()
                            .id_salt(filter)
                            .gap(8.0)
                            .child_align(VAlign::Center)
                            .show(ui, |ui| {
                                let dot = Chrome::rounded(look::filter(filter), 5.0);
                                Block::new().size(10.0).chrome(dot).show(ui);
                                Text::new(count).style(&look::SMALL).show(ui);
                            });
                    }
                });
        });
}

const CARD: (Sizing, Sizing) = (Sizing::FILL, Sizing::fixed(150.0));

/// The points of the chart of the whole night, one each 5 minutes.
const SEEING_STEPS: usize = 96;

/// How wide the air smears a star, in arcseconds, over the whole night.
fn seeing(ui: &mut Ui, at: f32) {
    look::glass(ui, "seeing", CARD, |ui| {
        let now = fmt!(ui, "{:.2}″", night::seeing(at));
        look::heading(ui, "Seeing", now);
        let id = WidgetId::from_hash("first_light::tonight::seeing");
        chart::show(ui, id, Sense::NONE, |ui, size| {
            let place = |hour: f32, arcseconds: f32| {
                Vec2::new(hour / HOURS * size.w, (2.2 - arcseconds) / 1.2 * size.h)
            };
            level(ui, size, place(0.0, 2.0).y, "2″");
            level(ui, size, place(0.0, 1.0).y, "1″");
            let mut points: [Vec2; SEEING_STEPS + 2] = array::from_fn(|step| {
                let hour = step.min(SEEING_STEPS) as f32 / SEEING_STEPS as f32 * HOURS;
                place(hour, night::seeing(hour))
            });
            chart::line(ui, &points[..=SEEING_STEPS], INK.with_alpha(0.35), 1.5);
            let now = place(at, night::seeing(at));
            let passed = points.partition_point(|point| point.x < now.x);
            points[passed] = now;
            chart::line(ui, &points[..=passed], INK, 2.0);
        });
    });
}

/// How far back the guider's chart goes: 60 points of 20 s are 20 minutes.
const GUIDE_POINTS: u32 = 60;
const RIGHT_ASCENSION: RgbaF32 = look::filter(Filter::Blue);
const DECLINATION: RgbaF32 = GOLD;

/// How far the mount strayed from its star in the last 20 minutes, about each of its two axes.
fn guiding(ui: &mut Ui, at: f32, config: &Config) {
    look::glass(ui, "guiding", CARD, |ui| {
        let shown = night::guide_points(config, at, GUIDE_POINTS);
        let now = match night::rms(shown.clone()) {
            Some(rms) if night::is_guided(config, at) => fmt!(ui, "{rms:.2}″ rms"),
            _ => ui.intern("parked"),
        };
        look::heading(ui, "Guiding", now);
        let id = WidgetId::from_hash("first_light::tonight::guiding");
        chart::show(ui, id, Sense::NONE, |ui, size| {
            let still = [0.0, size.w].map(|x| Vec2::new(x, 0.5 * size.h));
            chart::line(ui, &still, DIM.with_alpha(0.25), 1.0);
            let mut lines = [[Vec2::ZERO; GUIDE_POINTS as usize + 1]; 2];
            let mut count = 0;
            for idx in shown {
                #[expect(clippy::cast_precision_loss, reason = "a night holds 1440 points")]
                let ago = at * 3600.0 / night::GUIDE_STEP_S - idx as f32;
                let x = (1.0 - ago / GUIDE_POINTS as f32).max(0.0) * size.w;
                let stray = night::stray(idx);
                for (line, stray) in lines.iter_mut().zip([stray.ra, stray.dec]) {
                    // An arcsecond each way.
                    line[count] = Vec2::new(x, 0.5 * (1.0 - stray) * size.h);
                }
                count += 1;
            }
            for (line, color) in lines.iter().zip([RIGHT_ASCENSION, DECLINATION]) {
                chart::line(ui, &line[..count], color, 1.75);
            }
        });
        Panel::hstack().id_salt("axes").gap(14.0).show(ui, |ui| {
            for (name, color) in [
                ("right ascension", RIGHT_ASCENSION),
                ("declination", DECLINATION),
            ] {
                Text::new(name)
                    .style(&look::SMALL.with_color(color))
                    .show(ui);
            }
        });
    });
}

/// A faint line across a chart, with what it stands for over its right end.
fn level(ui: &mut Ui, size: Size, y: f32, name: &'static str) {
    let ends = [0.0, size.w].map(|x| Vec2::new(x, y));
    chart::line(ui, &ends, DIM.with_alpha(0.25), 1.0);
    let from = Vec2::new(size.w - 14.0, y - 17.0);
    let name = Shape::text(name, look::SMALL.font()).at_origin(from);
    ui.add_shape(name, DIM.with_alpha(0.7));
}
