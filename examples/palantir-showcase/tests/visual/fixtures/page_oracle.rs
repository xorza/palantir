//! Random sessions over the gallery's pages and the views of `first-light`: after every frame each retained result equals one
//! computed from scratch, and an event that asked for no frame changes nothing when it gets one.

use std::time::Duration;

use first_light::{FirstLight, View};
use palantir::glam::{UVec2, Vec2};
use palantir::internals::SeededRng;
use palantir::{
    AgentWindow, App, Assets, FramePaint, FrameReport, Harness, InputDelta, InputEvent, Key,
    PointerButton, PointerKind, WheelDelta,
};
use palantir_showcase::Shell;
use palantir_showcase::internals;
use palantir_tests::internals::oracle::Oracle;

/// Small, so a page scrolls and wraps.
const SURFACE: UVec2 = UVec2::new(1000, 700);

/// The longest a page's own job may take, on a machine busy with other tests.
const JOB_MAX: Duration = Duration::from_secs(20);

/// One step of a session drawn from a [`SeededRng`].
#[derive(Clone, Copy, Debug)]
enum Step {
    Hover(Vec2),
    Press(PointerButton),
    Release(PointerButton),
    Wheel(WheelDelta),
    Key(Key),
    Resize(UVec2),
    Advance(Duration),
}

impl Step {
    /// The next step, `held` the button a step before it left down.
    fn draw(rng: &mut SeededRng, held: Option<PointerButton>) -> Self {
        const KEYS: [Key; 12] = [
            Key::Tab,
            Key::Tab,
            Key::Enter,
            Key::Escape,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Home,
            Key::Backspace,
            Key::Char(' '),
            Key::Char('a'),
        ];
        const SIZES: [UVec2; 3] = [SURFACE, UVec2::new(1001, 640), UVec2::new(820, SURFACE.y)];
        match rng.below(16) {
            0..=4 => Self::Hover(Vec2::new(
                f32::from(rng.within(0, SURFACE.x as u16)),
                f32::from(rng.within(0, SURFACE.y as u16)),
            )),
            5..=8 => match held {
                Some(button) => Self::Release(button),
                None if rng.below(5) == 0 => Self::Press(PointerButton::Right),
                None => Self::Press(PointerButton::Left),
            },
            9 => Self::Wheel(WheelDelta::pixels(Vec2::new(
                0.0,
                f32::from(rng.within(0, 400)) - 200.0,
            ))),
            10 | 11 => Self::Key(KEYS[rng.below(KEYS.len() as u64) as usize]),
            12 => Self::Resize(SIZES[rng.below(SIZES.len() as u64) as usize]),
            _ => Self::Advance(Duration::from_millis(rng.below(400))),
        }
    }
}

/// An app open on one page, every frame of it checked. An inert event gets its frame too, which a
/// window on screen would not run.
#[derive(Debug)]
struct Session<S: App> {
    h: Harness<S::Action>,
    shell: S,
    /// Whether a job of the shell runs, which can change what the next frame shows.
    is_job_busy: fn(&S) -> bool,
    oracle: Oracle,
    held: Option<PointerButton>,
    /// When the next frame runs: the harness's clock, or later where a reduced frame rate holds it.
    now: Duration,
    /// Whether the last frame left nothing to show: it painted nothing, asked for no other, and no
    /// job runs. One that painted may owe more unsaid, as an app that hangs an overlay from a rect
    /// it read shows a move a frame late.
    settled: bool,
    /// The inert events whose frame was held to paint nothing.
    inert: usize,
}

impl<S: App> Session<S> {
    fn open(open: impl FnOnce(Assets) -> S, is_job_busy: fn(&S) -> bool) -> Self {
        let h = Harness::builder(SURFACE).actions().build();
        let shell = open(h.assets());
        Self {
            h,
            shell,
            is_job_busy,
            oracle: Oracle::default(),
            held: None,
            now: Duration::ZERO,
            settled: false,
            inert: 0,
        }
    }

    /// Apply `step`: what the event it sends asked for, `None` where it sends none.
    fn apply(&mut self, step: Step) -> Option<InputDelta> {
        let event = match step {
            Step::Hover(at) => InputEvent::PointerMoved(at),
            Step::Press(button) => {
                self.held = Some(button);
                InputEvent::PointerPressed {
                    button,
                    kind: PointerKind::Mouse,
                }
            }
            Step::Release(button) => {
                self.held = None;
                InputEvent::PointerReleased(button)
            }
            Step::Wheel(delta) => InputEvent::Scroll(delta),
            Step::Key(key) => return Some(self.h.key(key)),
            Step::Resize(size) => {
                self.h.resize(size);
                return None;
            }
            Step::Advance(by) => {
                self.now += by;
                self.h.set_time(self.now);
                return None;
            }
        };
        Some(self.h.on_input(event))
    }

