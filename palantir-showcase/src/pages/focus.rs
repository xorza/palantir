//! Keyboard focus end to end. Palantir's harness tests hold each behavior a section shows, so the
//! page carries no list to check by hand.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::appearance::Appearance;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;
use palantir::widget::Recorder;
use palantir::{
    Axis, Button, Checkbox, ColorButton, ColorPicker, ComboBox, Configure, DragValue, FocusPolicy,
    FocusRingTheme, Grid, Modal, Panel, PopupTrigger, RadioGroup, Response, SizeSpec, Sizing,
    Slider, Switch, Text, TextEdit, Track, WidgetId, Window, WindowSettings,
};

static PLANS: [&str; 3] = ["Free", "Pro", "Team"];
const LIST: [&str; 5] = ["Inbox", "Drafts", "Sent", "Archive", "Trash"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Size {
    Small,
    Medium,
    Large,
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

#[derive(Debug, Default)]
struct Seen(Option<&'static str>);

impl Seen {
    const fn note(&mut self, name: &'static str, focused: bool) {
        if focused {
            self.0 = Some(name);
        }
    }
}

fn form_id() -> WidgetId {
    WidgetId::from_hash("showcase::focus::form")
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<State, _>(|app, s| page(ui, k, s, app));
}

fn page(ui: &mut Ui, k: Kit, s: &mut State, app: &mut AppState) {
    let mut seen = Seen::default();

    tab_order(ui, k, s, &mut seen);
    order_and_stops(ui, k, &mut seen);
    arrow_groups(ui, k, s, &mut seen);
    containment(ui, k, s, &mut seen);
    programmatic(ui, k, s, &mut seen);
    policy(ui, k, app.settings.focus_policy);
    ring(ui, k, &mut app.appearance);

    // Responses read last frame's focus, so a change shows one frame late.
    if seen.0 != s.focused {
        s.focused = seen.0;
        ui.request_repaint();
    }
}

fn tab_order(ui: &mut Ui, k: Kit, s: &mut State, seen: &mut Seen) {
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
            form(ui, k, s, seen);
        });
}

fn form(ui: &mut Ui, k: Kit, s: &mut State, seen: &mut Seen) {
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
            let r = TextEdit::new(&mut s.name)
                .placeholder("Ada Lovelace")
                .grid_cell((0, 1))
                .size(SizeSpec::FILL_W)
                .show(ui);
            seen.note("Name", r.response.focused);
            let r = TextEdit::new(&mut s.email)
                .placeholder("ada@example.com")
                .grid_cell((1, 1))
                .size(SizeSpec::FILL_W)
                .show(ui);
            seen.note("Email", r.response.focused);
            let r = Checkbox::new(s.subscribe)
                .label("Send me the newsletter")
                .grid_cell((2, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.subscribe, v));
            seen.note("Newsletter", r.focused);
            let r = Switch::new(s.dark)
                .label("Dark")
                .grid_cell((3, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.dark, v));
            seen.note("Theme", r.focused);
            let r = Slider::new(s.volume, 0.0..=1.0)
                .grid_cell((4, 1))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.volume, v));
            seen.note("Volume", r.focused);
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
                        seen.note(label, r.focused);
                    }
                })
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.size, v));
            let r = ComboBox::new(&s.plan, PLANS)
                .grid_cell((6, 1))
                .size((Sizing::fixed(160.0), Sizing::HUG))
                .show(ui)
                .on_change(ui, |v| Action::set(|s: &mut State| &mut s.plan, v));
            seen.note("Plan", r.focused);
            let r = DragValue::new(&mut s.seats)
                .range(1.0..=50.0)
                .speed(0.1)
                .grid_cell((7, 1))
                .size((Sizing::fixed(100.0), Sizing::HUG))
                .show(ui);
            seen.note("Seats", r.response.focused);
            Panel::hstack()
                .gap(M.space.sm)
                .grid_cell((8, 1))
                .show(ui, |ui| {
                    let r = Button::new().label("Submit").show(ui);
                    seen.note("Submit", r.focused);
                    let r = Button::new().label("Cancel").show(ui);
                    seen.note("Cancel", r.focused);
                });
        });
}

fn order_and_stops(ui: &mut Ui, k: Kit, seen: &mut Seen) {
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
                seen.note("tab_idx −1", r.focused);
                let r = Button::new().label("tab_idx 1").tab_idx(1).show(ui);
                seen.note("tab_idx 1", r.focused);
                let r = Button::new()
                    .label("tab_stop(false)")
                    .tab_stop(false)
                    .show(ui);
                seen.note("tab_stop(false)", r.focused);
                Button::new().label("disabled").disabled(true).show(ui);
            });
        });
}

