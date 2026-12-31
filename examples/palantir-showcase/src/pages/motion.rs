//! Motion: values that ease to where they go, drags, and drawings that turn by themselves.

use std::array;
use std::time::Duration;

use palantir::glam::Vec2;
use palantir::{
    AnimationRequest, AnimationSpec, Block, Border, Button, Canvas, Chrome, Configure, Drag,
    DragPhase, Easing, FontWeight, GlyphFont, LineJoin, MotionRole, Paint, PaintAnimation,
    PaintRepeat, Panel, PointerButton, Sense, Shape, SizeSpec, Sizing, Spinner, Stroke, Text,
    TranslateScale, WidgetId,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, figure, knob, note, row, tray};
use crate::style::{self, BLUE, DEMO_COLORS, GREEN, ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/motion.rs",
    text: include_str!("motion.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    is_right: bool,
    duration_ms: f32,
    /// Where the cards lie.
    cards: [Vec2; 3],
    held: Option<Held>,
    /// When the turns began.
    replayed_at: Duration,
}

/// The card in hand, and where it lay when its drag began.
#[derive(Clone, Copy, Debug)]
struct Held {
    card: usize,
    from: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    /// Send the blocks to the other end.
    Send,
    Duration(f32),
    /// A step of the drag of a card.
    Drag {
        card: usize,
        drag: Drag,
    },
    Replay,
}

impl Default for State {
    fn default() -> Self {
        Self {
            is_right: false,
            duration_ms: 600.0,
            cards: [
                Vec2::new(30.0, 30.0),
                Vec2::new(220.0, 100.0),
                Vec2::new(410.0, 40.0),
            ],
            held: None,
            replayed_at: Duration::ZERO,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, now: Duration) {
        match edit {
            Edit::Send => self.is_right = !self.is_right,
            Edit::Duration(duration_ms) => self.duration_ms = duration_ms,
            Edit::Drag { card, drag } => self.drag(card, drag),
            Edit::Replay => self.replayed_at = now,
        }
    }

    fn drag(&mut self, card: usize, drag: Drag) {
        if drag.phase == DragPhase::Started {
            let from = self.cards[card];
            self.held = Some(Held { card, from });
        }
        if let Some(held) = self.held {
            self.cards[held.card] = held.from + drag.travel;
        }
        if drag.is_ended() {
            self.held = None;
        }
    }
}

const EASED: Demo = Demo::new("Easing", SOURCE, "fn eased")
    .about("The app says only where each block belongs. Palantir takes it there, and draws nothing once it is.");
const CURVES: Demo = Demo::new("The curves", SOURCE, "fn curve").figures();
const CARDS: Demo = Demo::new("Drag", SOURCE, "fn cards")
    .about("A drag tells how far it went. The card in hand is drawn last, so it lies on top.")
    .whole(240.0);
const TURNING: Demo = Demo::new("Turning", SOURCE, "fn turning")
    .about("The painter turns these, and the app records nothing meanwhile. No click and no layout ever sees the angle.")
    .figures();
const REPEATS: Demo = Demo::new("Once, or on and on", SOURCE, "fn repeats").figures();
const SPINNERS: Demo = Demo::new("Waiting", SOURCE, "fn spinners").figures();

const EASINGS: [(Easing, &str); 3] = [
    (Easing::Linear, "Linear"),
    (Easing::OutCubic, "OutCubic"),
    (Easing::OutBack, "OutBack"),
];

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.motion;
    EASED.show_with(
        ui,
        app,
        |ui| eased(ui, state),
        |ui| {
            Button::new()
                .label("Send them over")
                .show(ui)
                .on_click(ui, |_| Action::Motion(Edit::Send));
            knob(
                ui,
                "Duration",
                state.duration_ms,
                100.0..=2000.0,
                " ms",
                |v| Action::Motion(Edit::Duration(v)),
            );
            note(ui, "The spring keeps its own time.");
        },
    );
    CURVES.show(ui, app, |ui| {
        for (easing, name) in EASINGS {
            figure(ui, name, (150.0, 130.0), |ui| curve(ui, easing));
        }
    });
    CARDS.show(ui, app, |ui| cards(ui, state));
    TURNING.show(ui, app, turning);
    REPEATS.show_with(
        ui,
        app,
        |ui| repeats(ui, state),
        |ui| {
            Button::new()
                .label("Play again")
                .show(ui)
                .on_click(ui, |_| Action::Motion(Edit::Replay));
        },
    );
    SPINNERS.show(ui, app, spinners);
}

fn eased(ui: &mut Ui, state: &State) {
    let timed = |easing| {
        AnimationSpec::duration(Duration::from_secs_f32(state.duration_ms / 1000.0), easing)
    };
    for (name, spec) in [
        ("Linear", timed(Easing::Linear)),
        ("OutCubic", timed(Easing::OutCubic)),
        ("OutBack", timed(Easing::OutBack)),
        ("Spring", AnimationSpec::SPRING),
    ] {
        let id = WidgetId::from_hash(("showcase::motion", name));
        let to = if state.is_right { 240.0 } else { 0.0 };
        // Essential, as this motion is what the page shows: it runs under reduced motion too.
        let request = AnimationRequest::new(id, "x", to).with_motion(MotionRole::Essential);
        let x = ui.animate(request, spec).value;
        row(ui, |ui| {
            Text::new(name).size((80.0, Sizing::HUG)).show(ui);
            Panel::zstack()
                .id(id)
                .size((280.0, 32.0))
                .chrome(tray(ui))
                .show(ui, |ui| {
                    Panel::zstack()
                        .transform(TranslateScale::from_translation(Vec2::new(x, 0.0)))
                        .show(ui, |ui| {
                            Block::new()
                                .size((40.0, 32.0))
                                .chrome(Chrome::rounded(BLUE, 10.0))
                                .show(ui);
                        });
                });
        });
    }
}

fn curve(ui: &mut Ui, easing: Easing) {
    let points: [Vec2; 33] = array::from_fn(|idx| {
        let time = idx as f32 / 32.0;
        // From the lower left, with room at the top for one that goes too far.
        Vec2::new(150.0 * time, 120.0 - 100.0 * easing.apply(time))
    });
    let stroke = Stroke::new(ORANGE, 3.0).with_join(LineJoin::Round);
    ui.add_shape(Shape::polyline(&points), stroke);
}

fn cards(ui: &mut Ui, state: &State) {
    Canvas::new().size(SizeSpec::FILL).show(ui, |canvas| {
        let held = state.held.map(|held| held.card);
        let others = (0..state.cards.len()).filter(|&card| Some(card) != held);
        for card in others.chain(held) {
            canvas.at(state.cards[card], |ui| {
                Block::new()
                    .id_salt(card)
                    .size((150.0, 90.0))
                    .sense(Sense::DRAG)
                    .chrome(Chrome::rounded(DEMO_COLORS[card], 14.0))
                    .show(ui)
                    .on_drag(ui, PointerButton::Left, move |drag| {
                        Action::Motion(Edit::Drag { card, drag })
                    })
            });
        }
    });
}

fn turning(ui: &mut Ui) {
    let ink = style::colors(ui).ink;
    let turn = PaintAnimation::turn(0.0, 1.0)
        .with_period(Duration::from_secs(6))
        .with_motion(MotionRole::Essential);
    let size = (110.0, 110.0);
    figure(ui, "A box", size, |ui| {
        let paint = Paint::from(BLUE).with_border(Border::new(ink, 3.0));
        if let Some(shape) = ui.add_shape(Shape::rect().corners(20.0), paint) {
            shape.animate(turn);
        }
    });
    figure(ui, "A triangle", size, |ui| {
        let (a, b, c) = (
            Vec2::new(5.0, 95.0),
            Vec2::new(55.0, 5.0),
            Vec2::new(105.0, 95.0),
        );
        if let Some(shape) = ui.add_shape(Shape::triangle(a, b, c).radius(8.0), VIOLET) {
            shape.animate(turn);
        }
    });
    figure(ui, "A text", size, |ui| {
        let font = GlyphFont::new(26.0).with_weight(FontWeight::BOLD);
        let text = Shape::text("Turning", font).at_origin(Vec2::new(8.0, 40.0));
        if let Some(shape) = ui.add_shape(text, ink) {
            shape.animate(turn);
        }
    });
}

fn repeats(ui: &mut Ui, state: &State) {
    let started_at = state.replayed_at;
    let after = Duration::from_secs(3);
    for (repeat, name) in [
        (PaintRepeat::Once { started_at }, "Once"),
        (PaintRepeat::Forever { started_at }, "Forever"),
        (PaintRepeat::Settle { started_at, after }, "For 3 seconds"),
    ] {
        // An eighth of a turn, in a second.
        let turn = PaintAnimation::turn(0.0, 0.125)
            .with_repeat(repeat)
            .with_motion(MotionRole::Essential);
        figure(ui, name, (90.0, 90.0), |ui| {
            if let Some(shape) = ui.add_shape(Shape::rect().corners(12.0), GREEN) {
                shape.animate(turn);
            }
        });
    }
}

fn spinners(ui: &mut Ui) {
    Spinner::new().size(20.0).show(ui);
    Spinner::new().size(36.0).show(ui);
    Spinner::new().size(52.0).color(ORANGE).show(ui);
}
