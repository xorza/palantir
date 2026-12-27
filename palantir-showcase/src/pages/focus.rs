//! Keyboard focus end to end. Palantir's harness tests hold each behavior a section shows, so the
//! page carries no list to check by hand.

use palantir::{
    Axis, Button, Checkbox, ColorButton, ColorPicker, ComboBox, Configure, DragValue, FocusPolicy,
    FocusRingTheme, Grid, Modal, Panel, PopupTrigger, RadioGroup, Response, SizeSpec, Sizing,
    Slider, Switch, TabEnd, Text, TextEdit, Track, UiCommands, WidgetId, Window, WindowSettings,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::appearance::{Appearance, AppearanceAction};
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

static PLANS: [&str; 3] = ["Free", "Pro", "Team"];
const LIST: [&str; 5] = ["Inbox", "Drafts", "Sent", "Archive", "Trash"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Size {
    Small,
    Medium,
    Large,
}

/// What a person does at the page, past its fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FocusAction {
    /// The control the page calls `name` has the focus now, or lost it.
    Note {
        name: &'static str,
        gained: bool,
    },
    /// Hand the focus to this widget.
    Move(WidgetId),
    /// Hand the focus to the form's first control.
    EnterForm,
    Clear,
    /// What a press on nothing does to the focus.
    SetPolicy(FocusPolicy),
}

impl FocusAction {
    pub(crate) fn apply(self, app: &mut AppState, commands: &mut UiCommands) {
        match self {
            Self::Note { name, gained } => {
                let focused = &mut app.pages.state::<State>().focused;
                if gained {
                    *focused = Some(name);
                } else if *focused == Some(name) {
                    *focused = None;
                }
            }
            Self::Move(id) => commands.focus(id),
            Self::EnterForm => commands.focus_within(form_id(), TabEnd::First),
            Self::Clear => commands.clear_focus(),
            Self::SetPolicy(policy) => app.settings.focus_policy = policy,
        }
    }
}

#[derive(Debug)]
struct State {
    name: String,
    email: String,
    subscribe: bool,
    dark: bool,
    volume: f64,
    size: Size,
    plan: &'static str,
    seats: i64,
    search: String,
    picked: usize,
    dialog_open: bool,
    dialog_note: String,
    filters: [bool; 3],
    target: String,
    focused: Option<&'static str>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            name: String::new(),
            email: String::new(),
            subscribe: true,
            dark: false,
            volume: 0.4,
            size: Size::Medium,
            plan: PLANS[1],
            seats: 3,
            search: String::new(),
            picked: 0,
            dialog_open: false,
            dialog_note: String::new(),
            filters: [true, false, true],
            target: String::from("select me"),
            focused: None,
        }
    }
}

/// Have the page say `name` while `response`'s control is in focus.
fn note<E>(ui: &mut Ui, name: &'static str, response: Response<E>) {
    response.on_focus(ui, move |gained| {
        Action::Focus(FocusAction::Note { name, gained })
    });
}

fn form_id() -> WidgetId {
    WidgetId::from_hash("showcase::focus::form")
}

/// What the page keeps, ahead of its records.
pub(crate) fn prepare(app: &mut AppState) {
    app.pages.open::<State>();
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    page(ui, k, app.pages.get::<State>(), app);
}

fn page(ui: &mut Ui, k: Kit, s: &State, app: &AppState) {
    tab_order(ui, k, s);
    order_and_stops(ui, k);
    arrow_groups(ui, k, s);
    containment(ui, k, s);
    programmatic(ui, k, s);
    policy(ui, k, app.settings.focus_policy);
    ring(ui, k, &app.appearance);
}

