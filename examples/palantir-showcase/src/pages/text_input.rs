//! Text input: fields, what an edit reports, and typing through an input method.

use std::collections::VecDeque;

use palantir::{
    Button, Commands, Configure, EditEnd, EditableLabel, FontFamily, HAlign, Panel, SizeSpec,
    Sizing, Switch, Text, TextEdit, VAlign, WidgetId,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, readout, row};

const SOURCE: Source = Source {
    file: "pages/text_input.rs",
    text: include_str!("text_input.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    text: String,
    longest: i32,
    is_multiline: bool,
    align: HAlign,
    selects_all: bool,
    from: String,
    to: String,
    layer: String,
    logged: String,
    /// The last few reports, the newest first.
    log: VecDeque<Report>,
    composed: String,
}

/// What a field reports of an edit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Report {
    FocusGained,
    Changed,
    Committed,
    Ended(EditEnd),
    FocusLost,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Text(String),
    Longest(i32),
    Multiline(bool),
    Align(HAlign),
    SelectsAll(bool),
    From(String),
    To(String),
    Copy,
    Paste,
    Layer(String),
    /// Turn the label into a field.
    Rename,
    Logged(String),
    Report(Report),
    Composed(String),
}

const LOG_LEN: usize = 6;

impl Default for State {
    fn default() -> Self {
        Self {
            text: String::from("Edit me"),
            longest: 40,
            is_multiline: false,
            align: HAlign::Left,
            selects_all: false,
            from: String::from("Copy me"),
            to: String::new(),
            layer: String::from("Layer 1"),
            logged: String::from("Edit me"),
            log: VecDeque::with_capacity(LOG_LEN),
            composed: String::new(),
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, commands: &mut Commands<Action>) {
        match edit {
            Edit::Text(text) => self.text = text,
            Edit::Longest(longest) => self.longest = longest,
            Edit::Multiline(on) => self.is_multiline = on,
            Edit::Align(align) => self.align = align,
            Edit::SelectsAll(on) => self.selects_all = on,
            Edit::From(text) => self.from = text,
            Edit::To(text) => self.to = text,
            Edit::Copy => commands.copy_text(self.from.as_str()),
            Edit::Paste => commands.paste_text(|text| Action::TextInput(Edit::To(text))),
            Edit::Layer(name) => self.layer = name,
            Edit::Rename => EditableLabel::start_editing(commands, layer_id()),
            Edit::Logged(text) => {
                self.logged = text;
                self.log(Report::Changed);
            }
            Edit::Report(report) => self.log(report),
            Edit::Composed(text) => self.composed = text,
        }
    }

    fn log(&mut self, report: Report) {
        self.log.truncate(LOG_LEN - 1);
        self.log.push_front(report);
    }
}

const FIELD: Demo = Demo::new("A field", SOURCE, "fn field");
const CLIPBOARD: Demo = Demo::new("The clipboard", SOURCE, "fn clipboard")
    .about("A field copies and pastes by its own keys. An app can do so too, by a command.");
const RENAME: Demo = Demo::new("Rename in place", SOURCE, "fn rename")
    .about("Double-click the name. Enter keeps the new one, and Escape the old one.");
const REPORTS: Demo = Demo::new("What an edit reports", SOURCE, "fn reports")
    .about("Click into the field, type, and leave it by Enter, by Escape or by a click elsewhere.");
const COMPOSED: Demo = Demo::new("An input method", SOURCE, "fn composed").about(
    "Japanese, Chinese and Korean are composed in place. The app gets the text once it is done.",
);

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const ALIGNS: [(HAlign, &str); 3] = [
        (HAlign::Left, "Left"),
        (HAlign::Center, "Center"),
        (HAlign::Right, "Right"),
    ];
    let state = &app.pages.text_input;
    FIELD.show_with(
        ui,
        app,
        |ui| field(ui, state),
        |ui| {
            choice(ui, "Align", state.align, &ALIGNS, |v| {
                Action::TextInput(Edit::Align(v))
            });
            knob(ui, "Longest", state.longest, 1.0..=80.0, "", |v| {
                Action::TextInput(Edit::Longest(v))
            });
            Switch::new(state.is_multiline)
                .label("Many lines")
                .show(ui)
                .on_change(ui, |on| Action::TextInput(Edit::Multiline(on)));
            Switch::new(state.selects_all)
                .label("A click selects all")
                .show(ui)
                .on_change(ui, |on| Action::TextInput(Edit::SelectsAll(on)));
        },
    );
    CLIPBOARD.show(ui, app, |ui| clipboard(ui, state));
    RENAME.show(ui, app, |ui| rename(ui, state));
    REPORTS.show_with(ui, app, |ui| reports(ui, state), |ui| log(ui, state));
    COMPOSED.show_with(
        ui,
        app,
        |ui| composed(ui, state),
        |ui| {
            let composing = ui.focused().and_then(|field| ui.ime_preedit(field));
            let text = match composing.map(|preedit| preedit.text.to_owned()) {
                Some(text) => ui.intern(&text),
                None => ui.intern("nothing"),
            };
            readout(ui, "Being composed", text);
            readout(ui, "The app has", state.composed.as_str());
        },
    );
}

