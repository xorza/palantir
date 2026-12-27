//! Windows: a second window over the same state, and one that asks before it closes.

use crate::action::{Action, Ui};
use palantir::widget::Recorder;
use palantir::{
    Align, App, Button, ColorButton, ColorPicker, Configure, Panel, Size, SizeSpec, Sizing, Text,
    TextEdit, UiCommands, VAlign, Window, WindowConfig, fmt,
};

use crate::app_state::{AppState, MAIN_WINDOW, SECOND_WINDOW};
use crate::dialog::Dialog;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number, field};
use crate::stage::{self, Demo, Preset};

#[derive(Debug)]
pub(crate) struct Windows {
    width: f32,
    height: f32,
    unsaved: bool,
}

impl Default for Windows {
    fn default() -> Self {
        Self {
            width: 420.0,
            height: 260.0,
            unsaved: false,
        }
    }
}

impl Demo for Windows {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Respond,
            seen_in: &[],
            apis: &[
                api!(type App),
                api!(UiCommands::open_window),
                api!(Window::is_window_open),
                api!(UiCommands::close_window),
                api!(Window::close_requested),
                api!(Recorder::keep_open),
                api!(WindowConfig::with_inner_size),
            ],
        }),
        label: "Windows",
        blurb: "Windows over the app's one state, and a close that can wait for an answer.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/respond/windows.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Second window",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Asks before it closes",
            set: |d| {
                *d = Self {
                    unsaved: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.flag(field!(unsaved));
        inspector.group("Second window, as it opens");
        let px = |range| Number {
            range,
            step: 20.0,
            unit: " px",
        };
        inspector.number(field!(width), px(320.0..=800.0));
        inspector.number(field!(height), px(200.0..=600.0));
    }

    fn stage(&mut self, ui: &mut Ui, app: &mut AppState, k: Kit) {
        // The app answers the close itself, on every page: see `App::record`.
        app.unsaved = self.unsaved;
        card(ui, k, |ui| {
            // Both windows record this from the app's state, so a change here shows there.
            shared(ui, k, app);
            // Asked, not kept: its own close button closes it without a word to the app.
            let open = ui.is_window_open(SECOND_WINDOW);
            let label = if open {
                "Close the second"
            } else {
                "Open a second"
            };
            let size = Size::new(self.width, self.height);
            Button::new().label(label).show(ui).on_click(ui, move |_| {
                Action::asking(move |_, commands| {
                    if open {
                        commands.close_window(SECOND_WINDOW);
                    } else {
                        let config = WindowConfig::new("second window").with_inner_size(size);
                        commands.open_window(SECOND_WINDOW, config);
                    }
                })
            });
            if self.unsaved {
                let hint = "Close this window: it asks first.";
                Text::new(hint).style(&k.t.caption()).show(ui);
            }
        });
    }
}

fn card(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(380.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .show(ui, body);
}

/// What both windows show and set.
pub(crate) fn shared(ui: &mut Ui, k: Kit, app: &AppState) {
    Panel::hstack()
        .id_salt("counter")
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            for (sign, by) in [("−", -1), ("+", 1)] {
                let step = Button::new().id_salt(sign).label(sign);
                let step = step.min_size((44.0, 0.0)).show(ui);
                step.on_click(ui, move |_| Action::app(move |app| app.counter += by));
                if by < 0 {
                    let count = fmt!(ui, "{}", app.counter);
                    Text::new(count)
                        .style(&k.t.mono(k.t.ink).with_font_size(M.text.title))
                        .min_size((56.0, 0.0))
                        .text_align(Align::CENTER)
                        .show(ui);
                }
            }
        });
    Panel::hstack()
        .id_salt("note")
        .size(SizeSpec::FILL_W)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let note = TextEdit::new(&app.note).size(SizeSpec::FILL_W).show(ui);
            note.on_change(ui, |note| {
                let note = note.to_owned();
                Action::app(|app| app.note = note)
            });
            let color = ColorButton::new(ColorPicker::new(app.color)).show(ui);
            color.on_change(ui, |color| Action::app(move |app| app.color = color));
        });
}

/// Ask both windows to close, as their title bars do: with work unsaved the main one asks first.
pub(crate) fn quit(ui: &mut Ui) {
    ui.request_close(MAIN_WINDOW);
    ui.request_close(SECOND_WINDOW);
}

/// Answer the main window's close, after the page: with work unsaved it stays, and a dialog asks.
pub(crate) fn intercept(ui: &mut Ui, k: Kit, app: &mut AppState) {
    if ui.close_requested() && app.unsaved {
        ui.keep_open();
        app.asks_to_close = true;
    }
    if !app.asks_to_close {
        return;
    }
    let accent = app.appearance.accent_button(ui.color_scheme());
    let dialog = Dialog {
        title: "Close with work unsaved?",
        body: "It is only pretend: the page's knob says so.",
    };
    let shown = dialog.show(ui, k, |ui| {
        Button::new().label("Cancel").show(ui).closes_overlay(ui);
        Button::new()
            .label("Close")
            .style(&accent)
            .show(ui)
            .on_click(ui, |_| {
                Action::asking(|_, commands| commands.close_window(MAIN_WINDOW))
            })
            .closes_overlay(ui);
    });
    shown
        .response
        .on_close(ui, |_| Action::app(|app| app.asks_to_close = false));
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, Shortcut, WindowCommand};

    use crate::app_state::MAIN_WINDOW;
    use crate::demos::respond::windows::Windows;
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::set_preset;

    /// With work unsaved a close, by the title bar or by Ctrl+Q, brings the dialog up, from which
    /// Cancel stays and Close closes.
    #[test]
    fn a_close_with_work_unsaved_asks_first() {
        for (by_key, answer, closes) in [
            (false, "Cancel", false),
            (false, "Close", true),
            (true, "Cancel", false),
            (true, "Close", true),
        ] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .mono()
                .actions()
                .build();
            let mut shell = Shell::open(Page::Windows, h.assets());
            shell.frame(&mut h, |shell, ui| {
                set_preset::<Windows>(shell, "Asks before it closes");
                shell.show(MAIN_WINDOW, ui);
            });
            h.session(&mut shell).settle().unwrap();
            if by_key {
                h.key(Shortcut::ctrl('Q'));
            } else {
                h.request_close();
            }
            h.session(&mut shell).settle().unwrap();
            let close = WindowCommand::Close(MAIN_WINDOW);
            assert!(!h.window_commands().contains(&close), "it asks first");
            h.click(answer);
            h.frame_app(&mut shell);
            let closed = h.window_commands().contains(&close);
            assert_eq!(closed, closes, "{answer}, by a key: {by_key}");
        }
    }
}
