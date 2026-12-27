//! TextEdit: single-line fields and focus-session edges, a multi-line editor, alignment, and IME
//! composition.
//!
//! Buffers live in one [`Page`] of the app's page states, so they survive page switches.

use palantir::widget::Recorder;
use palantir::{
    Align, Button, ComboBox, Commands, Configure, DragValue, EditEnd, EditableLabel, HAlign,
    SizeSpec, Sizing, Switch, Text, TextEdit, UiCommands, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::page_states::PageStates;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;

#[derive(Debug)]
struct Page {
    a: String,
    live: LiveField,
    layer: String,
    b: String,
    events_field: String,
    events: EventLog,
    multiline: String,
    aligned: [String; 3],
    ime: String,
    plain: String,
    plain_edits: u32,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            a: String::new(),
            live: LiveField::default(),
            layer: String::from("Layer 1"),
            b: String::new(),
            events_field: String::from("edit me"),
            events: EventLog::default(),
            multiline: String::new(),
            aligned: ["left".into(), "center".into(), "right".into()],
            ime: String::new(),
            plain: String::new(),
            plain_edits: 0,
        }
    }
}

/// What a person does at the page, past the fields that only hold what is typed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TextInputAction {
    /// Copy the first field.
    CopyFirst,
    /// Paste into the second field.
    PasteSecond,
    /// Turn the label under this id into a field.
    Rename(WidgetId),
    /// An edge of the logged field.
    Log(Edge),
    /// The logged field says this now.
    Edit(String),
    /// The field that counts its edits says this now.
    EditPlain(String),
}

