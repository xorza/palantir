//! App and windows: two windows over one state, a thread that wakes them, and a close the app answers.

use std::fmt::{self, Display, Formatter};
use std::time::Duration;

use palantir::{
    BatchKind, Button, Checkbox, ColorButton, ColorPicker, Commands, Configure, ErrorChain,
    FontWeight, Justify, Modal, Panel, ProgressBar, RgbaF32, Sizing, Text, TextEdit, TextWrap,
    UiCommands, Waker, WindowConfig, fmt,
};

use crate::app::{Action, INSPECTOR_WINDOW, MAIN_WINDOW};
use crate::demo::{Demo, Source, note, readout, row};
use crate::job::Job;
use crate::look::Look;
use crate::style::{self, BLUE};

type Ui = palantir::Ui<Edit>;

const SOURCE: Source = Source {
    file: "pages/windows.rs",
    text: include_str!("windows.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    count: i32,
    note: String,
    color: RgbaF32,
    /// The work under way, or the last one done.
    pub(crate) job: Option<Job>,
    has_changes: bool,
    /// The question at the close of the window is up.
    is_asking: bool,
    /// Why the other window did not open, the last time it was asked to.
    refused: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Count(i32),
    Note(String),
    Color(RgbaF32),
    OpenInspector,
    /// What came of it: why it did not open.
    InspectorOpened(Option<String>),
    CloseInspector,
    /// Start the work, whose thread wakes the window by this.
    Start(Waker),
    HasChanges(bool),
    /// The main window's title bar was asked to close it.
    Close,
    /// Close both windows. The main one still asks over changes.
    Quit,
    /// Close the main window, whatever its changes.
    CloseAnyway,
    CloseQuestion,
}

impl Default for State {
    fn default() -> Self {
        Self {
            count: 0,
            note: String::from("In both windows"),
            color: BLUE,
            job: None,
            has_changes: false,
            is_asking: false,
            refused: None,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, commands: &mut Commands<Action>) {
        match edit {
            Edit::Count(by) => self.count += by,
            Edit::Note(note) => self.note = note,
            Edit::Color(color) => self.color = color,
            Edit::OpenInspector => {
                let config = WindowConfig::new("inspector");
                commands.open_window(INSPECTOR_WINDOW, config, |opened| {
                    let refused = opened.err().map(|error| ErrorChain(&error).to_string());
                    Action::Windows(Edit::InspectorOpened(refused))
                });
            }
            Edit::InspectorOpened(refused) => self.refused = refused,
            Edit::CloseInspector => commands.close_window(INSPECTOR_WINDOW),
            Edit::Start(waker) => self.job = Some(Job::start(waker)),
            Edit::HasChanges(on) => self.has_changes = on,
            Edit::Close => self.close(commands),
            Edit::Quit => {
                self.close(commands);
                commands.close_window(INSPECTOR_WINDOW);
            }
            Edit::CloseAnyway => commands.close_window(MAIN_WINDOW),
            Edit::CloseQuestion => self.is_asking = false,
        }
    }

    fn close(&mut self, commands: &mut UiCommands) {
        if self.has_changes {
            self.is_asking = true;
        } else {
            commands.close_window(MAIN_WINDOW);
        }
    }

    /// Take in what the job's thread finished, ahead of each record.
    pub(crate) fn follow_job(&mut self) {
        if let Some(job) = &mut self.job {
            job.take();
        }
    }
}

const SHARED: Demo = Demo::new("Two windows, one state", SOURCE, "pub(crate) fn shared")
    .about("The app owns the values. Each window records its own tree from them, so a change in one shows in both.");
const JOB: Demo = Demo::new("Work on a thread", SOURCE, "fn job")
    .about("The thread wakes the window after each step. Between steps the app draws nothing.");
const CLOSE: Demo = Demo::new("Before a window closes", SOURCE, "pub(crate) fn close")
    .about("Tick the box, then close the window: the app asks first.");
const COST: Demo = Demo::new("What a frame costs the GPU", SOURCE, "fn cost")
    .about("As measured for the last frame, whole and by the kind of what it drew. It stands while nothing moves.");

pub(crate) fn show(ui: &mut Ui, state: &State) {
    SHARED.show_with(
        ui,
        |ui| shared(ui, state),
        |ui| {
            let is_open = ui.is_window_open(INSPECTOR_WINDOW);
            Button::new(if is_open {
                "Close the other window"
            } else {
                "Open the other window"
            })
            .show(ui)
            .on_click(ui, move |_| toggle_inspector(is_open));
            note(ui, "Or press F8.");
            if let Some(why) = &state.refused {
                let why = ui.intern(why);
                Text::new(why).show(ui);
            }
        },
    );
    JOB.show(ui, |ui| job(ui, state));
    CLOSE.show(ui, |ui| {
        Checkbox::new(state.has_changes)
            .label("There are changes to lose")
            .show(ui)
            .on_change(ui, Edit::HasChanges);
    });
    COST.show(ui, cost);
}

pub(crate) const fn toggle_inspector(is_open: bool) -> Edit {
    if is_open {
        Edit::CloseInspector
    } else {
        Edit::OpenInspector
    }
}

/// What the other window shows whole.
pub(crate) fn shared(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        for (label, by) in [("−", -1), ("+", 1)] {
            Button::new(label)
                .id_salt(label)
                .show(ui)
                .on_click(ui, move |_| Edit::Count(by));
        }
        Text::new(fmt!(ui, "{}", state.count))
            .font_size(20.0)
            .min_width(44.0)
            .show(ui);
        TextEdit::new(&state.note)
            .width(220.0)
            .show(ui)
            .on_change(ui, Edit::Note);
        ColorButton::new(ColorPicker::new(state.color))
            .show(ui)
            .on_change(ui, Edit::Color);
    });
}

