//! Focus & keys: a note to a friend, written and sent without the pointer.

use palantir::{
    Axis, Button, Configure, FocusPolicy, Key, Panel, Shortcut, ShortcutMods, SizeSpec, Sizing,
    Text, TextEdit, UiCommands, WidgetId, Window, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, choice, field};
use crate::stage::{self, Demo, Preset};

const POLICIES: [Choice<FocusPolicy>; 2] = [
    choice!("Drop focus", FocusPolicy::ClearOnMiss),
    choice!("Keep focus", FocusPolicy::PreserveOnMiss),
];
const PLACES: [Choice<i16>; 3] = [
    choice!("First", -1),
    choice!("In order", 0),
    choice!("Last", 1),
];

#[derive(Debug)]
pub(crate) struct Focus {
    /// What a press on nothing focusable does.
    on_miss: FocusPolicy,
    arrows: bool,
    tools_stop: bool,
    send_idx: i16,
    to: String,
    note: String,
    sent: u32,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            on_miss: FocusPolicy::ClearOnMiss,
            arrows: true,
            tools_stop: true,
            send_idx: 0,
            to: String::from("Ada"),
            note: String::from("Clear tonight. Bring the red lamp."),
            sent: 0,
        }
    }
}

impl Demo for Focus {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Respond,
            seen_in: &[],
            apis: &[
                api!(Window::focused),
                api!(Window::is_focus_visible),
                api!(UiCommands::focus),
                api!(type FocusPolicy),
                api!(type Shortcut),
                api!(Panel::arrow_focus),
                api!(Button::tab_stop),
                api!(Button::tab_idx),
            ],
        }),
        label: "Focus & keys",
        blurb: "Tab reaches every control, arrows move in a group, and the ring is for the keyboard.",
        gestures: &[
            Gesture::Chord(Shortcut::key(Key::Tab)),
            Gesture::Act("←→"),
            Gesture::Chord(Shortcut::new(ShortcutMods::CTRL, Key::Enter)),
        ],
        source: source!("src/demos/respond/focus.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "As recorded",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Tools out of the way",
            set: |d| {
                *d = Self {
                    tools_stop: false,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Send first",
            set: |d| {
                *d = Self {
                    send_idx: -1,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(send_idx), &PLACES);
        inspector.choice(field!(on_miss), &POLICIES);
        inspector.group("The tools");
        inspector.flag(field!(arrows));
        inspector.flag(field!(tools_stop));
    }

    fn prepare(&mut self, app: &mut AppState) {
        app.settings.focus_policy = self.on_miss;
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        letter(ui, k, |ui| {
            let to = TextEdit::new(&self.to).id(Stop::To.id());
            let to = to.size(SizeSpec::FILL_W).show(ui);
            to.on_change(ui, Self::address);
            let mut tools = Panel::hstack().gap(8.0);
            if self.arrows {
                tools = tools.arrow_focus(Axis::X);
            }
            tools.show(ui, |ui| {
                for tool in [Stop::Bold, Stop::Italic, Stop::List] {
                    let button = Button::new().id(tool.id()).label(tool.label());
                    button.tab_stop(self.tools_stop).show(ui);
                }
            });
            let note = TextEdit::new(&self.note).id(Stop::Note.id());
            note.multiline(true)
                .size((Sizing::FILL, Sizing::fixed(72.0)))
                .show(ui)
                .on_change(ui, Self::write);
            let send = Button::new().id(Stop::Send.id()).label("Send");
            let send = send.tab_idx(self.send_idx).show(ui);
            send.on_click(ui, |_| Self::send());
            // The page's own, so it sends from any control.
            let chord = Shortcut::new(ShortcutMods::CTRL, Key::Enter);
            ui.on_shortcut(chord, |_| Self::send());
            focused(ui, k, self.sent);
        });
    }
}

impl Focus {
    fn address(to: &str) -> Action {
        let to = to.to_owned();
        stage::change(|app: &mut Self| app.to = to)
    }

    fn write(note: &str) -> Action {
        let note = note.to_owned();
        stage::change(|app: &mut Self| app.note = note)
    }

    /// Count the letter as sent, and start on the next.
    fn send() -> Action {
        stage::ask(|app, commands| {
            stage::demo::<Self>(app).sent += 1;
            commands.focus(Stop::To.id());
        })
    }
}

/// The letter's controls, in the order they record.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    To,
    Bold,
    Italic,
    List,
    Note,
    Send,
}

impl Stop {
    const ALL: [Self; 6] = [
        Self::To,
        Self::Bold,
        Self::Italic,
        Self::List,
        Self::Note,
        Self::Send,
    ];

    fn id(self) -> WidgetId {
        WidgetId::from_hash(("showcase::focus", self as u8))
    }

    const fn label(self) -> &'static str {
        match self {
            Self::To => "To",
            Self::Bold => "Bold",
            Self::Italic => "Italic",
            Self::List => "List",
            Self::Note => "Note",
            Self::Send => "Send",
        }
    }

    fn of(focus: Option<WidgetId>) -> Option<Self> {
        Self::ALL.into_iter().find(|stop| Some(stop.id()) == focus)
    }
}

fn letter(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(400.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, body);
}

/// What has focus now, and whether its ring shows.
fn focused(ui: &mut Ui, k: Kit, sent: u32) {
    let stop = Stop::of(ui.focused()).map_or("none here", Stop::label);
    let ring = if ui.is_focus_visible() { "on" } else { "off" };
    let line = fmt!(ui, "focus: {stop}, ring: {ring}, sent {sent}×");
    Text::new(line).style(&k.t.mono(k.t.ink_dim)).show(ui);
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{Harness, Key, Shortcut, ShortcutMods};

    use crate::demos::respond::focus::{Focus, Stop};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    fn open(preset: &str) -> (Harness<Action>, Shell) {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Focus, h.assets());
        set_preset::<Focus>(&mut shell, preset);
        h.frame_app(&mut shell);
        h.frame_app(&mut shell);
        (h, shell)
    }

    /// Tab from To goes through the letter as each preset orders it.
    #[test]
    fn tab_follows_the_knobs() {
        for (preset, stops) in [
            (
                "As recorded",
                &[Stop::Bold, Stop::Italic, Stop::List, Stop::Note, Stop::Send][..],
            ),
            ("Tools out of the way", &[Stop::Note, Stop::Send]),
            (
                "Send first",
                &[Stop::Bold, Stop::Italic, Stop::List, Stop::Note],
            ),
        ] {
            let (mut h, mut shell) = open(preset);
            h.command(|commands| commands.focus(Stop::To.id()));
            h.frame_app(&mut shell);
            for &stop in stops {
                h.key(Key::Tab);
                h.frame_app(&mut shell);
                assert_eq!(Stop::of(h.window().focused()), Some(stop), "{preset}");
            }
        }
    }

    #[test]
    fn the_chord_sends_from_the_note_and_goes_back_to_the_start() {
        let (mut h, mut shell) = open("As recorded");
        h.command(|commands| commands.focus(Stop::Note.id()));
        h.frame_app(&mut shell);
        h.key(Shortcut::new(ShortcutMods::CTRL, Key::Enter));
        h.frame_app(&mut shell);
        assert_eq!(demo::<Focus, _>(&mut shell, |focus| focus.sent), 1);
        assert_eq!(Stop::of(h.window().focused()), Some(Stop::To));
    }
}
