//! Home: what palantir is, in a sky the GPU draws, a counter beside its own code, and the samples.

use std::time::Duration;

use palantir::glam::Vec2;
use palantir::{
    Assets, Axis, Border, Button, Chrome, ClipMode, ColorEffect, Configure, CubicBezier,
    EffectName, EffectPaint, EffectParams, EffectSource, Justify, LineCap, LineJoin,
    PaintAnimation, PaintRepeat, Panel, Rect, Reduction, Response, RgbaF32, Scroll, Shape, Size,
    SizeSpec, Sizing, Stroke, Text, TextStyle, TextWrap, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::catalog;
use crate::entry::{Entry, PageKind, source};
use crate::frame_counts::FrameCounts;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::listing::Listing;

pub(crate) const ENTRY: &Entry = &Entry {
    kind: PageKind::Home,
    label: "Home",
    blurb: "What palantir is, and small apps made with it.",
    gestures: &[],
    source: source!("src/home/mod.rs"),
    prepare,
    show,
};

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, EffectParams)]
#[repr(C)]
struct Sky {
    pole: Vec2,
    spacing: f32,
    words: f32,
    ink: RgbaF32,
    cool: RgbaF32,
    warm: RgbaF32,
    accent: RgbaF32,
}

const TRAILS: EffectName<Sky, ColorEffect> =
    EffectName::named("showcase2.trails").expect("the name fits");
/// `DRAW_S` of `trails.wgsl`.
const DRAW: Duration = Duration::from_secs(8);

#[derive(Debug)]
pub(crate) struct Home {
    counter: Counter,
    code: Listing,
    opened: Option<Opened>,
}

impl Default for Home {
    fn default() -> Self {
        Self {
            counter: Counter::default(),
            code: Listing::of(ENTRY.source, None, "record"),
            opened: None,
        }
    }
}

/// When the page opened, and the frames there had been.
#[derive(Clone, Copy, Debug)]
struct Opened {
    at: Duration,
    frames: FrameCounts,
}

/// The app of palantir's own first example, its code shown beside it.
#[derive(Debug, Default)]
struct Counter {
    clicks: u32,
}

impl Counter {
    fn record(&self, ui: &mut Ui) {
        let clicks = fmt!(ui, "clicks: {}", self.clicks);
        Text::new(clicks).show(ui);
        Button::new()
            .label("click me")
            .show(ui)
            .on_click(ui, |_| Action::Count);
    }
}

impl Home {
    /// A click of the counter's button.
    pub(crate) const fn count(&mut self) {
        self.counter.clicks += 1;
    }
}

pub(crate) fn load(assets: &mut Assets) {
    let trails = EffectSource::new(include_str!("trails.wgsl"));
    assets
        .load_effect(TRAILS, trails)
        .expect("the page's effect meets the contract");
}

fn prepare(app: &mut AppState) {
    let (at, frames) = (app.now, app.frames);
    app.home.opened.get_or_insert(Opened { at, frames });
}

fn show(ui: &mut Ui, app: &AppState, k: Kit) {
    let home = &app.home;
    let opened = home.opened.expect("prepared");
    let id = WidgetId::from_hash("showcase::home::page");
    let narrow = ui.tracked_size(id).is_some_and(|size| size.w < NARROW);
    if narrow {
        Scroll::vertical()
            .id(id)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Panel::vstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                    hero(ui, app, k, home, opened, Axis::Y);
                    samples(ui, app, k, opened);
                });
            });
    } else {
        Panel::vstack().id(id).size(SizeSpec::FILL).show(ui, |ui| {
            hero(ui, app, k, home, opened, Axis::X);
            samples(ui, app, k, opened);
        });
    }
}

/// The page's width under which the example goes below the pitch and the page scrolls.
const NARROW: f32 = 900.0;