fn job(ui: &mut Ui, state: &State) {
    let is_running = state.job.as_ref().is_some_and(Job::is_running);
    let done = state.job.as_ref().map_or(0, Job::done);
    row(ui, |ui| {
        let waker = ui.waker();
        Button::new("Start")
            .disabled(is_running)
            .show(ui)
            .on_click(ui, move |_| Edit::Start(waker.clone()));
        Text::new(fmt!(ui, "{done} of {} steps", Job::STEPS)).show(ui);
    });
    ProgressBar::new(f32::from(done) / f32::from(Job::STEPS)).show(ui);
}

/// Recorded with the main window on every page, as a close can come on any.
pub(crate) fn close(ui: &mut Ui, state: &State, look: &Look) {
    ui.on_close_request(|()| Edit::Close);
    if !state.is_asking {
        return;
    }
    let accent = style::accent_button(&look.palette(ui.color_scheme()));
    let modal = Modal::new().show(ui, |ui| {
        Panel::vstack().width(380.0).gap(12.0).show(ui, |ui| {
            Text::new("Close and lose the changes?")
                .font_size(18.0)
                .weight(FontWeight::SEMI_BOLD)
                .show(ui);
            Text::new("There is nothing to lose here but the tick in the box.")
                .width(Sizing::FILL)
                .text_wrap(TextWrap::WrapWithOverflow)
                .show(ui);
            Panel::hstack()
                .width(Sizing::FILL)
                .gap(8.0)
                .justify(Justify::End)
                .show(ui, |ui| {
                    Button::new("Stay").show(ui).closes_overlay(ui);
                    Button::new("Close")
                        .style(&accent)
                        .show(ui)
                        .on_click(ui, |_| Edit::CloseAnyway)
                        .closes_overlay(ui);
                });
        });
    });
    modal.on_close(ui, |_| Edit::CloseQuestion);
}

fn cost(ui: &mut Ui) {
    let stats = *ui.gpu_pass_stats();
    let Some(whole) = stats.last_pass() else {
        Text::new("Not measured here").show(ui);
        return;
    };
    let whole = fmt!(ui, "{}", Micros(whole));
    readout(ui, "The whole frame", whole);
    for kind in BatchKind::ALL {
        if let Some(took) = stats.last_kind(kind) {
            let took = fmt!(ui, "{}", Micros(took));
            readout(ui, kind.label(), took);
        }
    }
}

/// A time to a tenth of a microsecond, one that would round to none shown as less than a tenth.
#[derive(Clone, Copy, Debug)]
struct Micros(Duration);

impl Display for Micros {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let nanos = self.0.as_nanos();
        if (1..50).contains(&nanos) {
            f.write_str("<0.1 µs")
        } else {
            write!(f, "{:.1} µs", 1e6 * self.0.as_secs_f64())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, PlayStep, Shortcut, TextShaper, WindowCommand};

    use crate::app::{INSPECTOR_WINDOW, MAIN_WINDOW, Showcase};
    use crate::pages::windows::Micros;

    /// 1,234 ns is 1.2 µs, 60 ns rounds to a tenth, and 40 ns, which would round to none, reads as
    /// less than one.
    #[test]
    fn a_cost_never_reads_as_none() {
        for (nanos, want) in [
            (1234, "1.2 µs"),
            (60, "0.1 µs"),
            (40, "<0.1 µs"),
            (0, "0.0 µs"),
        ] {
            assert_eq!(Micros(Duration::from_nanos(nanos)).to_string(), want);
        }
    }

    /// Ctrl+Q closes both windows, but the main one stays with changes to lose and asks: Stay keeps it
    /// and Close closes it.
    #[test]
    fn quitting_asks_over_changes() {
        let main = WindowCommand::Close(MAIN_WINDOW);
        let inspector = WindowCommand::Close(INSPECTOR_WINDOW);
        for (has_changes, answer, closes) in [
            (false, None, true),
            (true, Some("Stay"), false),
            (true, Some("Close"), true),
        ] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .shaper(TextShaper::mono())
                .actions()
                .build();
            let mut app = Showcase::open(0, h.assets());
            app.pages.windows.has_changes = has_changes;
            h.session(&mut app).settle().unwrap();
            let quit: PlayStep = PlayStep::Key(Shortcut::ctrl('Q'));
            h.session(&mut app).play(&[quit]).unwrap();
            let closed = if has_changes {
                vec![inspector.clone()]
            } else {
                vec![main.clone(), inspector.clone()]
            };
            assert_eq!(h.window_commands(), closed, "changes: {has_changes}");
            if let Some(answer) = answer {
                h.click(answer);
                h.frame_app(&mut app);
                assert_eq!(h.window_commands().contains(&main), closes, "{answer}");
            }
        }
    }
}
