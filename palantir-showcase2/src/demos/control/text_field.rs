//! Text field: a target's name, typed on one line or several, bound live or kept until Enter.

use crate::action::{Action, Ui};
use palantir::{
    Align, Button, Configure, EditEnd, EditableLabel, Key, Panel, Response, Shortcut, SizeSpec,
    Sizing, Text, TextEdit, TextEvent, TextWrap, UiCommands, WidgetId, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Bound,
    Buffered,
    Rename,
}
const FIELDS: [Choice<Field>; 3] = [
    choice!("Bound", Field::Bound),
    choice!("Buffered", Field::Buffered),
    choice!("Label that edits", Field::Rename),
];
const ALIGNS: [Choice<Align>; 3] = [
    choice!("Left", Align::TOP_LEFT),
    choice!("Center", Align::TOP),
    choice!("Right", Align::TOP_RIGHT),
];

#[derive(Debug)]
pub(crate) struct TextFields {
    field: Field,
    multiline: bool,
    most_chars: i32,
    align: Align,
    select_all: bool,
    name: String,
    edges: Edges,
}

impl Default for TextFields {
    fn default() -> Self {
        Self {
            field: Field::Bound,
            multiline: false,
            most_chars: 60,
            align: Align::TOP_LEFT,
            select_all: false,
            name: String::from("Ring Nebula"),
            edges: Edges::default(),
        }
    }
}