/// The pitch and the example over the sky, side by side along x or one under the other along y.
fn hero(ui: &mut Ui, app: &AppState, k: Kit, home: &Home, opened: Opened, axis: Axis) {
    let (stack, height, words) = match axis {
        Axis::X => (Panel::hstack(), Sizing::FILL, 0.5),
        Axis::Y => (Panel::vstack(), Sizing::HUG, 0.66),
    };
    Panel::zstack()
        .id_salt("hero")
        .size((Sizing::FILL, height))
        .clip(ClipMode::Rect)
        .show(ui, |ui| {
            let sky = Sky {
                pole: Vec2::new(0.66, 0.46),
                spacing: 15.0,
                words,
                ink: k.t.ink,
                cool: k.swatch.teal,
                warm: k.swatch.orange,
                accent: k.t.accent,
            };
            // The painter keeps the clock: no frame records while the trails draw. Under reduced
            // motion they stand drawn from the start.
            if let Some(trails) = ui.add_shape(Shape::rect(), EffectPaint::new(TRAILS, sky)) {
                let once = PaintRepeat::Once {
                    started_at: opened.at,
                };
                trails.animate(PaintAnimation::clock().with_period(DRAW).with_repeat(once));
            }
            stack
                .id_salt("over the sky")
                .size((Sizing::FILL, height))
                .padding(2.0 * M.space.xl)
                .gap(2.0 * M.space.xl)
                .child_align(VAlign::Center)
                .show(ui, |ui| {
                    pitch(ui, app, k);
                    example(ui, k, home);
                });
        });
}

fn pitch(ui: &mut Ui, app: &AppState, k: Kit) {
    Panel::vstack()
        .id_salt("pitch")
        .size(SizeSpec::FILL_W)
        .gap(M.space.lg)
        .show(ui, |ui| {
            Text::new("See it, change it, read the code that drew it")
                .style(&k.t.title().with_font_size(40.0))
                .size(SizeSpec::FILL_W)
                .max_size((460.0, f32::INFINITY))
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
            let what = "palantir is an immediate-mode GUI library for Rust. This window is made \
                        with it, down to the star trails.";
            Text::new(what)
                .style(&k.t.dim().with_font_size(M.text.title))
                .size(SizeSpec::FILL_W)
                .max_size((460.0, f32::INFINITY))
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
            Panel::hstack().gap(M.space.md).show(ui, |ui| {
                let accent = app.appearance.accent_button(ui.color_scheme());
                Button::new()
                    .label("Open a sample")
                    .style(&accent)
                    .show(ui)
                    .on_click(ui, |_| Action::Goto(Page::Telemetry));
                Button::new()
                    .label("Try a feature")
                    .show(ui)
                    .on_click(ui, |_| Action::Goto(Page::Shadows));
            });
            Text::new("cargo add palantir")
                .style(&k.t.mono(k.t.ink_dim))
                .show(ui);
        });
}

/// The counter over the code it was recorded by.
fn example(ui: &mut Ui, k: Kit, home: &Home) {
    let card = k.t.card();
    let fill = k.t.ground.with_alpha(0.86);
    Panel::vstack()
        .id_salt("example")
        .size((Sizing::fill(1.0), Sizing::HUG))
        .max_size((560.0, f32::INFINITY))
        .padding(M.space.lg)
        .gap(M.space.lg)
        .chrome(card.with_fill(fill))
        .show(ui, |ui| {
            Panel::vstack()
                .id_salt("counter")
                .gap(M.space.md)
                .show(ui, |ui| home.counter.record(ui));
            Panel::zstack()
                .id_salt("code")
                .size((Sizing::FILL, Sizing::fixed(CODE_H)))
                .show(ui, |ui| home.code.show(ui, k, &[], None, code));
        });
}

fn code(app: &mut AppState) -> String {
    app.home.code.text(&[])
}

/// The counter's four lines and the listing's own padding.
const CODE_H: f32 = 132.0;

const SAMPLES: [Sample; 4] = [
    Sample {
        page: Page::Settings,
        line: "Forms and a dialog",
        picture: settings,
    },
    Sample {
        page: Page::Develop,
        line: "Panes and a curve",
        picture: develop,
    },
    Sample {
        page: Page::Telemetry,
        line: "Charts on one clock",
        picture: telemetry,
    },
    Sample {
        page: Page::Patchbay,
        line: "Nodes and wires",
        picture: patchbay,
    },
];

#[derive(Debug)]
struct Sample {
    page: Page,
    line: &'static str,
    /// Draws in [`PICTURE`].
    picture: fn(&mut Ui, Pens),
}

