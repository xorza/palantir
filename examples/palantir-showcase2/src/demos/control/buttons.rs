//! Buttons: a recorder's one button, in each look a theme gives it.

use palantir::{
    Align, Border, Button, ButtonTheme, Chrome, Configure, InnerResponse, Key, Panel, Rect,
    RgbaF32, Shape, Shortcut, Sizing, StatefulLook, Text, TextStyle, TextStyleOverrides,
    WidgetLook, WidgetsTheme, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::{Kit, on_swatch_style};
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, choice, field};
use crate::stage::{self, Demo, Preset};

/// A button's own body, as a plain function.
type Body = fn(&mut Ui, &TextStyle);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Stock,
    Accent,
    Subtle,
    Outlined,
    Danger,
}
const LOOKS: [Choice<Look>; 5] = [
    choice!("Stock", Look::Stock),
    choice!("Accent", Look::Accent),
    choice!("Subtle", Look::Subtle),
    choice!("Outlined, the app's", Look::Outlined),
    choice!("Danger, the app's", Look::Danger),
];
const WIDTHS: [Choice<Sizing>; 3] = [
    choice!("Hug", Sizing::HUG),
    choice!("Fixed", Sizing::fixed(240.0)),
    choice!("Fill", Sizing::FILL),
];

#[derive(Debug)]
pub(crate) struct Buttons {
    look: Look,
    width: Sizing,
    toggles: bool,
    dot: bool,
    disabled: bool,
    /// Whether a button that toggles is down.
    on: bool,
    presses: u32,
}

impl Default for Buttons {
    fn default() -> Self {
        Self {
            look: Look::Stock,
            width: Sizing::HUG,
            toggles: false,
            dot: false,
            disabled: false,
            on: false,
            presses: 0,
        }
    }
}

impl Demo for Buttons {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Settings],
            apis: &[
                api!(Button::label as fn(Button<'static>, &'static str) -> Button<'static>),
                api!(Button::selected),
                api!(Button::show_with as fn(Button<'static>, &mut Ui, Body) -> InnerResponse<()>),
                api!(ButtonTheme::accent),
                api!(ButtonTheme::subtle),
                api!(type StatefulLook),
                api!(type WidgetLook),
            ],
        }),
        label: "Buttons",
        blurb: "Pressed by the pointer or the keyboard, in a stock look or one of the app's own.",
        gestures: &[
            Gesture::Act("click"),
            Gesture::Chord(Shortcut::key(Key::Char(' '))),
        ],
        source: source!("src/demos/control/buttons.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Stock",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Accent",
            set: |d| {
                *d = Self {
                    look: Look::Accent,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Subtle",
            set: |d| {
                *d = Self {
                    look: Look::Subtle,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Outlined",
            set: |d| {
                *d = Self {
                    look: Look::Outlined,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Danger",
            set: |d| {
                *d = Self {
                    look: Look::Danger,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Toggle",
            set: |d| {
                *d = Self {
                    toggles: true,
                    dot: true,
                    on: true,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Disabled",
            set: |d| {
                *d = Self {
                    disabled: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(look), &LOOKS);
        inspector.choice(field!(width), &WIDTHS);
        inspector.flag(field!(toggles));
        inspector.flag(field!(dot));
        inspector.flag(field!(disabled));
    }

    fn stage(&self, ui: &mut Ui, app: &AppState, k: Kit) {
        let palette = app.appearance.palette(ui.color_scheme());
        let theme = match self.look {
            Look::Stock => ui.theme_part::<WidgetsTheme>().button.clone(),
            Look::Accent => ButtonTheme::accent(palette, &M),
            Look::Subtle => ButtonTheme::subtle(palette, &M),
            Look::Outlined => outlined(k, &ui.theme_part::<WidgetsTheme>().button),
            Look::Danger => danger(k, &ui.theme_part::<WidgetsTheme>().button),
        };
        recorder(ui, k, self.presses, |ui| {
            let button = Button::new()
                .label("Record")
                .style(&theme)
                .size((self.width, 32.0))
                .selected(self.toggles && self.on)
                .disabled(self.disabled);
            let pressed = if self.dot {
                let button = button.padding((28.0, 6.0, 12.0, 6.0));
                button.show_with(ui, dot_before_label).response
            } else {
                button.show(ui)
            };
            pressed.on_click(ui, |_| Self::press());
        });
    }
}

impl Buttons {
    fn press() -> Action {
        stage::change(|demo: &mut Self| {
            demo.on = !demo.on;
            demo.presses += 1;
        })
    }
}

/// The button over the count of its presses.
fn recorder(ui: &mut Ui, k: Kit, presses: u32, button: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((320.0, Sizing::HUG))
        .gap(M.space.lg)
        .child_align(Align::CENTER)
        .show(ui, |ui| {
            button(ui);
            let count = fmt!(ui, "pressed {presses}×");
            Text::new(count).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
}

/// A shape of the app's own in the room left of the label, in the ink the button's look gives it.
fn dot_before_label(ui: &mut Ui, text: &TextStyle) {
    let left = Rect::new(12.0, 12.0, 8.0, 8.0);
    ui.add_shape(Shape::circle().at(left), text.color);
}

fn framed(fill: RgbaF32, border: RgbaF32) -> Chrome {
    Chrome::rounded(fill, M.radius.control).with_border(Border::new(border, M.stroke.hairline))
}

/// Transparent, its border in the accent; as wide as the stock button's, so a label sizes alike.
fn outlined(k: Kit, stock: &ButtonTheme) -> ButtonTheme {
    let look = |alpha: f32| {
        let accent = k.t.accent;
        WidgetLook::new(framed(accent.with_alpha(alpha), accent))
            .with_text(TextStyleOverrides::NONE.with_color(k.t.ink))
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0),
            hovered: look(0.18),
            active: look(0.35),
            disabled: stock.unselected.disabled.clone(),
        },
        ..stock.clone()
    }
}

/// Red under the swatch ink, which holds 4.5:1 on it; hovered and pressed it goes towards white,
/// which only raises that.
fn danger(k: Kit, stock: &ButtonTheme) -> ButtonTheme {
    let look = |white: f32| {
        let RgbaF32 { r, g, b, .. } = k.swatch.red;
        let toward = |channel: f32| channel + (1.0 - channel) * white;
        let fill = RgbaF32::new(toward(r), toward(g), toward(b), 1.0);
        WidgetLook::new(framed(fill, fill))
            .with_text(TextStyleOverrides::NONE.with_color(on_swatch_style().color))
    };
    ButtonTheme {
        unselected: StatefulLook {
            normal: look(0.0),
            hovered: look(0.12),
            active: look(0.24),
            disabled: stock.unselected.disabled.clone(),
        },
        ..stock.clone()
    }
}