fn arrow_groups(ui: &mut Ui, k: Kit, s: &mut State, seen: &mut Seen) {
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
                        seen.note(label, r.focused);
                    }
                    let r = TextEdit::new(&mut s.search)
                        .placeholder("search")
                        .size((Sizing::fixed(160.0), Sizing::HUG))
                        .show(ui);
                    seen.note("search", r.response.focused);
                    let r = Button::new().label("Clear").show(ui);
                    if r.clicked() {
                        s.search.clear();
                    }
                    seen.note("Clear", r.focused);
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
                            .show(ui);
                        if r.clicked() {
                            s.picked = i;
                        }
                        seen.note(label, r.focused);
                    }
                });
            scaffold::readout(ui, k, "opened", LIST[s.picked]);
        });
}

fn containment(ui: &mut Ui, k: Kit, s: &mut State, seen: &mut Seen) {
    Section::new("Focus inside overlays")
        .apis(&[
            api!(Modal::new),
            api!(PopupTrigger::on as fn(&'static Response) -> PopupTrigger<'static>),
            api!(Recorder::focus_first_within),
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
                seen.note("Open dialog", r.focused);
                r.on_click(ui, |_| Action::page(|s: &mut State| s.dialog_open = true));
                let trigger = Button::new().label("Filters ▾").show(ui);
                seen.note("Filters ▾", trigger.focused);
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
                                    Action::page(move |s: &mut State| s.filters[i] = on)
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

fn dialog(ui: &mut Ui, k: Kit, s: &mut State) {
    let shown = Modal::new().show(ui, |ui| {
        Panel::vstack()
            .gap(M.space.md)
            .size((Sizing::fixed(300.0), Sizing::HUG))
            .show(ui, |ui| {
                Text::new("Rename layer").style(&k.t.body()).show(ui);
                TextEdit::new(&mut s.dialog_note)
                    .placeholder("new name")
                    .size(SizeSpec::FILL_W)
                    .show(ui);
                scaffold::row(ui, |ui| {
                    Button::new().label("Cancel").show(ui).closes_overlay(ui);
                    Button::new().label("Rename").show(ui).closes_overlay(ui);
                });
            });
    });
    shown
        .response
        .on_close(ui, |_| Action::page(|s: &mut State| s.dialog_open = false));
}

fn programmatic(ui: &mut Ui, k: Kit, s: &mut State, seen: &mut Seen) {
    Section::new("Focus from code")
        .apis(&[
            api!(Recorder::set_focus),
            api!(Recorder::clear_focus),
            api!(Recorder::focus_first_within),
            api!(TextEdit::select_all_on_focus),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "set_focus keeps whether the ring shows from the last input, so a button \
                 clicked with the pointer moves focus without a ring, and one pressed with \
                 Space moves it with one.",
            );
            scaffold::row(ui, |ui| {
                let field = TextEdit::new(&mut s.target)
                    .select_all_on_focus(true)
                    .size((Sizing::fixed(180.0), Sizing::HUG))
                    .show(ui);
                seen.note("the target field", field.response.focused);
                let field = field.response.id;
                if Button::new().label("Focus the field").show(ui).clicked() {
                    ui.set_focus(field);
                }
                if Button::new().label("Focus the form").show(ui).clicked() {
                    ui.focus_first_within(form_id());
                }
                if Button::new().label("Clear focus").show(ui).clicked() {
                    ui.clear_focus();
                }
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
            .on_change(ui, |policy| {
                Action::app(move |app| app.settings.focus_policy = policy)
            });
        });
}

fn ring(ui: &mut Ui, k: Kit, look: &mut Appearance) {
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
            let mut color = ring.color;
            let mut reset = false;
            scaffold::row(ui, |ui| {
                Text::new("width").style(&k.t.caption()).show(ui);
                Slider::new(ring.width, 0.0..=4.0)
                    .step(0.5)
                    .size((Sizing::fixed(160.0), Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |width| {
                        Action::app(move |app| app.appearance.set_ring_width(width))
                    });
                Text::new("color").style(&k.t.caption()).show(ui);
                ColorButton::new(ColorPicker::new(&mut color)).show(ui);
                reset = Button::new().label("Reset").show(ui).clicked();
            });
            if reset {
                look.reset_ring();
                return;
            }
            if color != ring.color {
                look.set_ring_color(color);
            }
        });
}
