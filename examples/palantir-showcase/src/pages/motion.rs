//! Motion over time: `Recorder::animate` value interpolation (easing bars), the drag lifecycle driving
//! position (cards), and a paint animation's turn on every shape kind and how often it runs.

use std::array;
use std::time::Duration;

use palantir::glam::{UVec2, Vec2};
use palantir::widget::Recorder;
use palantir::{
    AddedShape, Animated, AnimationRequest, AnimationSpec, Assets, Block, Border, Button, Canvas,
    CanvasScope, Chrome, ClipMode, Configure, Drag, DragPhase, Easing, Fit, GlyphFont, IconHandle,
    IconPaint, IconSet, IconTable, Image, ImagePaint, LineCap, LineJoin, Mesh, MotionRole, Paint,
    PaintAnimation, PaintRepeat, Panel, PointerButton, Rect, RgbaF32, Sense, Shadow, Shape, Size,
    SizeSpec, Sizing, Spinner, Stroke, Text, TextWrap, TranslateScale, VAlign, WidgetId,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::made_image::MadeImage;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::{Kit, Swatches};
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

/// What a person does at the page, past its knobs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MotionAction {
    /// Send the bars the other way.
    Toggle,
    /// A step of the drag of the card at this place of [`CARDS`].
    Carry(usize, Drag),
    /// Start the paint animations of the repeats over.
    Replay,
}

impl MotionAction {
    pub(crate) fn apply(self, app: &mut AppState) {
        match self {
            Self::Toggle => app.pages.motion_bars.toggle(app.now),
            Self::Carry(card, drag) => app.pages.motion_cards.carry(card, drag),
            Self::Replay => app.pages.motion_repeats.started_at = app.now,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Bars {
    wide: bool,
    duration_ms: f32,
    /// The last toggle's run, which the plots' dots ride.
    run: Option<Run>,
}

/// One toggle's run: when it started and the length it started under.
#[derive(Clone, Copy, Debug)]
struct Run {
    started: Duration,
    length: Duration,
}

impl Default for Bars {
    fn default() -> Self {
        Self {
            wide: false,
            duration_ms: 300.0,
            run: None,
        }
    }
}

impl Bars {
    /// Send the bars the other way, from `started` on.
    fn toggle(&mut self, started: Duration) {
        self.wide = !self.wide;
        self.run = Some(Run {
            started,
            length: Duration::from_secs_f32(self.duration_ms / 1000.0),
        });
    }
}

/// Spinners, for work whose share is not known. Not on the Controls page, which a bench holds
/// still: a spinner wakes the host every frame.
fn spinner(ui: &mut Ui, k: Kit) {
    Section::new("Spinner")
        .apis(&[api!(Spinner::new)])
        .show(ui, k, |ui| {
            scaffold::well(ui, k, |ui| {
                Panel::hstack()
                    .gap(M.space.lg)
                    .child_align(VAlign::Center)
                    .show(ui, |ui| {
                        Spinner::new().size(20.0).show(ui);
                        Spinner::new().size(32.0).show(ui);
                        Spinner::new().size(48.0).color(k.swatch.orange).show(ui);
                    });
            });
        });
}

const CANVAS_H: f32 = 300.0;
const CARD_W: f32 = 140.0;
const CARD_H: f32 = 80.0;

const CARDS: [Card; 3] = [
    Card {
        key: "motion.card.a",
        initial: Vec2::new(40.0, 32.0),
        accent: |s| s.teal,
    },
    Card {
        key: "motion.card.b",
        initial: Vec2::new(230.0, 112.0),
        accent: |s| s.orange,
    },
    Card {
        key: "motion.card.c",
        initial: Vec2::new(120.0, 192.0),
        accent: |s| s.violet,
    },
];

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    spinner(ui, k);
    easing(ui, k, app);
    drag(ui, k, &app.pages.motion_cards);
    turn(ui, k, &app.turn);
    repeats(ui, k, &app.pages.motion_repeats);
}

/// When the paint animations of the repeats last began.
#[derive(Debug, Default)]
pub(crate) struct Repeats {
    started_at: Duration,
}

fn repeats(ui: &mut Ui, k: Kit, repeats: &Repeats) {
    Section::new("Repeats")
        .apis(&[
            api!(PaintAnimation::with_repeat),
            api!(type PaintRepeat),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Each square turns an eighth in a second. Once stops there and stays turned; Settle \
                 repeats for three seconds, then paints as if it never moved. The painter ends both \
                 on its own, with no record.",
            );
            Button::new()
                .label("Play again")
                .show(ui)
                .on_click(ui, |_| Action::Motion(MotionAction::Replay));
            let started_at = repeats.started_at;
            scaffold::tiles(ui, |ui| {
                for (label, repeat) in [
                    ("Once", PaintRepeat::Once { started_at }),
                    ("Forever", PaintRepeat::Forever { started_at }),
                    (
                        "Settle after 3 s",
                        PaintRepeat::Settle {
                            started_at,
                            after: Duration::from_secs(3),
                        },
                    ),
                ] {
                    DemoCell::new(label).size(120.0, 120.0).show(ui, k, |ui| {
                        // Essential, as the page shows motion.
                        let turn = PaintAnimation::turn(0.0, 0.125)
                            .with_repeat(repeat)
                            .with_motion(MotionRole::Essential);
                        let square = Shape::rect().at(Rect::new(26.0, 26.0, 52.0, 52.0));
                        if let Some(shape) = ui.add_shape(square.corners(6.0), k.swatch.orange) {
                            shape.animate(turn);
                        }
                    });
                }
            });
        });
}

const TURN_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
<rect width="16" height="16" rx="3" fill="#2b3c5e"/><circle cx="5" cy="8" r="3" fill="#6ee7c8"/>
<rect x="9" y="4" width="4" height="8" rx="1" fill="#facc15"/>
</svg>"##;

fn turn_image() -> Image {
    let texels = [
        [230, 70, 60, 255],
        [60, 160, 230, 255],
        [250, 210, 60, 255],
        [80, 200, 110, 255],
    ];
    Image::from_srgba8(UVec2::new(2, 2), texels.concat()).expect("a 2x2 image is four RGBA8 texels")
}

/// What the turn demo draws from.
#[derive(Debug)]
pub(crate) struct TurnSources {
    #[expect(dead_code, reason = "held so its icon stays loaded")]
    set: IconSet,
    icon: IconHandle,
    image: MadeImage,
    mesh: Mesh,
}

impl TurnSources {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let set = assets.load_icons(
            IconTable::from_svgs([("badge", TURN_ICON_SVG)])
                .expect("the bundled icon is a readable SVG"),
        );
        let mut mesh = Mesh::new();
        let a = mesh.add_vertex(Vec2::new(15.0, 80.0), RgbaF32::srgb(1.0, 0.3, 0.3));
        let b = mesh.add_vertex(Vec2::new(85.0, 80.0), RgbaF32::srgb(0.3, 1.0, 0.4));
        let c = mesh.add_vertex(Vec2::new(50.0, 15.0), RgbaF32::srgb(0.3, 0.5, 1.0));
        mesh.add_triangle(a, b, c);
        Self {
            icon: set.by_name("badge").expect("bundled icon"),
            image: MadeImage::new(assets, turn_image),
            mesh,
            set,
        }
    }

