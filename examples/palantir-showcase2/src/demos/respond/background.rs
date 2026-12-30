//! Background work: frames stacked on a thread of its own, which wakes the window after each.

use std::time::Duration;

use palantir::glam::Vec2;
use palantir::{
    Button, Canvas, Configure, Panel, ProgressBar, Rect, Shape, Sizing, Text, Waker, Window, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::job::Job;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number, field};
use crate::stage::{self, Demo, Preset};

#[derive(Debug)]
pub(crate) struct Background {
    frames: i32,
    step_ms: f32,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            frames: 40,
            step_ms: 50.0,
        }
    }
}

impl Demo for Background {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Respond,
            seen_in: &[],
            apis: &[
                api!(Window::waker),
                api!(Waker::wake),
                api!(ProgressBar::new),
            ],
        }),
        label: "Background work",
        blurb: "A thread wakes the window when there is news; no frame is spent asking.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/respond/background.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "40 frames",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Slow, 10 frames",
            set: |d| {
                *d = Self {
                    frames: 10,
                    step_ms: 400.0,
                }
            },
        },
        Preset {
            name: "Fast, 200 frames",
            set: |d| {
                *d = Self {
                    frames: 200,
                    step_ms: 10.0,
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.count(field!(frames), 1..=200);
        let step = Number {
            range: 10.0..=500.0,
            step: 10.0,
            unit: " ms",
        };
        inspector.number(field!(step_ms), step);
    }

    fn stage(&self, ui: &mut Ui, app: &AppState, k: Kit) {
        let running = app.job.as_ref().is_some_and(Job::is_running);
        card(ui, k, |ui| {
            let start = Button::new().label("Stack the frames").disabled(running);
            let frames = u16::try_from(self.frames).expect("the knob holds a count");
            let step = Duration::from_secs_f32(self.step_ms / 1000.0);
            // The thread keeps the waker and calls `Waker::wake` after each frame it stacks.
            let waker = ui.waker();
            start
                .show(ui)
                .on_click(ui, move |_| Self::start(waker.clone(), frames, step));
            let Some(job) = &app.job else {
                Text::new("not started").style(&k.t.caption()).show(ui);
                return;
            };
            let (done, of) = (job.done(), job.steps());
            ProgressBar::new(f32::from(done) / f32::from(of)).show(ui);
            stacked(ui, k, done, of);
            let line = fmt!(ui, "{done} of {of}");
            Text::new(line).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
    }
}

impl Background {
    /// Start a job in place of the last.
    fn start(waker: Waker, frames: u16, step: Duration) -> Action {
        stage::ask(move |app, _| app.job = Some(Job::start(waker, frames, step)))
    }
}

const CARD_W: f32 = 400.0;

fn card(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((CARD_W, Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .show(ui, body);
}

/// A square for each frame, those stacked in the ink.
fn stacked(ui: &mut Ui, k: Kit, done: u16, of: u16) {
    const COLS: u16 = 20;
    const PITCH: f32 = (CARD_W - 2.0 * M.space.xl) / COLS as f32;
    let rows = of.div_ceil(COLS);
    Canvas::new()
        .size((Sizing::FILL, f32::from(rows) * PITCH))
        .show(ui, |canvas| {
            for frame in 0..of {
                let at = PITCH * Vec2::new(f32::from(frame % COLS), f32::from(frame / COLS));
                let square = Rect::new(at.x, at.y, PITCH - 4.0, PITCH - 4.0);
                let ink = if frame < done { k.t.ink } else { k.t.hairline };
                canvas
                    .ui()
                    .add_shape(Shape::rect().at(square).corners(3.0), ink);
            }
        });
}
