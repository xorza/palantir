//! Focus and keyboard: where the keys go, and how Tab and the arrows move that.

use palantir::{
    Axis, Button, Checkbox, Commands, Configure, FocusPolicy, Panel, Slider, Switch, TabEnd,
    TextEdit, WidgetId,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, readout, row};
use crate::look;

const SOURCE: Source = Source {
    file: "pages/focus.rs",
    text: include_str!("focus.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    name: String,
    is_subscribed: bool,
    is_dark: bool,
    volume: f64,
    is_bold: bool,
    is_italic: bool,
    is_underlined: bool,
    target: String,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Name(String),
    Subscribe(bool),
    Dark(bool),
    Volume(f64),
    Bold,
    Italic,
    Underline,
    Target(String),
    /// Give the keys to the field.
    FocusField,
    /// Give them to the first control of the form.
    EnterForm,
    ClearFocus,
}

impl Default for State {
    fn default() -> Self {
        Self {
            name: String::new(),
            is_subscribed: true,
            is_dark: false,
            volume: 0.4,
            is_bold: true,
            is_italic: false,
            is_underlined: false,
            target: String::from("Its text gets selected"),
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit, commands: &mut Commands<Action>) {
        match edit {
            Edit::Name(name) => self.name = name,
            Edit::Subscribe(on) => self.is_subscribed = on,
            Edit::Dark(on) => self.is_dark = on,
            Edit::Volume(volume) => self.volume = volume,
            Edit::Bold => self.is_bold = !self.is_bold,
            Edit::Italic => self.is_italic = !self.is_italic,
            Edit::Underline => self.is_underlined = !self.is_underlined,
            Edit::Target(text) => self.target = text,
            Edit::FocusField => commands.focus(target_id()),
            Edit::EnterForm => commands.focus_within(form_id(), TabEnd::First),
            Edit::ClearFocus => commands.clear_focus(),
        }
    }
}

fn form_id() -> WidgetId {
    WidgetId::from_hash("showcase::focus::form")
}

fn target_id() -> WidgetId {
    WidgetId::from_hash("showcase::focus::target")
}

const FORM: Demo = Demo::new("Tab through a form", SOURCE, "fn form")
    .about("Tab goes on, Shift Tab back, and Space presses. The ring shows while the keyboard is what moves the focus.");
const ORDER: Demo = Demo::new("An order of your own", SOURCE, "fn order")
    .about("Tab goes by the order of the code, unless a widget says otherwise.");
const ARROWS: Demo = Demo::new("The arrows in a toolbar", SOURCE, "fn toolbar").about(
    "Click one of them, then press ← and →. The field keeps the arrows it needs for itself.",
);
const BY_CODE: Demo = Demo::new("From code", SOURCE, "fn by_code")
    .about("The buttons send a command, which moves the focus once the frame is done.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const POLICIES: [(FocusPolicy, &str); 2] = [
        (FocusPolicy::ClearOnMiss, "Drops it"),
        (FocusPolicy::PreserveOnMiss, "Keeps it"),
    ];
    let state = &app.pages.focus;
    FORM.show_with(
        ui,
        app,
        |ui| form(ui, state),
        |ui| {
            let from = match (ui.focused(), ui.is_focus_visible()) {
                (None, _) => "nothing",
                (Some(_), true) => "the keyboard",
                (Some(_), false) => "a click",
            };
            readout(ui, "The focus came from", from);
            let policy = app.window.focus_policy;
            choice(
                ui,
                "A click on nothing",
                policy,
                &POLICIES,
                Action::FocusPolicy,
            );
            knob(
                ui,
                "Width of the ring",
                app.look.ring_width,
                0.0..=4.0,
                " px",
                |width| Action::Look(look::Edit::RingWidth(width)),
            );
        },
    );
    ORDER.show(ui, app, order);
    ARROWS.show(ui, app, |ui| toolbar(ui, state));
    BY_CODE.show(ui, app, |ui| by_code(ui, state));
}

fn form(ui: &mut Ui, state: &State) {
    Panel::vstack().id(form_id()).gap(14.0).show(ui, |ui| {
        TextEdit::new(&state.name)
            .placeholder("Your name")
            .size((300.0, 36.0))
            .show(ui)
            .on_change(ui, |name| Action::Focus(Edit::Name(name)));
        Checkbox::new(state.is_subscribed)
            .label("Send me the news")
            .show(ui)
            .on_change(ui, |on| Action::Focus(Edit::Subscribe(on)));
        Switch::new(state.is_dark)
            .label("Dark letters")
            .show(ui)
            .on_change(ui, |on| Action::Focus(Edit::Dark(on)));
        Slider::new(state.volume, 0.0..=1.0)
            .size((300.0, 16.0))
            .show(ui)
            .on_change(ui, |volume| Action::Focus(Edit::Volume(volume)));
    });
}

fn order(ui: &mut Ui) {
    row(ui, |ui| {
        Button::new().label("Second").tab_idx(1).show(ui);
        Button::new()
            .label("First of the page")
            .tab_idx(-1)
            .show(ui);
        Button::new()
            .label("By a click alone")
            .tab_stop(false)
            .show(ui);
        Button::new().label("Never").disabled(true).show(ui);
    });
}

fn toolbar(ui: &mut Ui, state: &State) {
    Panel::hstack()
        .gap(8.0)
        .arrow_focus(Axis::X)
        .show(ui, |ui| {
            for (name, is_on, edit) in [
                ("Bold", state.is_bold, Edit::Bold),
                ("Italic", state.is_italic, Edit::Italic),
                ("Underline", state.is_underlined, Edit::Underline),
            ] {
                Button::new()
                    .id_salt(name)
                    .label(name)
                    .selected(is_on)
                    .show(ui)
                    .on_click(ui, move |_| Action::Focus(edit.clone()));
            }
            TextEdit::new(&state.name)
                .placeholder("A field among them")
                .size((220.0, 36.0))
                .show(ui)
                .on_change(ui, |name| Action::Focus(Edit::Name(name)));
        });
}

fn by_code(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        TextEdit::new(&state.target)
            .id(target_id())
            .select_all_on_focus(true)
            .size((220.0, 36.0))
            .show(ui)
            .on_change(ui, |text| Action::Focus(Edit::Target(text)));
        for (name, edit) in [
            ("Focus the field", Edit::FocusField),
            ("Focus the form", Edit::EnterForm),
            ("Drop the focus", Edit::ClearFocus),
        ] {
            Button::new()
                .id_salt(name)
                .label(name)
                .show(ui)
                .on_click(ui, move |_| Action::Focus(edit.clone()));
        }
    });
}
