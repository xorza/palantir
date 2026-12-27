//! Choices: how an app asks when its updates come, one control at a time.

use crate::action::Ui;
use palantir::{
    Axis, Checkbox, ComboBox, Configure, Expander, Key, Panel, RadioGroup, RadioLook, RadioOptions,
    Shortcut, SizeSpec, Sizing, Switch, Text, TextEdit, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, choice};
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

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.choice("control", &mut self.control, &CONTROLS);
        inspector.flag("disabled", &mut self.disabled);
        inspector.group("Radio group");
        inspector.choice("axis", &mut self.axis, &AXES);
        inspector.group("Expander");
        inspector.flag("keep_body", &mut self.keep_body);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        updates_card(ui, k, self.disabled, |ui| {
            match self.control {
                Control::Radio => {
                    let group = RadioGroup::new(&mut self.updates);
                    group.axis(self.axis).gap(12.0).show(ui, updates);
                }
                Control::Segmented => {
                    let group = RadioGroup::new(&mut self.updates);
                    let group = group.look(RadioLook::Segment(None)).axis(Axis::X);
                    group.size(SizeSpec::FILL_W).show(ui, updates);
                }
                Control::ComboBox => {
                    let updates = &mut self.updates;
                    let combo = ComboBox::labeled(updates, Updates::ALL, |one| one.label());
                    combo.size(SizeSpec::FILL_W).show(ui);
                }
                Control::Switch => {
                    Switch::new(&mut self.metered).label(METERED).show(ui);
                }
                Control::Checkbox => {
                    Checkbox::new(&mut self.metered).label(METERED).show(ui);
                }
                Control::Expander => {
                    // A closed body forgets its caret and selection unless it is kept.
                    let network = Expander::new("Network").keep_body(self.keep_body);
                    let proxy = &mut self.proxy;
                    network.show(ui, |ui| {
                        TextEdit::new(proxy).size(SizeSpec::FILL_W).show(ui)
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
    /// `control` alone, on what a new page holds.
    fn pick(&mut self, control: Control) {
        *self = Self {
            control,
            ..Self::default()
        };
    }
}