    pub(crate) fn refill(&self, assets: &mut Assets) {
        self.image.refill(assets);
    }
}

fn turn(ui: &mut Ui, k: Kit, sources: &TurnSources) {
    Section::new("Turn")
        .apis(&[api!(AddedShape::animate), api!(PaintAnimation::turn)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "One paint animation turns each shape kind about its box's center, at paint \
                 time: the widget records the same shape every frame, and layout and hit tests \
                 never see the angle.",
            );
            // The page shows motion, so its turn is essential and runs under reduced motion.
            let spin = PaintAnimation::turn(0.0, 1.0)
                .with_period(Duration::from_secs(6))
                .with_motion(MotionRole::Essential);
            let source = Rect::new(20.0, 30.0, 60.0, 40.0);
            scaffold::tiles(ui, |ui| {
                let cell = |ui: &mut Ui, label: &'static str, body: &mut dyn FnMut(&mut Ui)| {
                    DemoCell::new(label).size(120.0, 120.0).show(ui, k, |ui| {
                        Panel::zstack()
                            .id_salt(label)
                            .size(100.0)
                            .show(ui, |ui| body(ui));
                    });
                };
                cell(ui, "rect", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::rect().at(source).corners(10.0),
                        Paint::from(k.swatch.teal).with_border(Border::new(RgbaF32::WHITE, 2.0)),
                    ) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "shadow", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::rect().at(source).corners(6.0),
                        Shadow::drop(RgbaF32::BLACK, Vec2::new(6.0, 6.0), 6.0),
                    ) {
                        shape.animate(spin);
                    }
                    if let Some(shape) =
                        ui.add_shape(Shape::rect().at(source).corners(6.0), k.swatch.orange)
                    {
                        shape.animate(spin);
                    }
                });
                cell(ui, "triangle", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::triangle(
                            Vec2::new(15.0, 80.0),
                            Vec2::new(85.0, 80.0),
                            Vec2::new(50.0, 15.0),
                        )
                        .radius(6.0_f32),
                        k.swatch.violet,
                    ) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "mesh", &mut |ui| {
                    if let Some(shape) = ui.add_shape(Shape::mesh(&sources.mesh), RgbaF32::WHITE) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "dot", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::line(Vec2::splat(50.0), Vec2::splat(50.0)),
                        Stroke::new(k.swatch.teal, 30.0).with_cap(LineCap::Square),
                    ) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "image", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::rect().at(source),
                        ImagePaint::new(sources.image.handle().clone()).fit(Fit::Fill),
                    ) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "text", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::text("Turning", GlyphFont::new(18.0))
                            .at_origin(Vec2::new(18.0, 40.0)),
                        k.t.ink,
                    ) {
                        shape.animate(spin);
                    }
                });
                cell(ui, "icon", &mut |ui| {
                    if let Some(shape) = ui.add_shape(
                        Shape::rect().at(Rect::new(25.0, 25.0, 50.0, 50.0)),
                        IconPaint::new(sources.icon).fit(Fit::Fill),
                    ) {
                        shape.animate(spin);
                    }
                });
            });
        });
}