fn tab_order(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Tab order")
        .apis(&[api!(Window::focused), api!(Window::is_focus_visible)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Tab and Shift+Tab visit every enabled control in record order, wrapping \
                 at the ends of the window. The ring shows only when focus came from the \
                 keyboard, as CSS's :focus-visible does.",
            );
            scaffold::well(ui, k, |ui| {
                let focus = match (s.focused, ui.focused()) {
                    (Some(name), _) => name,
                    (None, Some(_)) => "a control outside this page's demos",
                    (None, None) => "nothing",
                };
                scaffold::readout(ui, k, "focused", focus);
                let via = match (ui.focused(), ui.is_focus_visible()) {
                    (None, _) => "—",
                    (Some(_), true) => "keyboard — the ring shows",
                    (Some(_), false) => "pointer — no ring",
                };
                scaffold::readout(ui, k, "came from", via);
            });
            form(ui, k, s);
        });
}

fn form(ui: &mut Ui, k: Kit, s: &State) {
    const LABELS: [&str; 8] = [
        "Name",
        "Email",
        "Newsletter",
        "Theme",
        "Volume",
        "Size",
        "Plan",
        "Seats",
    ];
    Grid::new()
        .id(form_id())
        .cols([Track::HUG.with_min(90.0), Track::FILL.with_max(320.0)])
        .rows([Track::HUG; LABELS.len() + 1])
        .gap(M.space.lg)
        .line_gap(M.space.md)
        .size(SizeSpec::FILL_W)
        .show(ui, |ui| {
            for (row, label) in LABELS.iter().enumerate() {
                Text::new(*label)
                    .id_salt(row)
                    .style(&k.t.caption())
                    .grid_cell((row as u16, 0))
                    .show(ui);
            }
            let r = TextEdit::new(&s.name)
                .placeholder("Ada Lovelace")
                .grid_cell((0, 1))
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| {
                    Action::set(|s: &mut State| &mut s.name, v.to_owned())
                });
            note(ui, "Name", r);
            let r = TextEdit::new(&s.email)
                .placeholder("ada@example.com")
                .grid_cell((1, 1))
                .size(SizeSpec::FILL_W)
                .show(ui)
                .on_change(ui, |v| {
                    Action::set(|s: &mut State| &mut s.email, v.to_owned())
                });
            note(ui, "Email", r);
            let r = Checkbox::new(s.subscribe)
                .label("Send me the newsletter")
                .grid_cell((2, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.subscribe, v));
            note(ui, "Newsletter", r);
            let r = Switch::new(s.dark)
                .label("Dark")
                .grid_cell((3, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.dark, v));
            note(ui, "Theme", r);
            let r = Slider::new(s.volume, 0.0..=1.0)
                .grid_cell((4, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.volume, v));
            note(ui, "Volume", r);
            RadioGroup::new(&s.size)
                .axis(Axis::X)
                .gap(M.space.md)
                .grid_cell((5, 1))
                .show(ui, |ui, options| {
                    for (value, label) in [
                        (Size::Small, "Small"),
                        (Size::Medium, "Medium"),
                        (Size::Large, "Large"),
                    ] {
                        let r = options.option(value).label(label).show(ui);
                        note(ui, label, r);
                    }
                })
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.size, v));
            let r = ComboBox::new(&s.plan, PLANS)
                .grid_cell((6, 1))
                .size((Sizing::fixed(160.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.plan, v));
            note(ui, "Plan", r);
            let r = DragValue::new(s.seats)
                .range(1.0..=50.0)
                .speed(0.1)
                .grid_cell((7, 1))
                .size((Sizing::fixed(100.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.seats, v));
            note(ui, "Seats", r);
            Panel::hstack()
                .gap(M.space.sm)
                .grid_cell((8, 1))
                .show(ui, |ui| {
                    let r = Button::new().label("Submit").show(ui);
                    note(ui, "Submit", r);
                    let r = Button::new().label("Cancel").show(ui);
                    note(ui, "Cancel", r);
                });
        });
}