impl TextInputAction {
    pub(crate) fn apply(self, pages: &mut PageStates, commands: &mut Commands<Action>) {
        let page = pages.state::<Page>();
        match self {
            Self::CopyFirst => commands.copy_text(&*page.a),
            Self::PasteSecond => {
                commands.paste_text(|v| Action::set(|s: &mut Page| &mut s.b, v));
            }
            Self::Rename(label) => EditableLabel::start_editing(commands, label),
            Self::Log(edge) => page.events.push(edge),
            Self::Edit(text) => {
                page.events_field = text;
                page.events.push(Edge::Changed);
            }
            Self::EditPlain(text) => {
                page.plain = text;
                page.plain_edits += 1;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    FocusGained,
    Changed,
    Committed,
    Submitted,
    Canceled,
    Blurred,
    FocusLost,
}

impl Edge {
    const fn name(self) -> &'static str {
        match self {
            Self::FocusGained => "focus_gained",
            Self::Changed => "changed",
            Self::Committed => "committed",
            Self::Submitted => "ended: submitted",
            Self::Canceled => "ended: canceled",
            Self::Blurred => "ended: blurred",
            Self::FocusLost => "focus_lost",
        }
    }
}

#[derive(Debug, Default)]
struct EventLog {
    entries: [Option<(u32, Edge)>; Self::LEN],
    /// Next edge's sequence number; its slot is `next % LEN`.
    next: u32,
}

impl EventLog {
    const LEN: usize = 8;

    const fn push(&mut self, edge: Edge) {
        self.entries[self.next as usize % Self::LEN] = Some((self.next, edge));
        self.next += 1;
    }

    /// Newest first.
    fn iter(&self) -> impl Iterator<Item = (u32, Edge)> + '_ {
        (0..Self::LEN).filter_map(move |back| {
            let seq = self.next.checked_sub(1 + back as u32)?;
            self.entries[seq as usize % Self::LEN]
        })
    }
}

/// What the page keeps, ahead of its records.
pub(crate) fn prepare(app: &mut AppState) {
    app.pages.open::<Page>();
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    page(ui, k, app.pages.get::<Page>());
}

fn page(ui: &mut Ui, k: Kit, s: &Page) {
    Section::new("Single line")
        .apis(&[
            api!(TextEdit::new as fn(&'static str) -> TextEdit<'static>),
            api!(UiCommands::paste_into),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Two fields over two Strings, and the app's clipboard between them: copy the \
                 first, paste into the second.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    type Field = fn(&mut Page) -> &mut String;
                    let fields: [(_, _, Field); 2] = [
                        (&s.a, "first field", |s| &mut s.a),
                        (&s.b, "second field", |s| &mut s.b),
                    ];
                    for (text, hint, field) in fields {
                        TextEdit::new(text)
                            .id_salt(hint)
                            .placeholder(hint)
                            .size(SizeSpec::FILL_W)
                            .max_size((320.0, f32::INFINITY))
                            .show(ui)
                            .on_change(ui, move |v| Action::set(field, v.to_owned()));
                    }
                });
                scaffold::row(ui, |ui| {
                    Button::new()
                        .label("Copy the first")
                        .show(ui)
                        .on_click(ui, |_| Action::TextInput(TextInputAction::CopyFirst));
                    Button::new()
                        .label("Paste into the second")
                        .show(ui)
                        .on_click(ui, |_| Action::TextInput(TextInputAction::PasteSecond));
                });
                let a = fmt!(ui, "{:?} ({} bytes)", s.a, s.a.len());
                scaffold::readout(ui, k, "first", a);
                let b = fmt!(ui, "{:?} ({} bytes)", s.b, s.b.len());
                scaffold::readout(ui, k, "second", b);
            });
        });

    Section::new("Rename in place")
        .apis(&[api!(type EditableLabel), api!(EditableLabel::start_editing)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A label that turns into a field: double-click it, or press Rename. Enter keeps \
                 the new name, Escape the old one.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    let label = WidgetId::from_hash("showcase::text_input::rename");
                    EditableLabel::new(s.layer.as_str())
                        .id(label)
                        .size((Sizing::fixed(220.0), Sizing::HUG))
                        .show(ui)
                        .on_commit(ui, |v| {
                            Action::set(|s: &mut Page| &mut s.layer, v.to_owned())
                        });
                    Button::new()
                        .label("Rename")
                        .show(ui)
                        .on_click(ui, move |_| {
                            Action::TextInput(TextInputAction::Rename(label))
                        });
                });
            });
        });

    Section::new("Edit events")
        .apis(&[api!(TextEdit::show)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "What one focus session gives. Enter commits and submits, Escape puts the text \
                 back and ends without a commit, and a blur after an edit commits.",
            );
            scaffold::row(ui, |ui| {
                let log = |edge| Action::TextInput(TextInputAction::Log(edge));
                TextEdit::new(&s.events_field)
                    .size((Sizing::fixed(240.0), Sizing::HUG))
                    .show(ui)
                    .on_focus(ui, move |gained| {
                        log(if gained {
                            Edge::FocusGained
                        } else {
                            Edge::FocusLost
                        })
                    })
                    .on_change(ui, |v| {
                        Action::TextInput(TextInputAction::Edit(v.to_owned()))
                    })
                    .on_commit(ui, move |_| log(Edge::Committed))
                    .on_end(ui, move |end| {
                        log(match end {
                            EditEnd::Submitted => Edge::Submitted,
                            EditEnd::Canceled => Edge::Canceled,
                            EditEnd::Blurred => Edge::Blurred,
                        })
                    });
            });
            scaffold::well(ui, k, |ui| {
                let mut any = false;
                for (seq, edge) in s.events.iter() {
                    any = true;
                    let line = fmt!(ui, "#{seq:<4} {}", edge.name());
                    Text::new(line)
                        .id_salt(seq)
                        .style(&k.t.mono(k.t.ink))
                        .show(ui);
                }
                if !any {
                    Text::new("no edges yet — click the field")
                        .style(&k.t.caption())
                        .show(ui);
                }
            });
        });

    Section::new("Multi-line")
        .apis(&[api!(TextEdit::multiline)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Enter inserts a newline, ↑ and ↓ move by visual line, and a selection spans \
                 lines. A multi-line clipboard pastes as it is.",
            );
            TextEdit::new(&s.multiline)
                .multiline(true)
                .placeholder("paste a paragraph here")
                .size((Sizing::FILL, Sizing::fixed(110.0)))
                .show(ui)
                .on_change(ui, |v| {
                    Action::set(|s: &mut Page| &mut s.multiline, v.to_owned())
                });
        });

    Section::new("Alignment")
        .apis(&[api!(
            TextEdit::text_align as fn(TextEdit<'static>, Align) -> TextEdit<'static>
        )])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The text, and the caret with it, sit where text_align puts them in an editor \
                 taller and wider than its line.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    for (i, (text, h)) in s
                        .aligned
                        .iter()
                        .zip([HAlign::Left, HAlign::Center, HAlign::Right])
                        .enumerate()
                    {
                        TextEdit::new(text)
                            .id_salt(i)
                            .text_align((h, VAlign::Center))
                            .size((Sizing::fill(1.0), Sizing::fixed(56.0)))
                            .show(ui)
                            .on_change(ui, move |v| {
                                let v = v.to_owned();
                                Action::knob(move |s: &mut Page| s.aligned[i] = v)
                            });
                    }
                });
            });
        });

    live(ui, k, &s.live);
    ime(ui, k, s);
}

static ALIGNS: [(&str, HAlign); 3] = [
    ("left", HAlign::Left),
    ("center", HAlign::Center),
    ("right", HAlign::Right),
];