fn samples(ui: &mut Ui, app: &AppState, k: Kit, opened: Opened) {
    Panel::vstack()
        .id_salt("samples")
        .size(SizeSpec::FILL_W)
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(Chrome::new(k.t.ground))
        .show(ui, |ui| {
            Panel::hstack()
                .size(SizeSpec::FILL_W)
                .justify(Justify::SpaceBetween)
                .child_align(VAlign::Center)
                .show(ui, |ui| {
                    Text::new("Four small apps to take apart")
                        .style(&k.t.subtitle())
                        .show(ui);
                    count(ui, k, opened);
                });
            Panel::hstack()
                .id_salt("cards")
                .size(SizeSpec::FILL_W)
                .gap(M.space.lg)
                .show(ui, |ui| {
                    for sample in &SAMPLES {
                        card(ui, app, k, sample).on_click(ui, move |_| Action::Goto(sample.page));
                    }
                });
        });
}

/// What the trails cost: frames painted, none of them recorded. A record comes once, as they end, to
/// bring the count up to date.
fn count(ui: &mut Ui, k: Kit, opened: Opened) {
    let ends = opened.at + DRAW;
    let line = if ui.reductions().motion == Reduction::Reduced {
        ui.intern("The trails stand still, as the system asks.")
    } else if ui.now() < ends {
        let left = ends - ui.now();
        ui.request_repaint_after(left);
        ui.intern("The trails are drawn as they are painted: nothing records.")
    } else {
        let FrameCounts { recorded, painted } = FrameCounts::of(ui).since(opened.frames);
        fmt!(ui, "Frames painted: {painted}, recorded: {recorded}.")
    };
    Text::new(line).style(&k.t.caption()).show(ui);
}

const CARD_H: f32 = 136.0;
/// Where a card's picture lies.
const PICTURE: Rect = Rect::new(16.0, 16.0, 132.0, 60.0);

/// A sample's card, one button.
fn card(ui: &mut Ui, app: &AppState, k: Kit, sample: &Sample) -> Response {
    let entry = catalog::entry(sample.page);
    let look = &app.appearance.quiet(ui.color_scheme()).preset;
    Button::new()
        .id(WidgetId::from_hash(("showcase::home", sample.page)))
        .style(look)
        .size((Sizing::FILL, Sizing::fixed(CARD_H)))
        .padding(0.0)
        .show_with(ui, |ui, _| {
            let pens = Pens {
                ink: k.t.ink,
                dim: k.t.ink_faint,
                ground: k.t.ground,
            };
            (sample.picture)(ui, pens);
            let mut say = |text: &'static str, style: TextStyle, y: f32| {
                let text = Shape::text(text, style.font());
                ui.add_shape(text.at_origin(Vec2::new(PICTURE.min.x, y)), style.color);
            };
            say(entry.label, k.t.strong(), 90.0);
            say(sample.line, k.t.caption(), 110.0);
        })
        .response
}

/// What a picture is drawn with: its subject, and what stands around it.
#[derive(Clone, Copy, Debug)]
struct Pens {
    ink: RgbaF32,
    dim: RgbaF32,
    ground: RgbaF32,
}

impl Pens {
    const fn subject(self) -> Stroke {
        Stroke::new(self.ink, 2.0).with_cap(LineCap::Round)
    }

    const fn around(self) -> Stroke {
        Stroke::new(self.dim, 2.0).with_cap(LineCap::Round)
    }
}

/// A point of a picture, from its top-left corner.
fn at(x: f32, y: f32) -> Vec2 {
    PICTURE.min + Vec2::new(x, y)
}

fn dot(ui: &mut Ui, color: RgbaF32, center: Vec2, radius: f32) {
    let round = Rect::from_center_size(center, Size::new(2.0 * radius, 2.0 * radius));
    ui.add_shape(Shape::circle().at(round), color);
}

/// Three settings, each a line and a switch.
fn settings(ui: &mut Ui, pens: Pens) {
    for (y, length, on) in [(8.0, 62.0, true), (30.0, 78.0, false), (52.0, 48.0, true)] {
        ui.add_shape(Shape::line(at(0.0, y), at(length, y)), pens.around());
        let track = Stroke::new(if on { pens.ink } else { pens.dim }, 14.0);
        let (left, right) = (at(105.0, y), at(117.0, y));
        ui.add_shape(Shape::line(left, right), track.with_cap(LineCap::Round));
        dot(ui, pens.ground, if on { right } else { left }, 4.0);
    }
}