fn easing(ui: &mut Ui, k: Kit, app: &AppState) {
    Section::new("Easing")
        .apis(&[
            api!(
                Recorder::animate
                    as fn(&mut Recorder, AnimationRequest<f32>, AnimationSpec) -> Animated<f32>
            ),
            api!(AnimationSpec::duration),
            api!(
                AnimationRequest::with_motion
                    as fn(AnimationRequest<f32>, MotionRole) -> AnimationRequest<f32>
            ),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Each bar retargets on the same frame through Recorder::animate, with an \
                 AnimationSpec of its own; the timed three share the knob's duration, which \
                 each run takes when it starts, the spring keeps its own. Toggle to send them \
                 all the other way. Each request's motion is essential, so the bars move under \
                 reduced motion too, where a decorative one snaps to its end.",
            );
            let s = &app.pages.motion_bars;
            scaffold::row(ui, |ui| {
                Button::new()
                    .label("Toggle")
                    .show(ui)
                    .on_click(ui, |_| Action::Motion(MotionAction::Toggle));
                Knob {
                    label: "duration",
                    range: 100.0..=2000.0,
                    step: 50.0,
                    unit: " ms",
                }
                .show(ui, k, s.duration_ms)
                .on_change(ui, |v| {
                    Action::set(|pages| &mut pages.motion_bars.duration_ms, v)
                });
            });
            let target = if s.wide { 420.0 } else { 80.0 };
            let duration = Duration::from_secs_f32(s.duration_ms / 1000.0);
            let t = s.run.map_or(1.0, |run| {
                (ui.now().saturating_sub(run.started).as_secs_f32() / run.length.as_secs_f32())
                    .min(1.0)
            });
            if t < 1.0 {
                ui.request_repaint();
            }
            scaffold::tiles(ui, |ui| {
                for (label, easing) in [
                    ("linear", Easing::Linear),
                    ("out-cubic", Easing::OutCubic),
                    ("out-back", Easing::OutBack),
                ] {
                    DemoCell::new(label).size(160.0, 120.0).show(ui, k, |ui| {
                        plot(ui, k, easing, t);
                    });
                }
            });
            scaffold::well(ui, k, |ui| {
                for bar in [
                    Bar {
                        key: "linear",
                        label: "linear",
                        spec: AnimationSpec::duration(duration, Easing::Linear),
                    },
                    Bar {
                        key: "out-cubic",
                        label: "out-cubic",
                        spec: AnimationSpec::duration(duration, Easing::OutCubic),
                    },
                    Bar {
                        key: "out-back",
                        label: "out-back — overshoots",
                        spec: AnimationSpec::duration(duration, Easing::OutBack),
                    },
                    Bar {
                        key: "spring-soft",
                        label: "soft spring",
                        spec: AnimationSpec::SPRING,
                    },
                ] {
                    bar.show(ui, k, target);
                }
            });
        });
}

/// A bar's track: the 420 a bar heads for, and room for OutBack's overshoot.
const BAR_TRACK_W: f32 = 480.0;

#[derive(Debug)]
struct Bar {
    key: &'static str,
    label: &'static str,
    spec: AnimationSpec,
}