fn field(ui: &mut Ui, state: &State) {
    let height = if state.is_multiline {
        Sizing::fixed(120.0)
    } else {
        Sizing::HUG
    };
    TextEdit::new(&state.text)
        .placeholder("Type here")
        .max_chars(state.longest.unsigned_abs() as usize)
        .multiline(state.is_multiline)
        .text_align((state.align, VAlign::Top))
        .select_all_on_focus(state.selects_all)
        .size((Sizing::FILL, height))
        .show(ui)
        .on_change(ui, |text| Action::TextInput(Edit::Text(text)));
}

fn clipboard(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        TextEdit::new(&state.from)
            .size((220.0, Sizing::HUG))
            .show(ui)
            .on_change(ui, |text| Action::TextInput(Edit::From(text)));
        Button::new()
            .label("Copy")
            .show(ui)
            .on_click(ui, |_| Action::TextInput(Edit::Copy));
        Button::new()
            .label("Paste")
            .show(ui)
            .on_click(ui, |_| Action::TextInput(Edit::Paste));
        TextEdit::new(&state.to)
            .placeholder("Pasted here")
            .size((220.0, Sizing::HUG))
            .show(ui)
            .on_change(ui, |text| Action::TextInput(Edit::To(text)));
    });
}

fn layer_id() -> WidgetId {
    WidgetId::from_hash("showcase::text_input::layer")
}

fn rename(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        EditableLabel::new(state.layer.as_str())
            .id(layer_id())
            .size((220.0, Sizing::HUG))
            .show(ui)
            .on_commit(ui, |name| Action::TextInput(Edit::Layer(name)));
        Button::new()
            .label("Rename")
            .show(ui)
            .on_click(ui, |_| Action::TextInput(Edit::Rename));
    });
}

fn reports(ui: &mut Ui, state: &State) {
    let report = |report| Action::TextInput(Edit::Report(report));
    TextEdit::new(&state.logged)
        .size(SizeSpec::FILL_W)
        .show(ui)
        .on_focus(ui, move |is_gained| {
            report(if is_gained {
                Report::FocusGained
            } else {
                Report::FocusLost
            })
        })
        .on_change(ui, |text| Action::TextInput(Edit::Logged(text)))
        .on_commit(ui, move |_| report(Report::Committed))
        .on_end(ui, move |end| report(Report::Ended(end)));
}

fn log(ui: &mut Ui, state: &State) {
    readout(ui, "Reports", "newest first");
    Panel::vstack().gap(4.0).show(ui, |ui| {
        for idx in 0..LOG_LEN {
            let line = state.log.get(idx).map_or("–", |report| match report {
                Report::FocusGained => "on_focus: gained",
                Report::Changed => "on_change",
                Report::Committed => "on_commit",
                Report::Ended(EditEnd::Submitted) => "on_end: submitted",
                Report::Ended(EditEnd::Canceled) => "on_end: canceled",
                Report::Ended(EditEnd::Blurred) => "on_end: blurred",
                Report::FocusLost => "on_focus: lost",
            });
            Text::new(line)
                .id_salt(idx)
                .family(FontFamily::MONO)
                .font_size(13.0)
                .show(ui);
        }
    });
}

fn composed(ui: &mut Ui, state: &State) {
    TextEdit::new(&state.composed)
        .placeholder("Type with an input method")
        .size(SizeSpec::FILL_W)
        .show(ui)
        .on_change(ui, |text| Action::TextInput(Edit::Composed(text)));
}
