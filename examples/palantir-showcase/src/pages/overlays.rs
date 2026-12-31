//! Overlays: menus, popups, dialogs and tooltips, which float over the page.

use std::time::Duration;

use palantir::{
    Align, Anchor, AnchorAlign, Button, ButtonTheme, Configure, FontWeight, Justify, Key, Menu,
    MenuBar, MenuItem, MenuSeparator, Modal, Panel, Popup, Shortcut, SizeSpec, Sizing, Switch,
    Text, TextWrap, Tooltip,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, readout, row, tile};
use crate::style::{self, BLUE};

const SOURCE: Source = Source {
    file: "pages/overlays.rs",
    text: include_str!("overlays.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    picked: &'static str,
    side: Side,
    along: AnchorAlign,
    is_popup_shown: bool,
    is_asking: bool,
    answer: &'static str,
    tip_delay_ms: f32,
    tip_width: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Below,
    Above,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Pick(&'static str),
    Side(Side),
    Along(AnchorAlign),
    ShowPopup(bool),
    Ask,
    Answer(&'static str),
    CloseQuestion,
    TipDelay(f32),
    TipWidth(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            picked: "nothing yet",
            side: Side::Below,
            along: AnchorAlign::Center,
            is_popup_shown: true,
            is_asking: false,
            answer: "none yet",
            tip_delay_ms: 500.0,
            tip_width: 280.0,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Pick(name) => self.picked = name,
            Edit::Side(side) => self.side = side,
            Edit::Along(along) => self.along = along,
            Edit::ShowPopup(on) => self.is_popup_shown = on,
            Edit::Ask => self.is_asking = true,
            Edit::Answer(answer) => self.answer = answer,
            Edit::CloseQuestion => self.is_asking = false,
            Edit::TipDelay(delay_ms) => self.tip_delay_ms = delay_ms,
            Edit::TipWidth(width) => self.tip_width = width,
        }
    }
}

const MENUS: Demo = Demo::new("Menus", SOURCE, "fn menus")
    .about("Dropped by a button, or opened by a right-click on the blue box.");
const BAR: Demo = Demo::new("A menu bar", SOURCE, "fn menu_bar")
    .about("While one menu is open, moving onto another title opens that one, and so do ← and →.");
const BESIDE: Demo = Demo::new("A popup beside a widget", SOURCE, "fn beside")
    .about("It turns to the other side where the window has no room for it.")
    .drawing(420.0, 170.0);
const DIALOG: Demo = Demo::new("A dialog", SOURCE, "fn dialog")
    .about("It dims the window and holds the keyboard until it is answered. Escape closes it.");
const TIPS: Demo = Demo::new("Tooltips", SOURCE, "fn tips")
    .about("Once one has shown, the next comes at once: sweep along the buttons.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const SIDES: [(Side, &str); 4] = [
        (Side::Below, "Below"),
        (Side::Above, "Above"),
        (Side::Left, "Left"),
        (Side::Right, "Right"),
    ];
    const ALONG: [(AnchorAlign, &str); 3] = [
        (AnchorAlign::Start, "Start"),
        (AnchorAlign::Center, "Center"),
        (AnchorAlign::End, "End"),
    ];
    let state = &app.pages.overlays;
    let accent = style::accent_button(&app.look.palette(ui.color_scheme()));
    MENUS.show_with(ui, app, menus, |ui| readout(ui, "Picked", state.picked));
    BAR.show_with(ui, app, menu_bar, |ui| readout(ui, "Picked", state.picked));
    BESIDE.show_with(
        ui,
        app,
        |ui| beside(ui, state),
        |ui| {
            choice(ui, "Side", state.side, &SIDES, |v| {
                Action::Overlays(Edit::Side(v))
            });
            choice(ui, "Along it", state.along, &ALONG, |v| {
                Action::Overlays(Edit::Along(v))
            });
            Switch::new(state.is_popup_shown)
                .label("Show it")
                .show(ui)
                .on_change(ui, |on| Action::Overlays(Edit::ShowPopup(on)));
        },
    );
    DIALOG.show_with(
        ui,
        app,
        |ui| {
            Button::new()
                .label("Delete all…")
                .show(ui)
                .on_click(ui, |_| Action::Overlays(Edit::Ask));
            if state.is_asking {
                dialog(ui, &accent);
            }
        },
        |ui| readout(ui, "Answer", state.answer),
    );
    TIPS.show_with(
        ui,
        app,
        |ui| tips(ui, state),
        |ui| {
            knob(ui, "Delay", state.tip_delay_ms, 0.0..=1500.0, " ms", |v| {
                Action::Overlays(Edit::TipDelay(v))
            });
            knob(ui, "Widest", state.tip_width, 120.0..=400.0, " px", |v| {
                Action::Overlays(Edit::TipWidth(v))
            });
        },
    );
}

fn menus(ui: &mut Ui) {
    let pick = |name| move |_| Action::Overlays(Edit::Pick(name));
    row(ui, |ui| {
        let button = Button::new().label("Edit ▾").show(ui);
        Menu::below(&button).show(ui, |ui| {
            MenuItem::new("Copy")
                .shortcut(Shortcut::ctrl('C'))
                .show(ui)
                .on_click(ui, pick("Copy"));
            MenuItem::new("Paste").disabled(true).show(ui);
            MenuSeparator::new().show(ui);
            MenuItem::new("Delete")
                .shortcut(Shortcut::key(Key::Backspace))
                .show(ui)
                .on_click(ui, pick("Delete"));
        });
        let area = Panel::zstack().id_salt("area").show(ui, |ui| {
            tile(ui, "Right-click me", BLUE, (180.0, 64.0));
        });
        Menu::context(&area.response).show(ui, |ui| {
            for name in ["Cut", "Copy", "Duplicate"] {
                MenuItem::new(name)
                    .id_salt(name)
                    .show(ui)
                    .on_click(ui, pick(name));
            }
        });
    });
}

fn menu_bar(ui: &mut Ui) {
    MenuBar::new().show(ui, |bar| {
        for (title, names) in [
            ("File", ["New", "Open…", "Save"]),
            ("Edit", ["Undo", "Redo", "Copy"]),
            ("View", ["Zoom In", "Zoom Out", "Fit"]),
        ] {
            bar.menu(title, |ui| {
                for name in names {
                    MenuItem::new(name)
                        .id_salt(name)
                        .show(ui)
                        .on_click(ui, move |_| Action::Overlays(Edit::Pick(name)));
                }
            });
        }
    });
}

fn beside(ui: &mut Ui, state: &State) {
    let target = Panel::zstack().align(Align::CENTER).show(ui, |ui| {
        tile(ui, "The widget", BLUE, (150.0, 48.0));
    });
    if state.is_popup_shown {
        let side = match state.side {
            Side::Below => Anchor::below,
            Side::Above => Anchor::above,
            Side::Left => Anchor::left_of,
            Side::Right => Anchor::right_of,
        };
        Popup::new()
            .beside(&target.response, |rect| {
                side(rect).with_align(state.along).with_gap(8.0)
            })
            // Stays open while a press lands elsewhere, on the controls here.
            .click_outside(None)
            .padding((12.0, 6.0))
            .show(ui, |ui| {
                Text::new("Popup").show(ui);
            });
    }
}

fn dialog(ui: &mut Ui, accent: &ButtonTheme) {
    let modal = Modal::new().show(ui, |ui| {
        Panel::vstack()
            .size((360.0, Sizing::HUG))
            .gap(12.0)
            .show(ui, |ui| {
                Text::new("Delete everything?")
                    .font_size(18.0)
                    .weight(FontWeight::SEMI_BOLD)
                    .show(ui);
                Text::new("All of it goes, and nothing brings it back.")
                    .size(SizeSpec::FILL_W)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
                Panel::hstack()
                    .size(SizeSpec::FILL_W)
                    .gap(8.0)
                    .justify(Justify::End)
                    .show(ui, |ui| {
                        Button::new()
                            .label("Cancel")
                            .show(ui)
                            .on_click(ui, |_| Action::Overlays(Edit::Answer("Cancel")))
                            .closes_overlay(ui);
                        Button::new()
                            .label("Delete")
                            .style(accent)
                            .show(ui)
                            .on_click(ui, |_| Action::Overlays(Edit::Answer("Delete")))
                            .closes_overlay(ui);
                    });
            });
    });
    modal
        .response
        .on_close(ui, |_| Action::Overlays(Edit::CloseQuestion));
}

fn tips(ui: &mut Ui, state: &State) {
    let delay = Duration::from_secs_f32(state.tip_delay_ms / 1000.0);
    row(ui, |ui| {
        for (name, tip) in [
            ("One", "Hover here first, and wait."),
            (
                "Two",
                "This one came at once. A longer tip breaks into lines at the width the slider sets.",
            ),
            (
                "Three",
                "Leave the row for a second, and the next one waits again.",
            ),
        ] {
            let button = Button::new().id_salt(name).label(name).show(ui);
            Tooltip::on(&button, tip)
                .delay(delay)
                .max_size((state.tip_width, f32::INFINITY))
                .show(ui);
        }
        let off = Button::new().label("Disabled").disabled(true).show(ui);
        Tooltip::on(&off, "A disabled button can say why it is.")
            .when_disabled(true)
            .show(ui);
    });
}