    fn frame(&mut self, label: &str) -> FrameReport {
        let report = self.oracle.step(&mut self.h, label, &mut self.shell);
        self.now = self.now.max(report.earliest_repaint_at.unwrap_or_default());
        let due = report.repaint_at.is_some_and(|at| at <= self.now);
        self.settled = report.paint == FramePaint::Skip
            && !report.repaint_requested
            && !due
            && !(self.is_job_busy)(&self.shell)
            && !self.h.has_pending_wake();
        report
    }

    #[expect(
        clippy::print_stdout,
        reason = "a failure shows the session that led to it"
    )]
    fn run(&mut self, rng: &mut SeededRng, steps: usize, label: &str) {
        for warm in 0..2 {
            self.frame(&format!("{label}, warm frame {warm}"));
        }
        // No event is held to be inert while a job runs, so the steps begin after the page's own.
        while (self.is_job_busy)(&self.shell) {
            assert!(self.h.wait_for_wake(JOB_MAX), "{label}: a job hangs");
            self.frame(&format!("{label}, its job done"));
        }
        for idx in 0..steps {
            let step = Step::draw(rng, self.held);
            let label = format!("{label}, step {idx} {step:?}");
            let settled = self.settled;
            let asked = self.apply(step);
            let report = self.frame(&label);
            println!("{label}: asked {asked:?}, {report:?}");
            if settled && asked.is_some_and(|delta| !delta.repaint_requested) {
                assert_eq!(
                    (report.paint, report.repaint_requested),
                    (FramePaint::Skip, false),
                    "{label}: an inert event moved the frame"
                );
                self.inert += 1;
            }
        }
    }
}

/// A session of `steps` on the page `open` makes, for each of `seeds`; the inert events checked.
fn walk<S: App>(
    open: impl Fn(Assets) -> S,
    is_job_busy: fn(&S) -> bool,
    page: &str,
    seeds: &[u64],
    steps: usize,
) -> usize {
    seeds
        .iter()
        .map(|&seed| {
            let mut session = Session::open(&open, is_job_busy);
            let label = format!("{page} seed {seed}");
            session.run(&mut SeededRng::new(seed), steps, &label);
            session.inert
        })
        .sum()
}

/// [`walk`] over each page of the gallery.
fn walk_gallery(seeds: &[u64], steps: usize) -> usize {
    (0..Shell::PAGE_COUNT)
        .map(|page| {
            walk(
                |assets| Shell::open(page, assets),
                internals::is_job_busy,
                &format!("page {page}"),
                seeds,
                steps,
            )
        })
        .sum()
}

/// [`walk`] over each view of the sample app.
fn walk_app(seeds: &[u64], steps: usize) -> usize {
    View::ALL
        .into_iter()
        .map(|view| {
            let open = |assets| FirstLight::open(view, assets);
            walk(
                open,
                FirstLight::is_busy,
                &format!("{view:?}"),
                seeds,
                steps,
            )
        })
        .sum()
}

#[test]
fn each_page_holds_through_a_session() {
    let inert = walk_gallery(&[1], 20);
    assert!(inert >= 100, "premise: {inert} inert events checked");
}

#[test]
fn each_view_of_first_light_holds_through_a_session() {
    let inert = walk_app(&[1, 2, 3, 4, 5, 6, 7, 8], 20);
    assert!(inert >= 100, "premise: {inert} inert events checked");
}

/// The pages of `pages` that never come to rest once open, with no input, and why: each has a widget that
/// asks for a frame in every frame, which a window on screen would run for as long as it shows.
fn restless<S: App, O: FnOnce(Assets) -> S>(
    pages: impl IntoIterator<Item = (String, O)>,
) -> Vec<String> {
    pages
        .into_iter()
        .filter_map(|(label, open)| {
            let mut h = Harness::builder(SURFACE).actions().build();
            let mut shell = open(h.assets());
            let settled = h.session(&mut shell).settle();
            settled.err().map(|error| format!("{label}: {error}"))
        })
        .collect()
}

#[test]
fn each_page_comes_to_rest() {
    let first = (0..Shell::PAGE_COUNT).map(|page| {
        (format!("page {page}"), move |assets| {
            Shell::open(page, assets)
        })
    });
    assert_eq!(restless(first), Vec::<String>::new());
    let app = View::ALL.into_iter().map(|view| {
        (format!("{view:?}"), move |assets| {
            FirstLight::open(view, assets)
        })
    });
    assert_eq!(restless(app), Vec::<String>::new());
}

#[test]
#[ignore = "takes ten seconds"]
fn each_page_holds_through_long_sessions() {
    walk_gallery(&[2, 3, 4, 5], 400);
}

#[test]
#[ignore = "takes ten seconds"]
fn each_view_of_first_light_holds_through_long_sessions() {
    walk_app(&[2, 3, 4, 5], 400);
}
