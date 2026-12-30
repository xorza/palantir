//! Overlays: a picture's caption, and all that can open over it.

use std::time::Duration;

use palantir::widget::Recorder;
use palantir::{
    Align, Anchor, AnchorAlign, Axis, Button, ButtonTheme, Configure, Key, Menu, MenuBar, MenuItem,
    MenuSeparator, Modal, OverlayClose, Panel, Popup, PopupTrigger, Rect, Response, Sense,
    Shortcut, Text, Tooltip, VAlign, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::dialog::Dialog;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::change;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Overlay {
    Popup,
    Anchored,
    Tooltip,
    ContextMenu,
    MenuBar,
    Modal,
}
const OVERLAYS: [Choice<Overlay>; 6] = [
    choice!("Popup", Overlay::Popup),
    choice!("Anchored popup", Overlay::Anchored),
    choice!("Tooltip", Overlay::Tooltip),
    choice!("Context menu", Overlay::ContextMenu),
    choice!("Menu bar", Overlay::MenuBar),
    choice!("Modal", Overlay::Modal),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Below,
    Above,
    Left,
    Right,
}

impl Side {
    const fn of(self, rect: Rect) -> Anchor {
        match self {
            Self::Below => Anchor::below(rect),
            Self::Above => Anchor::above(rect),
            Self::Left => Anchor::left_of(rect),
            Self::Right => Anchor::right_of(rect),
        }
    }
}

const SIDES: [Choice<Side>; 4] = [
    choice!("Below", Side::Below),
    choice!("Above", Side::Above),
    choice!("Left", Side::Left),
    choice!("Right", Side::Right),
];
const ALIGNS: [Choice<AnchorAlign>; 3] = [
    choice!("Start", AnchorAlign::Start),
    choice!("Center", AnchorAlign::Center),
    choice!("End", AnchorAlign::End),
];

#[derive(Debug)]
pub(crate) struct Overlays {
    overlay: Overlay,
    side: Side,
    align: AnchorAlign,
    gap: f32,
    delay: f32,
    width: f32,
    asking: bool,
    /// The item or the answer picked last.
    picked: Option<&'static str>,
}

impl Default for Overlays {
    fn default() -> Self {
        Self {
            overlay: Overlay::Popup,
            side: Side::Below,
            align: AnchorAlign::Start,
            gap: 6.0,
            delay: 0.5,
            width: 240.0,
            asking: false,
            picked: None,
        }
    }
}

impl Demo for Overlays {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Settings, Page::Patchbay],
            apis: &[
                api!(PopupTrigger::on as fn(&'static Response) -> PopupTrigger<'static>),
                api!(Popup::beside as fn(_, &'static Response, fn(Rect) -> Anchor) -> _),
                api!(Anchor::with_align),
                api!(Tooltip::on as fn(&'static Response, &'static str) -> Tooltip<'static>),
                api!(Tooltip::when_disabled),
                api!(Menu::context as fn(&'static Response) -> Menu<'static>),
                api!(MenuItem::shortcut),
                api!(MenuBar::new),
                api!(Modal::new),
                api!(Response::on_close as fn(_, &'static mut Ui, fn(OverlayClose) -> Action) -> _),
                api!(Response::closes_overlay as fn(Response, &'static mut Recorder) -> Response),
            ],
        }),
        label: "Overlays",
        blurb: "Popups, tooltips, menus and dialogs, over the page and outside every clip.",
        gestures: &[
            Gesture::Act("click"),
            Gesture::Act("hover"),
            Gesture::Act("right-click"),
            Gesture::Chord(Shortcut::key(Key::Escape)),
        ],
        source: source!("src/demos/control/overlays.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Popup",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Anchored popup",
            set: |d| d.pick(Overlay::Anchored),
        },
        Preset {
            name: "Tooltip",
            set: |d| d.pick(Overlay::Tooltip),
        },
        Preset {
            name: "Context menu",
            set: |d| d.pick(Overlay::ContextMenu),
        },
        Preset {
            name: "Menu bar",
            set: |d| d.pick(Overlay::MenuBar),
        },
        Preset {
            name: "Modal",
            set: |d| d.pick(Overlay::Modal),
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 2.0,
            unit: " px",
        };
        inspector.choice(field!(overlay), &OVERLAYS);
        inspector.group("Anchored popup");
        inspector.choice(field!(side), &SIDES);
        inspector.choice(field!(align), &ALIGNS);
        inspector.number(field!(gap), px(0.0..=32.0));
        inspector.group("Tooltip");
        let delay = Number {
            range: 0.0..=1.5,
            step: 0.1,
            unit: " s",
        };
        inspector.number(field!(delay), delay);
        inspector.number(field!(width), px(120.0..=400.0));
    }

    fn stage(&self, ui: &mut Ui, app: &AppState, k: Kit) {
        match self.overlay {
            Overlay::Popup => {
                let button = Button::new().label("Edit ▾").show(ui);
                let popup = PopupTrigger::on(&button).arrow_focus(Axis::Y);
                popup.show(ui, items);
            }
            Overlay::Anchored => {
                let picture = picture(ui, k, "M57");
                let place = |rect| self.side.of(rect).with_align(self.align).with_gap(self.gap);
                Popup::new()
                    .beside(&picture, place)
                    .click_outside(None)
                    .show(ui, |ui| caption(ui, k));
            }
            Overlay::Tooltip => {
                let delay = Duration::from_secs_f32(self.delay);
                tools(ui, |tip| {
                    tip.delay(delay).max_size((self.width, f32::INFINITY))
                });
            }
            Overlay::ContextMenu => {
                let picture = picture(ui, k, "Right-click");
                Menu::context(&picture).show(ui, items);
            }
            Overlay::MenuBar => menus(ui),
            Overlay::Modal => {
                Button::new()
                    .label("Delete the night…")
                    .show(ui)
                    .on_click(ui, |_| asks(true));
                if self.asking {
                    ask(ui, app, k);
                }
            }
        }
        last(ui, k, self.picked);
    }
}

fn items(ui: &mut Ui) {
    for (label, shortcut) in [
        ("Copy", Shortcut::ctrl('C')),
        ("Cut", Shortcut::ctrl('X')),
        ("Paste", Shortcut::ctrl('V')),
    ] {
        let item = MenuItem::new(label).id_salt(label).shortcut(shortcut);
        item.show(ui).on_click(ui, move |_| pick(label));
    }
    MenuSeparator::new().show(ui);
    MenuItem::new("Share").disabled(true).show(ui);
}

fn pick(label: &'static str) -> Action {
    change(move |d: &mut Overlays| d.picked = Some(label))
}

/// Put the question up, or take it away.
fn asks(asking: bool) -> Action {
    change(move |d: &mut Overlays| d.asking = asking)
}

fn picture(ui: &mut Ui, k: Kit, label: &'static str) -> Response {
    Panel::zstack()
        .size((180.0, 110.0))
        .child_align(Align::CENTER)
        .sense(Sense::CLICK)
        .chrome(k.t.raised_box())
        .show(ui, |ui| {
            Text::new(label).style(&k.t.dim()).show(ui);
        })
        .response
}

fn caption(ui: &mut Ui, k: Kit) {
    Text::new("Ring Nebula").style(&k.t.strong()).show(ui);
    Text::new("120 × 60 s").style(&k.t.caption()).show(ui);
}

/// A row of tools, each with its tip. Once one tip shows, the next comes with no delay.
fn tools(ui: &mut Ui, set: impl Fn(Tooltip<'static>) -> Tooltip<'static>) {
    Panel::hstack()
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            for (label, tip) in [
                (
                    "Crop",
                    "Cuts the picture to a part of it, which moves and scales until you apply it.",
                ),
                ("Rotate", "Turns the picture about its middle."),
                (
                    "Stack",
                    "Off until a second frame is open: a disabled tool says why.",
                ),
            ] {
                let disabled = label == "Stack";
                let tool = Button::new().id_salt(label).label(label).disabled(disabled);
                let tool = tool.show(ui);
                set(Tooltip::on(&tool, tip)).when_disabled(true).show(ui);
            }
        });
}

/// While one menu is open, moving onto another title opens that one.
fn menus(ui: &mut Ui) {
    MenuBar::new().align(Align::TOP).show(ui, |bar| {
        for (title, rows) in [
            ("File", ["New", "Open…", "Save"]),
            ("Edit", ["Undo", "Redo", "Select all"]),
            ("View", ["Zoom in", "Zoom out", "Fit"]),
        ] {
            bar.menu(title, |ui| {
                for row in rows {
                    MenuItem::new(row)
                        .id_salt(row)
                        .show(ui)
                        .on_click(ui, move |_| pick(row));
                }
            });
        }
    });
}

/// A [`Modal`] with two answers, which one of them, Escape or a click outside closes.
fn ask(ui: &mut Ui, app: &AppState, k: Kit) {
    let accent = ButtonTheme::accent(app.appearance.palette(ui.color_scheme()), &M);
    let dialog = Dialog {
        title: "Delete the night?",
        body: "All 120 frames go, and nothing brings them back.",
    };
    let shown = dialog.show(ui, k, |ui| {
        for (label, style) in [("Cancel", None), ("Delete", Some(&accent))] {
            let answer = Button::new().id_salt(label).label(label).style(style);
            answer
                .show(ui)
                .on_click(ui, move |_| pick(label))
                .closes_overlay(ui);
        }
    });
    let closed = shown.response;
    closed.on_close(ui, |_| asks(false));
}

/// What was picked last, at the stage's foot.
fn last(ui: &mut Ui, k: Kit, picked: Option<&'static str>) {
    let line = match picked {
        Some(label) => fmt!(ui, "picked {label}"),
        None => ui.intern("nothing picked yet"),
    };
    Text::new(line)
        .style(&k.t.mono(k.t.ink_dim))
        .align(Align::BOTTOM)
        .margin(M.space.md)
        .show(ui);
}

impl Overlays {
    /// `overlay` alone, on what a new page holds.
    fn pick(&mut self, overlay: Overlay) {
        *self = Self {
            overlay,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness, Key, Shortcut};

    use crate::demos::control::overlays::Overlays;
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    /// The page at `preset`, settled.
    fn open(preset: &str) -> (Harness<Action>, Shell) {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Overlays, h.assets());
        set_preset::<Overlays>(&mut shell, preset);
        h.frame_app(&mut shell);
        h.session(&mut shell).settle().unwrap();
        (h, shell)
    }

    /// Whether the dialog is up, and what was picked.
    fn state(shell: &mut Shell) -> (bool, Option<&'static str>) {
        demo::<Overlays, _>(shell, |overlays| (overlays.asking, overlays.picked))
    }

    #[test]
    fn a_right_click_opens_the_context_menu() {
        let (mut h, mut shell) = open("Context menu");
        h.right_click("Right-click");
        h.session(&mut shell).settle().unwrap();
        h.click(format!("Cut {}", Shortcut::ctrl('X')).as_str());
        h.session(&mut shell).settle().unwrap();
        assert_eq!(state(&mut shell), (false, Some("Cut")));
    }

    #[test]
    fn an_answer_and_escape_close_the_dialog() {
        for answer in [Some("Cancel"), None] {
            let (mut h, mut shell) = open("Modal");
            h.click("Delete the night…");
            h.session(&mut shell).settle().unwrap();
            assert_eq!(state(&mut shell), (true, None));
            match answer {
                Some(label) => {
                    h.click(label);
                }
                None => {
                    h.key(Key::Escape);
                }
            }
            h.session(&mut shell).settle().unwrap();
            assert_eq!(state(&mut shell), (false, answer));
        }
    }
}
