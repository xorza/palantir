//! The app and its windows. The host threads `&mut AppState` into the builder closure beside
//! `&mut Ui`, and the second window records a separate tree from the same `AppState`, so both
//! counters are one value. A close request the app can veto (`Window::close_requested` /
//! `Recorder::keep_open`) sits behind an unsaved-changes toggle.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::job::Job;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::dialog::Dialog;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::shell;
use palantir::widget::Recorder;
use palantir::{
    Align, App, Button, Checkbox, ColorButton, ColorPicker, Configure, ProgressBar, SizeSpec, Text,
    TextEdit, Waker, Window, fmt,
};

#[derive(Clone, Copy, Debug, Default)]
struct ExitState {
    pretend_dirty: bool,
    show_dialog: bool,
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    Section::new("Shared state")
        .apis(&[api!(type App)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The app owns these values and passes &mut AppState into the record call beside \
                 &mut Ui, so any depth of widgets can read and write them without a global.",
            );
            scaffold::well(ui, k, |ui| shared(ui, k, app));
        });

    Section::new("Second window")
        .apis(&[api!(Recorder::open_window), api!(Window::is_window_open)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The inspector records its own tree from this same &mut AppState: change a \
                 value in either window and both show it. The live window set is the source of \
                 truth for whether it is open, so closing it from its title bar needs no bool \
                 kept in step. F8 toggles it too.",
            );
            scaffold::well(ui, k, |ui| {
                let open = ui.is_window_open(shell::INSPECTOR_WINDOW);
                let label = if open {
                    "Close inspector window"
                } else {
                    "Open inspector window"
                };
                Button::new()
                    .label(label)
                    .show(ui)
                    .on_click(ui, move |_| shell::toggle_inspector(open));
            });
        });

    Section::new("Background job")
        .apis(&[api!(Window::waker), api!(Waker::wake)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A worker thread counts through its steps and wakes the window after each: the \
                 bar moves with no frame spent polling, and an idle window draws nothing.",
            );
            scaffold::well(ui, k, |ui| {
                let running = app.job.as_ref().is_some_and(Job::is_running);
                let done = app.job.as_ref().map_or(0, Job::done);
                scaffold::row(ui, |ui| {
                    if Button::new()
                        .label("Start job")
                        .disabled(running)
                        .show(ui)
                        .clicked()
                    {
                        app.job = Some(Job::start(ui.waker()));
                    }
                    let line = match &app.job {
                        None => ui.intern("not started"),
                        Some(_) if running => fmt!(ui, "step {done} of {}", Job::STEPS),
                        Some(_) => ui.intern("done"),
                    };
                    scaffold::readout(ui, k, "worker", line);
                });
                ProgressBar::new(f32::from(done) / f32::from(Job::STEPS)).show(ui);
            });
        });

    Section::new("Close interception")
        .apis(&[api!(Window::close_requested), api!(Recorder::keep_open)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Turn on the unsaved changes, then close the window or press Ctrl+Q: the app \
                 vetoes the request and asks first.",
            );
            scaffold::well(ui, k, |ui| {
                let exit = app.pages.state::<ExitState>();
                Checkbox::new(exit.pretend_dirty)
                    .label("simulate unsaved changes")
                    .show(ui)
                    .on_change(ui, |v| {
                        Action::set(|s: &mut ExitState| &mut s.pretend_dirty, v)
                    });
                // The OS close button needs a real window, which no harness drives.
                scaffold::checklist(
                    ui,
                    &[
                        "With no unsaved changes, closing the window closes it",
                        "With unsaved changes, closing the window shows the dialog instead",
                        "Cancel keeps the window open, and Discard closes it",
                    ],
                );
            });
        });
}

/// Ask both windows to close, as their title bars do: with changes pending the main one asks first.
pub(crate) fn quit(ui: &mut Ui) {
    ui.request_close(shell::MAIN_WINDOW);
    ui.request_close(shell::INSPECTOR_WINDOW);
}