impl Bar {
    fn show(self, ui: &mut Ui, k: Kit, target_width: f32) {
        let id = WidgetId::from_hash(("motion::bar", self.key));
        let width = ui
            .animate(
                AnimationRequest::new(id, "width", target_width).with_motion(MotionRole::Essential),
                self.spec,
            )
            .value;
        let bar = (Sizing::fixed(BAR_TRACK_W), Sizing::fixed(18.0));
        Panel::hstack()
            .id_salt(self.key)
            .size(SizeSpec::FILL_W)
            .gap(M.space.md)
            .show(ui, |ui| {
                // A full bar slides out of a clip by a transform: a width is layout, which lands
                // on whole pixels, where a transform moves the snapped bar by sub-pixel steps.
                Panel::zstack()
                    .id(id.with("track"))
                    .size(bar)
                    .chrome(Chrome::rounded(RgbaF32::TRANSPARENT, M.radius.control))
                    .clip(ClipMode::Rounded)
                    .transform(TranslateScale::from_translation(Vec2::new(
                        width - BAR_TRACK_W,
                        0.0,
                    )))
                    .show(ui, |ui| {
                        Block::new()
                            .id(id)
                            .size(bar)
                            .chrome(scaffold::swatch_chrome(k.swatch.teal))
                            .show(ui);
                    });
                Text::new(self.label)
                    .style(&k.t.caption())
                    .size(SizeSpec::FILL_W)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
            });
    }
}

/// Three draggable cards on a Canvas; the dragged card records last to paint on top.
fn drag(ui: &mut Ui, k: Kit, cards: &Cards) {
    Section::new("Drag").show(ui, k, |ui| {
        scaffold::note(
            ui,
            k,
            "Grab a card. Each card adds the drag's travel to the position it had \
                 when the drag started, so the page tracks no pointer of its own. The \
                 card in hand records last, so it paints above the others.",
        );
        Canvas::new()
            .size((Sizing::FILL, CANVAS_H))
            .chrome(k.t.card())
            .clip(ClipMode::Rounded)
            .show(ui, |canvas| {
                let held = cards.held.map(|held| held.card);
                let others = (0..CARDS.len()).filter(|&idx| Some(idx) != held);
                for idx in others.chain(held) {
                    CARDS[idx].show(canvas, k, idx, cards.at[idx]);
                }
            });
    });
}

/// Where the cards lie.
#[derive(Debug)]
pub(crate) struct Cards {
    at: [Vec2; CARDS.len()],
    held: Option<Held>,
}

/// The card in hand, and where it lay when its drag started.
#[derive(Clone, Copy, Debug)]
struct Held {
    card: usize,
    from: Vec2,
}

impl Default for Cards {
    fn default() -> Self {
        Self {
            at: CARDS.map(|card| card.initial),
            held: None,
        }
    }
}

impl Cards {
    fn carry(&mut self, card: usize, drag: Drag) {
        if drag.phase == DragPhase::Started {
            let from = self.at[card];
            self.held = Some(Held { card, from });
        }
        if let Some(held) = self.held {
            self.at[held.card] = held.from + drag.travel;
        }
        if drag.is_ended() {
            self.held = None;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Card {
    key: &'static str,
    initial: Vec2,
    accent: fn(&Swatches) -> RgbaF32,
}

impl Card {
    fn show(&self, canvas: &mut CanvasScope<'_, Ui>, k: Kit, idx: usize, at: Vec2) {
        canvas.at(at, |ui| {
            Block::new()
                .id(WidgetId::from_hash(self.key))
                .size((CARD_W, CARD_H))
                .sense(Sense::DRAG)
                .chrome(
                    Chrome::rounded((self.accent)(&k.swatch), 6.0)
                        .with_border(Border::new(k.t.border, 1.0)),
                )
                .show(ui)
                .on_drag(ui, PointerButton::Left, move |drag| {
                    Action::Motion(MotionAction::Carry(idx, drag))
                })
        });
    }
}

/// Room above the top for out-back's overshoot.
const PLOT: Rect = Rect::new(8.0, 24.0, 128.0, 72.0);
const PLOT_POINTS: usize = 33;

fn plot(ui: &mut Ui, k: Kit, easing: Easing, t: f32) {
    let at = |t: f32| {
        Vec2::new(
            PLOT.min.x + t * PLOT.size.w,
            PLOT.min.y + (1.0 - easing.apply(t)) * PLOT.size.h,
        )
    };
    let points: [Vec2; PLOT_POINTS] = array::from_fn(|i| at(i as f32 / (PLOT_POINTS - 1) as f32));
    ui.add_shape(
        Shape::polyline(&points),
        Stroke::new(k.t.ink_dim, 1.5).with_join(LineJoin::Round),
    );
    let dot = at(t);
    ui.add_shape(
        Shape::rect()
            .at(Rect::from_center_size(dot, Size::from(10.0)))
            .corners(5.0),
        k.swatch.orange,
    );
}
