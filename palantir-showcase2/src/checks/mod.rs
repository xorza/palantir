//! What a person checks by hand, as no harness can: the platform's pointers, a real input method,
//! a real window's close button, and rounded clips looked at closely.

mod clips;

use palantir::{
    Align, Checkbox, Configure, CursorIcon, Panel, Sense, SizeSpec, Sizing, Text, TextEdit,
    TextWrap, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, PageKind, source};
use crate::look::kit::Kit;
use crate::look::tokens::{M, MEASURE};

pub(crate) const ENTRY: &Entry = &Entry {
    kind: PageKind::Checks,
    label: "Checks",
    blurb: "What no test can see: pointers, an input method, the close button, the edges of clips.",
    gestures: &[],
    source: source!("src/checks/mod.rs"),
    prepare: |_| {},
    show,
};

/// The boxes of all the lists, one bit each.
const ITEMS: usize = INPUT_METHOD.len() + CLOSE.len();
const _: () = assert!(ITEMS <= 32, "the ticks hold 32 boxes");

const INPUT_METHOD: [&str; 6] = [
    "While composing, the text so far shows underlined at the caret",
    "The candidate window opens next to the caret, and follows it",
    "The bound value stays the same until the composition commits",
    "Enter commits the composition only; a second Enter submits the field",
    "Escape while composing cancels the composition and keeps focus",
    "With an input method on in its Latin mode, typing abc shows abc, once",
];
const CLOSE: [&str; 3] = [
    "With \"unsaved\" off on the Windows page, the close button closes the window",
    "With it on, the close button shows a dialog instead",
    "Cancel keeps the window open, and Close closes it",
];

const CURSORS: [(CursorIcon, &str); 10] = [
    (CursorIcon::Default, "Default"),
    (CursorIcon::Pointer, "Pointer"),
    (CursorIcon::Text, "Text"),
    (CursorIcon::Grab, "Grab"),
    (CursorIcon::Grabbing, "Grabbing"),
    (CursorIcon::Move, "Move"),
    (CursorIcon::Crosshair, "Crosshair"),
    (CursorIcon::EwResize, "EwResize"),
    (CursorIcon::NsResize, "NsResize"),
    (CursorIcon::NotAllowed, "NotAllowed"),
];

/// What a person does at the checks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChecksAction {
    /// The input method's field says this now.
    Type(String),
    /// Tick or clear the box at this place of [`ITEMS`].
    Tick(usize),
}

#[derive(Debug, Default)]
pub(crate) struct Checks {
    ticks: u32,
    typed: String,
    edits: u32,
}

impl Checks {
    pub(crate) fn update(&mut self, action: ChecksAction) {
        match action {
            ChecksAction::Type(text) => {
                self.typed = text;
                self.edits += 1;
            }
            ChecksAction::Tick(idx) => self.ticks ^= 1 << idx,
        }
    }
}

fn show(ui: &mut Ui, app: &AppState, k: Kit) {
    let checks = &app.checks;
    part(ui, k, "Pointers", |ui| {
        note(ui, k, "Hover each: the platform draws its own.");
        cursors(ui, k);
    });
    part(ui, k, "Input method", |ui| {
        let how = "Turn on an input method, such as Japanese, Romaji on macOS: type nihon, \
                       Space to pick a candidate, Enter to commit.";
        note(ui, k, how);
        input_method(ui, k, checks);
        list(ui, checks.ticks, 0, &INPUT_METHOD);
    });
    part(ui, k, "The close button", |ui| {
        list(ui, checks.ticks, INPUT_METHOD.len(), &CLOSE);
    });
    part(ui, k, "Rounded clips", |ui| {
        let what = "Each clip cuts what runs past it along its own arc, smooth and with nothing \
                        left outside; one inside another is cut by both.";
        note(ui, k, what);
        clip_cases(ui, k);
    });
}

fn part(ui: &mut Ui, k: Kit, title: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt(title)
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .show(ui, |ui| {
            Text::new(title).style(&k.t.subtitle()).show(ui);
            body(ui);
        });
}

fn note(ui: &mut Ui, k: Kit, text: &'static str) {
    Text::new(text)
        .id_salt("note")
        .style(&k.t.caption())
        .size(SizeSpec::FILL_W)
        .max_size((MEASURE, f32::INFINITY))
        .text_wrap(TextWrap::WrapWithOverflow)
        .show(ui);
}

fn tiles(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::wrap_hstack()
        .id_salt("tiles")
        .size(SizeSpec::FILL_W)
        .gap(M.space.md)
        .line_gap(M.space.md)
        .show(ui, body);
}

fn cursors(ui: &mut Ui, k: Kit) {
    tiles(ui, |ui| {
        for (icon, name) in CURSORS {
            let hovered = Panel::zstack()
                .id_salt(name)
                .size((Sizing::fixed(120.0), Sizing::fixed(48.0)))
                .child_align(Align::CENTER)
                .sense(Sense::HOVER)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    Text::new(name).style(&k.t.caption()).show(ui);
                })
                .response
                .hovered();
            if hovered {
                ui.request_cursor(icon);
            }
        }
    });
}

fn input_method(ui: &mut Ui, k: Kit, checks: &Checks) {
    TextEdit::new(&checks.typed)
        .placeholder("type with an input method")
        .size(SizeSpec::FILL_W)
        .max_size((420.0, f32::INFINITY))
        .show(ui)
        .on_change(ui, |text| {
            Action::Checks(ChecksAction::Type(text.to_owned()))
        });
    let composing = ui
        .ime_preedit()
        .map_or_else(String::new, |preedit| preedit.text.to_owned());
    let line = fmt!(
        ui,
        "composing {composing:?}\nbound {:?}, {} edits",
        checks.typed,
        checks.edits
    );
    Text::new(line).style(&k.t.mono(k.t.ink)).show(ui);
}

/// A box for each of `items`, whose ticks start at bit `from`.
fn list(ui: &mut Ui, ticks: u32, from: usize, items: &[&'static str]) {
    for (idx, &item) in (from..).zip(items) {
        Checkbox::new(ticks & (1 << idx) != 0)
            .id_salt(item)
            .label(item)
            .show(ui)
            .on_change(ui, move |_| Action::Checks(ChecksAction::Tick(idx)));
    }
}

fn clip_cases(ui: &mut Ui, k: Kit) {
    tiles(ui, |ui| {
        for case in &clips::CASES {
            Panel::vstack()
                .id_salt(case.label)
                .gap(M.space.xs)
                .show(ui, |ui| {
                    Panel::canvas()
                        .size((Sizing::fixed(clips::BOARD), Sizing::fixed(clips::BOARD)))
                        .show(ui, |ui| (case.show)(ui, k));
                    Text::new(case.label).style(&k.t.caption()).show(ui);
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness};

    use crate::checks::{CLOSE, INPUT_METHOD};
    use crate::page::Page;
    use crate::shell::Shell;

    /// A click ticks its own box, whichever list it is in, and a second one clears it.
    #[test]
    fn each_box_holds_its_own_tick() {
        let mut h = Harness::builder(UVec2::new(1400, 1000))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Checks, h.assets());
        h.session(&mut shell).settle().unwrap();
        for (label, ticks) in [
            (INPUT_METHOD[1], 0b10),
            (CLOSE[0], 0b100_0010),
            (INPUT_METHOD[1], 0b100_0000),
        ] {
            h.click(label);
            h.session(&mut shell).settle().unwrap();
            let held = shell.app.checks.ticks;
            assert_eq!(held, ticks, "{label}");
        }
    }
}