/// Wire into the main window's frame after the page content: with changes pending the OS close
/// is vetoed and a dialog asks; the window closes for real on Discard or Save & Close.
pub(crate) fn intercept(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<ExitState, _>(|app, exit| {
        if ui.close_requested() && exit.pretend_dirty {
            ui.keep_open();
            exit.show_dialog = true;
        }
        if !exit.show_dialog {
            return;
        }
        let accent = app.appearance.accent_button(ui.color_scheme());
        let shown = Dialog {
            title: "Close with unsaved changes?",
            body: "Save them first, or discard them and close.",
        }
        .show(ui, k, |ui| {
            Button::new().label("Cancel").show(ui).closes_overlay(ui);
            Button::new()
                .label("Discard")
                .show(ui)
                .on_click(ui, |_| {
                    Action::asking(|_, commands| commands.close_window(shell::MAIN_WINDOW))
                })
                .closes_overlay(ui);
            Button::new()
                .label("Save & Close")
                .style(&accent)
                .show(ui)
                .on_click(ui, |_| {
                    Action::asking(|app, commands| {
                        app.pages.state::<ExitState>().pretend_dirty = false;
                        commands.close_window(shell::MAIN_WINDOW);
                    })
                })
                .closes_overlay(ui);
        });
        shown.response.on_close(ui, |_| {
            Action::page(|exit: &mut ExitState| exit.show_dialog = false)
        });
    });
}

pub(crate) fn shared(ui: &mut Ui, k: Kit, app: &AppState) {
    counter(ui, k, app);
    scaffold::row(ui, |ui| {
        TextEdit::new(&app.note)
            .size(SizeSpec::FILL_W)
            .max_size((320.0, f32::INFINITY))
            .show(ui)
            .on_change(ui, |note| {
                let note = note.to_owned();
                Action::app(|app| app.note = note)
            });
        ColorButton::new(ColorPicker::new(app.color))
            .show(ui)
            .on_change(ui, |color| Action::app(move |app| app.color = color));
    });
}

fn counter(ui: &mut Ui, k: Kit, app: &AppState) {
    let step = |ui: &mut Ui, label: &'static str, by: i32| {
        Button::new()
            .id_salt(label)
            .label(label)
            .min_size((44.0, 0.0))
            .show(ui)
            .on_click(ui, move |_| Action::app(move |app| app.counter += by));
    };
    scaffold::row(ui, |ui| {
        step(ui, "−", -1);
        let value = fmt!(ui, "{}", app.counter);
        Text::new(value)
            .style(&k.t.mono(k.t.ink).with_font_size(20.0))
            .min_size((56.0, 0.0))
            .text_align(Align::CENTER)
            .show(ui);
        step(ui, "+", 1);
        Button::new()
            .label("Reset")
            .show(ui)
            .on_click(ui, |_| Action::app(|app| app.counter = 0));
    });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, PlayStep, Shortcut, WindowCommand};

    use crate::pages::windows::ExitState;
    use crate::shell::{INSPECTOR_WINDOW, MAIN_WINDOW, Shell};

    /// Ctrl+Q asks both windows, whichever has the keyboard. The main one closes with nothing
    /// unsaved, and else shows the dialog: Cancel stays and Discard closes.
    #[test]
    fn quitting_asks_over_unsaved_changes() {
        let main = WindowCommand::Close(MAIN_WINDOW);
        for (dirty, answer, closes) in [
            (false, None, true),
            (true, Some("Cancel"), false),
            (true, Some("Discard"), true),
        ] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .mono()
                .actions()
                .build();
            let mut shell = Shell::open(0, h.assets());
            shell.app.pages.state::<ExitState>().pretend_dirty = dirty;
            h.session(&mut shell).settle().unwrap();
            let quit: PlayStep = PlayStep::Key(Shortcut::ctrl('Q'));
            h.session(&mut shell).play(&[quit]).unwrap();
            let mut asked = vec![
                WindowCommand::RequestClose(MAIN_WINDOW),
                WindowCommand::RequestClose(INSPECTOR_WINDOW),
            ];
            if !dirty {
                asked.push(main.clone());
            }
            assert_eq!(h.window_commands(), asked, "unsaved: {dirty}");
            if let Some(answer) = answer {
                h.click(answer);
                h.frame_app(&mut shell);
                assert_eq!(h.window_commands().contains(&main), closes, "{answer}");
            }
        }

        let mut h = Harness::builder(UVec2::new(400, 300))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(0, h.assets());
        h.frame(|ui| shell.show(INSPECTOR_WINDOW, ui));
        h.key(Shortcut::ctrl('Q'));
        h.frame(|ui| shell.show(INSPECTOR_WINDOW, ui));
        assert_eq!(h.window_commands().len(), 2);
    }
}