/// A picture of the sun over hills, and the panes beside it.
fn develop(ui: &mut Ui, pens: Pens) {
    let frame = Rect::new(PICTURE.min.x, PICTURE.min.y, 88.0, 60.0);
    let corners = M.radius.control;
    ui.add_shape(
        Shape::rect().at(frame).corners(corners),
        Border::new(pens.dim, 2.0),
    );
    let hills = [
        at(4.0, 52.0),
        at(28.0, 26.0),
        at(46.0, 44.0),
        at(58.0, 34.0),
        at(84.0, 52.0),
    ];
    let line = pens.subject().with_join(LineJoin::Round);
    ui.add_shape(Shape::polyline(&hills), line);
    dot(ui, pens.ink, at(66.0, 16.0), 6.0);
    for (y, knob) in [(8.0, 108.0), (30.0, 122.0), (52.0, 114.0)] {
        ui.add_shape(Shape::line(at(100.0, y), at(132.0, y)), pens.around());
        dot(ui, pens.ink, at(knob, y), 4.0);
    }
}

/// Two nodes wired into a third.
fn patchbay(ui: &mut Ui, pens: Pens) {
    for (from, to) in [(12.0, 24.0), (48.0, 36.0)] {
        let wire = CubicBezier {
            p0: at(40.0, from),
            p1: at(68.0, from),
            p2: at(64.0, to),
            p3: at(92.0, to),
        };
        ui.add_shape(Shape::cubic_bezier(wire), pens.subject());
    }
    for (x, y) in [(0.0, 0.0), (0.0, 36.0), (92.0, 18.0)] {
        let min = at(x, y);
        let node = Rect::new(min.x, min.y, 40.0, 24.0);
        let node = Shape::rect().at(node).corners(M.radius.control);
        ui.add_shape(node, Border::new(pens.dim, 2.0));
    }
}

/// A night's seeing over its hours.
fn telemetry(ui: &mut Ui, pens: Pens) {
    let curve = CubicBezier {
        p0: at(0.0, 44.0),
        p1: at(40.0, -30.0),
        p2: at(70.0, 78.0),
        p3: at(132.0, 8.0),
    };
    ui.add_shape(Shape::cubic_bezier(curve), pens.subject());
    ui.add_shape(Shape::line(at(0.0, 58.0), at(132.0, 58.0)), pens.around());
    for tick in 0..=5_u8 {
        let x = 26.4 * f32::from(tick);
        ui.add_shape(Shape::line(at(x, 54.0), at(x, 58.0)), pens.around());
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::UVec2;
    use palantir::{Harness, Preference, Reduction};

    use crate::home::DRAW;
    use crate::look::tokens::M;
    use crate::page::Page;
    use crate::shell::Shell;

    /// The trails' clock ends when their WGSL has drawn them.
    #[test]
    fn the_wgsl_draws_for_as_long_as_the_clock_runs() {
        let held = format!("const DRAW_S: f32 = {}.0;", DRAW.as_secs());
        assert!(include_str!("trails.wgsl").contains(&held), "{held}");
    }

    /// The page asks for one record, as the trails end, and for no frame after it.
    #[test]
    fn no_frame_follows_the_trails() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Home, h.assets());
        h.frame_app(&mut shell);
        let report = h.frame_app(&mut shell);
        assert!(!report.repaint_requested);
        assert!(report.repaint_at.is_some(), "the trails draw on");
        h.advance(DRAW);
        h.frame_app(&mut shell);
        let after = h.frame_app(&mut shell);
        assert!(!after.repaint_requested);
        assert_eq!(after.repaint_at, None, "nothing wakes the window again");
    }

    /// Under reduced motion the trails stand from the start: no frame is asked for at all.
    #[test]
    fn reduced_motion_draws_the_trails_at_once() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Home, h.assets());
        shell.app.settings.preferences.motion = Preference::Fixed(Reduction::Reduced);
        h.frame_app(&mut shell);
        for _ in 0..3 {
            h.advance(Duration::from_millis(16));
            h.frame_app(&mut shell);
        }
        let report = h.frame_app(&mut shell);
        assert!(!report.repaint_requested);
        assert_eq!(report.repaint_at, None);
    }

    /// "Copy" stands past the end of the code beside it, by its own margin, on a page too narrow for
    /// the code's longest line: none of it runs under the button.
    #[test]
    fn copy_covers_no_code() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Home, h.assets());
        for _ in 0..2 {
            h.frame_app(&mut shell);
        }
        let rect_of = |text: &str| {
            let found = h.widgets(Some(text));
            assert_eq!(found.len(), 1, "one widget shows {text}: {found:?}");
            found[0].rect
        };
        let code = rect_of("Text::new(");
        let copy = rect_of("Copy");
        assert_eq!(code.max().x, copy.min.x - M.space.sm);
    }
}
