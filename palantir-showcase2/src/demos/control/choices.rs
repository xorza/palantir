//! Choices: how an app asks when its updates come, one control at a time.

use palantir::{
    Axis, Checkbox, ComboBox, Configure, Expander, Key, Panel, RadioGroup, RadioLook, RadioOptions,
    Shortcut, SizeSpec, Sizing, Switch, Text, TextEdit, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    Radio,
    Segmented,
    ComboBox,
    Switch,
    Checkbox,
    Expander,
}
const CONTROLS: [Choice<Control>; 6] = [
    choice!("Radio group", Control::Radio),
    choice!("Segments", Control::Segmented),
    choice!("Combo box", Control::ComboBox),
    choice!("Switch", Control::Switch),
    choice!("Checkbox", Control::Checkbox),
    choice!("Expander", Control::Expander),
];
const AXES: [Choice<Axis>; 2] = [choice!("Column", Axis::Y), choice!("Row", Axis::X)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Updates {
    Automatic,
    Ask,
    Never,
}

impl Updates {
    const ALL: [Self; 3] = [Self::Automatic, Self::Ask, Self::Never];

    const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Ask => "Ask first",
            Self::Never => "Never",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Choices {
    control: Control,
    axis: Axis,
    disabled: bool,
    keep_body: bool,
    updates: Updates,
    metered: bool,
    proxy: String,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            control: Control::Radio,
            axis: Axis::Y,
            disabled: false,
            keep_body: false,
            updates: Updates::Ask,
            metered: true,
            proxy: String::from("proxy.example"),
        }
    }
}

impl Demo for Choices {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Settings],
            apis: &[
                api!(RadioGroup::<Updates>::look),
                api!(RadioLook::Segment),
                api!(type ComboBox),
                api!(Switch::new),
                api!(Checkbox::new),
                api!(Expander::keep_body),
                api!(Panel::disabled),
            ],
        }),
        label: "Choices",
        blurb: "One of several, on or off, open or closed. Each control writes to the app's own value.",
        gestures: &[
            Gesture::Act("click"),
            Gesture::Chord(Shortcut::key(Key::Char(' '))),
            Gesture::Act("↑↓"),
        ],
        source: source!("src/demos/control/choices.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Radio group",
            set: |d| d.pick(Control::Radio),
        },
        Preset {
            name: "Segments",
            set: |d| d.pick(Control::Segmented),
        },
        Preset {
            name: "Combo box",
            set: |d| d.pick(Control::ComboBox),
        },
        Preset {
            name: "Switch",
            set: |d| d.pick(Control::Switch),
        },
        Preset {
            name: "Checkbox",
            set: |d| d.pick(Control::Checkbox),
        },
        Preset {
            name: "Expander",
            set: |d| d.pick(Control::Expander),
        },
        Preset {
            name: "Disabled",
            set: |d| {
                d.pick(Control::Segmented);
                d.disabled = true;
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(control), &CONTROLS);
        inspector.flag(field!(disabled));
        inspector.group("Radio group");
        inspector.choice(field!(axis), &AXES);
        inspector.group("Expander");
        inspector.flag(field!(keep_body));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        updates_card(ui, k, self.disabled, |ui| {
            match self.control {
                Control::Radio => {
                    let group = RadioGroup::new(&self.updates);
                    let group = group.axis(self.axis).gap(12.0).show(ui, updates);
                    group.on_change(ui, Self::update_by);
                }
                Control::Segmented => {
                    let group = RadioGroup::new(&self.updates);
                    let group = group.look(RadioLook::Segment(None)).axis(Axis::X);
                    let group = group.size(SizeSpec::FILL_W).show(ui, updates);
                    group.on_change(ui, Self::update_by);
                }
                Control::ComboBox => {
                    let updates = &self.updates;
                    let combo = ComboBox::labeled(updates, Updates::ALL, |one| one.label());
                    let combo = combo.size(SizeSpec::FILL_W).show(ui);
                    combo.on_change(ui, Self::update_by);
                }
                Control::Switch => {
                    let switch = Switch::new(self.metered).label(METERED).show(ui);
                    switch.on_change(ui, Self::meter);
                }
                Control::Checkbox => {
                    let checkbox = Checkbox::new(self.metered).label(METERED).show(ui);
                    checkbox.on_change(ui, Self::meter);
                }
                Control::Expander => {
                    // A closed body forgets its caret and selection unless it is kept.
                    let network = Expander::new("Network").keep_body(self.keep_body);
                    let proxy = &*self.proxy;
                    network.show(ui, |ui| {
                        let proxy = TextEdit::new(proxy).size(SizeSpec::FILL_W).show(ui);
                        proxy.on_change(ui, Self::proxy_through);
                    });
                }
            }
            value(ui, k, self.updates, self.metered);
        });
    }
}

const METERED: &str = "Download on a metered line";

fn updates(ui: &mut Ui, options: &mut RadioOptions<'_, Updates>) {
    for updates in Updates::ALL {
        options.option(updates).label(updates.label()).show(ui);
    }
}

fn updates_card(ui: &mut Ui, k: Kit, disabled: bool, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(360.0), Sizing::HUG))
        .padding(M.space.xl)
        .gap(M.space.lg)
        .chrome(k.t.card())
        .disabled(disabled)
        .show(ui, |ui| {
            Text::new("App updates").style(&k.t.strong()).show(ui);
            body(ui);
        });
}

/// What the app holds now.
fn value(ui: &mut Ui, k: Kit, updates: Updates, metered: bool) {
    let line = fmt!(ui, "updates: {updates:?}\nmetered: {metered}");
    Text::new(line)
        .style(&k.t.mono(k.t.ink_dim))
        .margin((0.0, M.space.sm, 0.0, 0.0))
        .show(ui);
}

impl Choices {
    /// The app takes what a group or a list hands it.
    fn update_by(updates: Updates) -> Action {
        stage::change(move |app: &mut Self| app.updates = updates)
    }

    fn proxy_through(proxy: &str) -> Action {
        let proxy = proxy.to_owned();
        stage::change(|app: &mut Self| app.proxy = proxy)
    }

    fn meter(metered: bool) -> Action {
        stage::change(move |app: &mut Self| app.metered = metered)
    }

    /// `control` alone, on what a new page holds.
    fn pick(&mut self, control: Control) {
        *self = Self {
            control,
            ..Self::default()
        };
    }
}