#[derive(Debug)]
struct LiveField {
    text: String,
    max_chars: i64,
    multiline: bool,
    align: (&'static str, HAlign),
    select_all: bool,
}

impl Default for LiveField {
    fn default() -> Self {
        Self {
            text: String::from("Edit me"),
            max_chars: 40,
            multiline: false,
            align: ALIGNS[0],
            select_all: false,
        }
    }
}

/// One field whose limits and modes the knobs set.
fn live(ui: &mut Ui, k: Kit, l: &LiveField) {
    Section::new("Live field")
        .apis(&[
            api!(TextEdit::max_chars),
            api!(TextEdit::multiline),
            api!(TextEdit::select_all_on_focus),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Cap the length, let Enter break lines, align the text, and pick what a click into \
                 the field selects; the field takes each setting on the next frame.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    Text::new("max chars").style(&k.t.caption()).show(ui);
                    DragValue::new(l.max_chars)
                        .range(1.0..=80.0)
                        .size((Sizing::fixed(64.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut Page| &mut s.live.max_chars, v));
                    Text::new("align").style(&k.t.caption()).show(ui);
                    ComboBox::labeled(&l.align, ALIGNS, |align| align.0)
                        .size((Sizing::fixed(100.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut Page| &mut s.live.align, v));
                });
                scaffold::row(ui, |ui| {
                    Switch::new(l.multiline)
                        .label("Multi-line")
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut Page| &mut s.live.multiline, v));
                    Switch::new(l.select_all)
                        .label("Select all on focus")
                        .show(ui)
                        .on_change(ui, |v| {
                            Action::set(|s: &mut Page| &mut s.live.select_all, v)
                        });
                });
                let max = usize::try_from(l.max_chars).expect("the drag keeps the cap positive");
                let align = l.align.1;
                let height = if l.multiline {
                    Sizing::fixed(96.0)
                } else {
                    Sizing::HUG
                };
                TextEdit::new(&l.text)
                    .max_chars(max)
                    .multiline(l.multiline)
                    .text_align((align, VAlign::Top))
                    .select_all_on_focus(l.select_all)
                    .size((Sizing::FILL, height))
                    .max_size((420.0, f32::INFINITY))
                    .show(ui)
                    .on_change(ui, |v| {
                        Action::set(|s: &mut Page| &mut s.live.text, v.to_owned())
                    });
                let count = fmt!(ui, "{} of {max}", l.text.chars().count());
                scaffold::readout(ui, k, "characters", count);
            });
        });
}

fn ime(ui: &mut Ui, k: Kit, s: &Page) {
    Section::new("IME composition")
        .apis(&[
            api!(Recorder::request_ime_area),
            api!(Recorder::ime_preedit),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "An input method composes in place: the text so far is drawn underlined at \
                 the caret, the candidate window opens beside the caret, and the bound \
                 String changes only when the composition commits. On macOS: add the \
                 Japanese – Romaji input source, switch to it, type nihon, then Space to \
                 pick a candidate and Enter to commit.",
            );
            TextEdit::new(&s.ime)
                .placeholder("type with an input method")
                .size(SizeSpec::FILL_W)
                .max_size((420.0, f32::INFINITY))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut Page| &mut s.ime, v.to_owned()));
            scaffold::well(ui, k, |ui| {
                let composing = ui.ime_preedit().map(|p| (p.text.to_owned(), p.cursor));
                let (preedit, cursor) = match composing {
                    Some((text, cursor)) => (fmt!(ui, "{text:?}"), cursor),
                    None => (ui.intern("none"), None),
                };
                scaffold::readout(ui, k, "preedit", preedit);
                let cursor = match cursor {
                    Some(cursor) => fmt!(ui, "bytes {:?}", cursor.range()),
                    None => ui.intern("none"),
                };
                scaffold::readout(ui, k, "cursor", cursor);
                let bound = fmt!(ui, "{:?}", s.ime);
                scaffold::readout(ui, k, "bound value", bound);
            });
        });

    Section::new("Plain keys with an input method on").show(ui, k, |ui| {
        scaffold::note(
            ui,
            k,
            "On Windows and X11 an input method can pass a plain key through as a \
                 commit and as a key press both. Each key must type one character.",
        );
        scaffold::row(ui, |ui| {
            TextEdit::new(&s.plain)
                .placeholder("type abc")
                .size((Sizing::fixed(240.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| {
                    Action::TextInput(TextInputAction::EditPlain(v.to_owned()))
                });
        });
        let count = fmt!(
            ui,
            "{} chars from {} edits",
            s.plain.chars().count(),
            s.plain_edits
        );
        scaffold::readout(ui, k, "typed", count);
    });

    // An input method's composition and its candidate window need a real one, which no harness
    // drives.
    scaffold::checklist(
        ui,
        &[
            "While composing, the preedit shows underlined at the caret",
            "The candidate window opens next to the caret, and follows it",
            "'bound value' stays the same until the composition commits",
            "Enter commits the composition only; a second Enter submits the field",
            "Escape while composing cancels the composition and keeps focus",
            "With an input method on in its Latin mode, typing abc shows abc, once",
        ],
    );
}