fn order_and_stops(ui: &mut Ui, k: Kit) {
    Section::new("Order and stops")
        .apis(&[
            api!(Button::tab_idx),
            api!(Button::tab_stop),
            api!(Button::disabled),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Tab visits stops in ascending tab_idx, record order breaking ties, over \
                 the whole window: −1 goes ahead of every unindexed control, 1 behind them. \
                 A control out of the Tab order still takes focus from a click.",
            );
            scaffold::row(ui, |ui| {
                let r = Button::new().label("tab_idx −1").tab_idx(-1).show(ui);
                note(ui, "tab_idx −1", r);
                let r = Button::new().label("tab_idx 1").tab_idx(1).show(ui);
                note(ui, "tab_idx 1", r);
                let r = Button::new()
                    .label("tab_stop(false)")
                    .tab_stop(false)
                    .show(ui);
                note(ui, "tab_stop(false)", r);
                Button::new().label("disabled").disabled(true).show(ui);
            });
        });
}

fn arrow_groups(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Arrow groups")
        .apis(&[api!(Panel::arrow_focus)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Inside a group the arrows along its axis move focus to the next or previous \
                 stop, wrapping — WAI-ARIA's toolbars, menus and lists. Tab still stops on \
                 each item. A control inside that claims an arrow keeps it.",
            );
            Panel::hstack()
                .gap(M.space.sm)
                .padding(M.space.sm)
                .chrome(k.t.card())
                .arrow_focus(Axis::X)
                .show(ui, |ui| {
                    for label in ["Bold", "Italic", "Underline"] {
                        let r = Button::new().id_salt(label).label(label).show(ui);
                        note(ui, label, r);
                    }
                    let r = TextEdit::new(&s.search)
                        .placeholder("search")
                        .size((Sizing::fixed(160.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| {
                            Action::set(|s: &mut State| &mut s.search, v.to_owned())
                        });
                    note(ui, "search", r);
                    let r = Button::new().label("Clear").show(ui).on_click(ui, |_| {
                        Action::set(|s: &mut State| &mut s.search, String::new())
                    });
                    note(ui, "Clear", r);
                });
            Panel::vstack()
                .gap(M.space.xxs)
                .padding(M.space.sm)
                .size((Sizing::fixed(200.0), Sizing::HUG))
                .chrome(k.t.card())
                .arrow_focus(Axis::Y)
                .show(ui, |ui| {
                    for (i, label) in LIST.iter().enumerate() {
                        let r = Button::new()
                            .id_salt(i)
                            .label(*label)
                            .size(SizeSpec::FILL_W)
                            .show(ui)
                            .on_click(ui, move |_| Action::set(|s: &mut State| &mut s.picked, i));
                        note(ui, label, r);
                    }
                });
            scaffold::readout(ui, k, "opened", LIST[s.picked]);
        });
}

fn containment(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Focus inside overlays")
        .apis(&[
            api!(Modal::new),
            api!(PopupTrigger::on as fn(&'static Response) -> PopupTrigger<'static>),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "An open dialog keeps Tab inside itself, and a popup does while it holds \
                 focus. When either closes, focus goes back to the control that opened it. \
                 A popup opened from the keyboard takes focus; one opened by a click does \
                 not.",
            );
            scaffold::row(ui, |ui| {
                let r = Button::new().label("Open dialog").show(ui);
                note(ui, "Open dialog", r);
                r.on_click(ui, |_| {
                    Action::set(|s: &mut State| &mut s.dialog_open, true)
                });
                let trigger = Button::new().label("Filters ▾").show(ui);
                note(ui, "Filters ▾", trigger);
                PopupTrigger::on(&trigger)
                    .padding(M.space.md)
                    .gap(M.space.sm)
                    .show(ui, |ui| {
                        for (i, label) in ["Unread", "Starred", "Has files"].into_iter().enumerate()
                        {
                            Checkbox::new(s.filters[i])
                                .id_salt(i)
                                .label(label)
                                .show(ui)
                                .on_change(ui, move |on| {
                                    Action::knob(move |s: &mut State| s.filters[i] = on)
                                });
                        }
                        Button::new().label("Done").show(ui).closes_overlay(ui);
                    });
            });
            if s.dialog_open {
                dialog(ui, k, s);
            }
        });
}

fn dialog(ui: &mut Ui, k: Kit, s: &State) {
    let shown = Modal::new().show(ui, |ui| {
        Panel::vstack()
            .gap(M.space.md)
            .size((Sizing::fixed(300.0), Sizing::HUG))
            .show(ui, |ui| {
                Text::new("Rename layer").style(&k.t.body()).show(ui);
                TextEdit::new(&s.dialog_note)
                    .placeholder("new name")
                    .size(SizeSpec::FILL_W)
                    .show(ui)
                    .on_change(ui, |v| {
                        Action::set(|s: &mut State| &mut s.dialog_note, v.to_owned())
                    });
                scaffold::row(ui, |ui| {
                    Button::new().label("Cancel").show(ui).closes_overlay(ui);
                    Button::new().label("Rename").show(ui).closes_overlay(ui);
                });
            });
    });
    shown.response.on_close(ui, |_| {
        Action::set(|s: &mut State| &mut s.dialog_open, false)
    });
}

fn programmatic(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Focus from code")
        .apis(&[
            api!(UiCommands::focus),
            api!(UiCommands::clear_focus),
            api!(UiCommands::focus_within),
            api!(TextEdit::select_all_on_focus),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The command keeps whether the ring shows from the last input, so a button \
                 clicked with the pointer moves focus without a ring, and one pressed with \
                 Space moves it with one.",
            );
            scaffold::row(ui, |ui| {
                let field = TextEdit::new(&s.target)
                    .select_all_on_focus(true)
                    .size((Sizing::fixed(180.0), Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| {
                        Action::set(|s: &mut State| &mut s.target, v.to_owned())
                    });
                let id = field.id;
                note(ui, "the target field", field);
                Button::new()
                    .label("Focus the field")
                    .show(ui)
                    .on_click(ui, move |_| Action::Focus(FocusAction::Move(id)));
                Button::new()
                    .label("Focus the form")
                    .show(ui)
                    .on_click(ui, |_| Action::Focus(FocusAction::EnterForm));
                Button::new()
                    .label("Clear focus")
                    .show(ui)
                    .on_click(ui, |_| Action::Focus(FocusAction::Clear));
            });
        });
}

fn policy(ui: &mut Ui, k: Kit, policy: FocusPolicy) {
    Section::new("Focus policy")
        .apis(&[api!(type WindowSettings), api!(FocusPolicy::PreserveOnMiss)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "What a press on nothing focusable does to focus. The shell puts the default \
                 back on every other page, so the choice here stays on this page.",
            );
            scaffold::radio_row(ui, &policy, |ui, options| {
                for (value, label) in [
                    (FocusPolicy::ClearOnMiss, "ClearOnMiss — drop focus"),
                    (FocusPolicy::PreserveOnMiss, "PreserveOnMiss — keep it"),
                ] {
                    options.option(value).label(label).show(ui);
                }
            })
            .on_change(ui, |policy| Action::Focus(FocusAction::SetPolicy(policy)));
        });
}

fn ring(ui: &mut Ui, k: Kit, look: &Appearance) {
    Section::new("Ring theme")
        .apis(&[api!(Window::theme), api!(type FocusRingTheme)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The framework draws the ring, not the widget, from one slot of the theme. \
                 The values below edit the tour's appearance, which builds the theme of either \
                 scheme, so every page shows the change. The color follows the accent until \
                 one is picked here.",
            );
            let ring = look.ring(ui.color_scheme());
            scaffold::row(ui, |ui| {
                Text::new("width").style(&k.t.caption()).show(ui);
                Slider::new(ring.width, 0.0..=4.0)
                    .step(0.5)
                    .size((Sizing::fixed(160.0), Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |width| {
                        Action::Appearance(AppearanceAction::SetRingWidth(width))
                    });
                Text::new("color").style(&k.t.caption()).show(ui);
                ColorButton::new(ColorPicker::new(ring.color))
                    .show(ui)
                    .on_change(ui, |color| {
                        Action::Appearance(AppearanceAction::SetRingColor(color))
                    });
                Button::new()
                    .label("Reset")
                    .show(ui)
                    .on_click(ui, |_| Action::Appearance(AppearanceAction::ResetRing));
            });
        });
}