impl Demo for TextFields {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Settings],
            apis: &[
                api!(TextEdit::new as fn(&'static str) -> TextEdit<'static>),
                api!(TextEdit::multiline),
                api!(TextEdit::max_chars),
                api!(TextEdit::select_all_on_focus),
                api!(type EditableLabel),
                api!(type EditEnd),
                api!(UiCommands::copy_text as fn(&mut UiCommands, String)),
            ],
        }),
        label: "Text field",
        blurb: "Edits the app's String as you type, or keeps its own text until Enter.",
        gestures: &[
            Gesture::Act("type"),
            Gesture::Chord(Shortcut::key(Key::Enter)),
            Gesture::Chord(Shortcut::key(Key::Escape)),
        ],
        source: source!("src/demos/control/text_field.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Bound",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Buffered",
            set: |d| {
                *d = Self {
                    field: Field::Buffered,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Label that edits",
            set: |d| {
                *d = Self {
                    field: Field::Rename,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Several lines",
            set: |d| {
                *d = Self {
                    multiline: true,
                    most_chars: 400,
                    name: String::from(
                        "Clear since ten, no wind.\nThe Ring Nebula first, then the Veil.",
                    ),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Centered, 12 at most",
            set: |d| {
                *d = Self {
                    most_chars: 12,
                    align: Align::TOP,
                    select_all: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(field), &FIELDS);
        inspector.count(field!(most_chars), 1..=400);
        inspector.group("Bound and buffered");
        inspector.flag(field!(multiline));
        inspector.choice(field!(align), &ALIGNS);
        inspector.flag(field!(select_all));
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        let height = if self.multiline {
            Sizing::fixed(96.0)
        } else {
            Sizing::HUG
        };
        let most = usize::try_from(self.most_chars).expect("the knob holds a count");
        form(ui, k, |ui| {
            let edited = match self.field {
                Field::Rename => {
                    let label = EditableLabel::new(&self.name).max_chars(most);
                    label.id(field_id()).show(ui)
                }
                Field::Bound | Field::Buffered => {
                    let edit = TextEdit::new(&self.name);
                    edit.id(field_id())
                        .placeholder("a name")
                        .max_chars(most)
                        .multiline(self.multiline)
                        .text_align(self.align)
                        .select_all_on_focus(self.select_all)
                        .size((Sizing::FILL, height))
                        .show(ui)
                }
            };
            // Each edit is the app's as it is typed, or the text once Enter or a blur ends it.
            if self.field == Field::Bound {
                edited.on_change(ui, Self::rename);
            } else {
                edited.on_commit(ui, Self::rename);
            }
            Edges::follow(ui, edited);
            held(ui, k, &self.name);
            self.edges.show(ui, k);
        });
    }
}

impl TextFields {
    fn rename(name: &str) -> Action {
        let name = name.to_owned();
        stage::change(|app: &mut Self| app.name = name)
    }
}

fn form(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(400.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.md)
        .chrome(k.t.card())
        .show(ui, |ui| {
            Text::new("Target").style(&k.t.strong()).show(ui);
            body(ui);
        });
}

/// What the app holds, with the clipboard beside it.
fn held(ui: &mut Ui, k: Kit, name: &str) {
    let line = fmt!(ui, "{name:?}, {} chars", name.chars().count());
    Text::new(line)
        .style(&k.t.mono(k.t.ink_dim))
        .size(SizeSpec::FILL_W)
        .text_wrap(TextWrap::Ellipsis)
        .show(ui);
    Panel::hstack().gap(M.space.sm).show(ui, |ui| {
        let copy = Button::new().label("Copy it").show(ui);
        copy.on_click(ui, |_| {
            Action::asking(|app, commands| {
                commands.copy_text(&*stage::demo::<TextFields>(app).name);
            })
        });
        let paste = Button::new().label("Paste over it").show(ui);
        paste.on_click(ui, |_| {
            Action::asking(|_, commands| commands.paste_text(|text| TextFields::rename(&text)))
        });
    });
}

/// The last edges the field reported, the newest first.
#[derive(Debug, Default)]
struct Edges([Option<&'static str>; 5]);

impl Edges {
    /// Note what `edited` gives.
    fn follow(ui: &mut Ui, edited: Response<TextEvent>) {
        let note = |edge| stage::change(move |app: &mut TextFields| app.edges.push(edge));
        edited
            .on_focus(ui, move |on| {
                note(if on { "focus gained" } else { "focus lost" })
            })
            .on_change(ui, move |_| note("changed"))
            .on_commit(ui, move |_| note("committed"))
            .on_end(ui, move |end| {
                note(match end {
                    EditEnd::Submitted => "submitted",
                    EditEnd::Canceled => "canceled",
                    EditEnd::Blurred => "blurred",
                })
            });
    }

    fn push(&mut self, edge: &'static str) {
        // Typing changes the text at each key, which one line says as well as ten.
        if self.0[0] != Some(edge) {
            self.0.rotate_right(1);
            self.0[0] = Some(edge);
        }
    }

    fn show(&self, ui: &mut Ui, k: Kit) {
        let [Some(newest), ..] = self.0 else {
            Text::new("No edge yet: click the field")
                .style(&k.t.caption())
                .show(ui);
            return;
        };
        Panel::hstack().gap(M.space.md).show(ui, |ui| {
            let older = self.0[1..].iter().flatten();
            Text::new(newest).style(&k.t.mono(k.t.ink)).show(ui);
            for (idx, edge) in older.enumerate() {
                Text::new(*edge)
                    .id_salt(idx)
                    .style(&k.t.mono(k.t.ink_faint))
                    .show(ui);
            }
        });
    }
}

fn field_id() -> WidgetId {
    WidgetId::from_hash("showcase::text_field::field")
}

#[cfg(test)]
mod tests {

    use palantir::glam::UVec2;
    use palantir::{Harness, Key};

    use crate::app_state::MAIN_WINDOW;
    use crate::demos::control::text_field::{TextFields, field_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    /// Typed text reaches the app's String at once from a bound field, and on Enter alone from a
    /// buffered one.
    #[test]
    fn a_buffered_field_keeps_its_text_until_enter() {
        for (preset, while_typing) in [("Bound", "Ring NebulaX"), ("Buffered", "Ring Nebula")] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .mono()
                .actions()
                .build();
            let mut shell = Shell::open(Page::TextField, h.assets());
            shell.frame(&mut h, |shell, ui| {
                set_preset::<TextFields>(shell, preset);
                shell.show(MAIN_WINDOW, ui);
            });
            h.frame_app(&mut shell);
            let name =
                |shell: &mut Shell| demo::<TextFields, _>(shell, |fields| fields.name.clone());
            let field = h.ui().response_for(field_id()).layout_rect.unwrap();
            h.click(field.center());
            h.frame_app(&mut shell);
            h.key(Key::End);
            h.type_text("X");
            h.frame_app(&mut shell);
            assert_eq!(name(&mut shell), while_typing, "{preset}");
            h.key(Key::Enter);
            h.frame_app(&mut shell);
            assert_eq!(name(&mut shell), "Ring NebulaX", "{preset}");
        }
    }
}
