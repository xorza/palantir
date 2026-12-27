//! Side-layer widgets: popups (above the main tree, escaping clip), a modal dialog, tooltips
//! (delay with warmup), context menus (secondary-click) and a menu bar.

use std::time::Duration;

use palantir::widget::Recorder;
use palantir::{
    Align, Anchor, AnchorAlign, Block, Button, Checkbox, Configure, Justify, Key, Menu, MenuBar,
    MenuItem, MenuSeparator, MenuTheme, Modal, OverlayClose, Panel, Popup, Response, Sense,
    Shortcut, SizeSpec, Sizing, Slider, Spacing, Text, Theme, Tooltip, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::appearance::Appearance;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::dialog::Dialog;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Below,
    Above,
    LeftOf,
    RightOf,
}

#[derive(Debug)]
struct State {
    choice: Option<&'static str>,
    side: Side,
    align: AnchorAlign,
    anchored: bool,
    asking: bool,
    answer: Option<&'static str>,
    tip_delay_ms: f64,
    tip_width: f32,
    action: Option<&'static str>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            choice: None,
            side: Side::Below,
            align: AnchorAlign::Start,
            anchored: true,
            asking: false,
            answer: None,
            tip_delay_ms: 500.0,
            tip_width: 280.0,
            action: None,
        }
    }
}

/// What the page keeps, ahead of its records.
pub(crate) fn prepare(app: &mut AppState) {
    app.pages.open::<State>();
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    let s = app.pages.get::<State>();
    dropped_menu_section(ui, k, s);
    material_section(ui, k);
    anchor_section(ui, k, s);
    modal_section(ui, k, s, &app.appearance);
    tooltip_section(ui, k, s);
    context_menu_section(ui, k, s);
    menu_bar_section(ui, k, s);
}

fn material_section(ui: &mut Ui, k: Kit) {
    Section::new("Frosted glass")
        .apis(&[api!(Theme::dress_floats)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Menus, combo lists, popups, the picker, tooltips and the modal float on frosted \
                 glass, its blur held so their text keeps 4.5:1 over any page. Reduce \
                 transparency, as the system's setting or Less on the rail's Transparency row \
                 asks, and nothing is captured or blurred: each float draws as its plain panel, \
                 as translucent as it can be and still hold its text at 4.5:1 over any page; \
                 every page follows.",
            );
        });
}

fn dropped_menu_section(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Dropped menu")
        .apis(&[api!(Menu::below as fn(&'static Response) -> Menu<'static>)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A menu dropped below its trigger on the Popup layer, above and outside the \
                 main tree. A second click, an outside press or Escape closes it.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    let trigger = Button::new().label("Edit ▾").show(ui);
                    Menu::below(&trigger).show(ui, |ui| {
                        for label in ["Copy", "Paste", "Delete"] {
                            MenuItem::new(label)
                                .id_salt(label)
                                .show(ui)
                                .on_click(ui, move |_| {
                                    Action::set(|s: &mut State| &mut s.choice, Some(label))
                                });
                        }
                    });
                    scaffold::readout(ui, k, "picked", s.choice.unwrap_or("—"));
                });
            });
        });
}

fn anchor_section(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Anchors")
        .apis(&[
            api!(Anchor::below),
            api!(Anchor::with_align),
            api!(Popup::anchor_widget),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Where a popup sits against a rect: the side, and how it lines up along that \
                 side. This one lets outside clicks pass through, so it stays open while you \
                 change the controls.",
            );
            scaffold::radio_row(ui, &s.side, |ui, options| {
                for (value, label) in [
                    (Side::Below, "below"),
                    (Side::Above, "above"),
                    (Side::LeftOf, "left_of"),
                    (Side::RightOf, "right_of"),
                ] {
                    options.option(value).label(label).show(ui);
                }
            })
            .on_change(ui, |side| Action::set(|s: &mut State| &mut s.side, side));
            scaffold::row(ui, |ui| {
                scaffold::radio_row(ui, &s.align, |ui, options| {
                    for (value, label) in [
                        (AnchorAlign::Start, "Start"),
                        (AnchorAlign::Center, "Center"),
                        (AnchorAlign::End, "End"),
                    ] {
                        options.option(value).label(label).show(ui);
                    }
                })
                .on_change(ui, |align| Action::set(|s: &mut State| &mut s.align, align));
                Checkbox::new(s.anchored)
                    .label("show")
                    .show(ui)
                    .on_change(ui, |v| Action::set(|s: &mut State| &mut s.anchored, v));
            });
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(150.0)))
                .padding(M.space.sm)
                .justify(Justify::Center)
                .child_align(Align::CENTER)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    let target = Block::new()
                        .size((Sizing::fixed(140.0), Sizing::fixed(48.0)))
                        .chrome(scaffold::swatch_chrome(k.swatch.teal))
                        .show(ui);
                    if s.anchored {
                        // The target has no rect in the frame that first shows it, which then
                        // records again, as `anchor_widget` asks.
                        let rect = target.rect.unwrap_or_default();
                        let anchor = match s.side {
                            Side::Below => Anchor::below(rect),
                            Side::Above => Anchor::above(rect),
                            Side::LeftOf => Anchor::left_of(rect),
                            Side::RightOf => Anchor::right_of(rect),
                        };
                        Popup::new()
                            .anchor(anchor.with_align(s.align).with_gap(6.0))
                            .anchor_widget(target.id)
                            .click_outside(None)
                            .padding((10.0, 6.0))
                            .show(ui, |ui| {
                                Text::new("popup").style(&k.t.caption()).show(ui);
                            });
                    }
                });
        });
}

fn modal_section(ui: &mut Ui, k: Kit, s: &State, look: &Appearance) {
    Section::new("Modal")
        .apis(&[
            api!(Modal::new),
            api!(type OverlayClose),
            api!(Response::closes_overlay as fn(Response, &'static mut Recorder) -> Response),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A modal dims the window and takes every pointer. Escape or a click on the \
                 barrier closes it, and Tab stays inside it — see the focus & keyboard page \
                 for the focus side.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    Button::new()
                        .label("Delete all…")
                        .show(ui)
                        .on_click(ui, |_| Action::set(|s: &mut State| &mut s.asking, true));
                    scaffold::readout(ui, k, "last answer", s.answer.unwrap_or("—"));
                });
            });
        });
    if !s.asking {
        return;
    }
    let accent = look.accent_button(ui.color_scheme());
    Dialog {
        title: "Delete all the things?",
        body: "Every thing goes, and nothing brings it back.",
    }
    .show(ui, k, |ui| {
        for (label, style) in [("Cancel", None), ("Delete", Some(&accent))] {
            Button::new()
                .id_salt(label)
                .label(label)
                .style(style)
                .show(ui)
                .on_click(ui, move |_| {
                    Action::set(|s: &mut State| &mut s.answer, Some(label))
                })
                .closes_overlay(ui);
        }
    })
    .response
    .on_close(ui, |_| Action::set(|s: &mut State| &mut s.asking, false));
}

fn tooltip_section(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Tooltips")
        .apis(&[
            api!(Tooltip::on as fn(&'static Response, &'static str) -> Tooltip<'static>),
            api!(Tooltip::delay),
            api!(Tooltip::when_disabled),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Set the delay and the wrap width, then hover. A disabled widget shows no \
                 tooltip unless it opts in. Once one shows, the next within a second skips its \
                 delay — sweep along the lower row.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    let r = Button::new().label("hover me").show(ui);
                    Tooltip::on(
                        &r,
                        "The delay and the width to wrap at come from the sliders beside this \
                         button; a long body stacks into lines, and the bubble hugs the text.",
                    )
                    .delay(Duration::from_secs_f64(s.tip_delay_ms / 1000.0))
                    .max_size((s.tip_width, f32::INFINITY))
                    .show(ui);
                    Text::new("delay").style(&k.t.caption()).show(ui);
                    Slider::new(s.tip_delay_ms, 0.0..=1500.0)
                        .step(100.0)
                        .size((Sizing::fixed(120.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut State| &mut s.tip_delay_ms, v));
                    let delay = fmt!(ui, "{:.0} ms", s.tip_delay_ms);
                    Text::new(delay).style(&k.t.mono(k.t.ink)).show(ui);
                    Text::new("width").style(&k.t.caption()).show(ui);
                    Slider::new(s.tip_width, 120.0..=400.0)
                        .step(20.0)
                        .size((Sizing::fixed(120.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut State| &mut s.tip_width, v));
                    let width = fmt!(ui, "{:.0} px", s.tip_width);
                    Text::new(width).style(&k.t.mono(k.t.ink)).show(ui);
                });
                scaffold::row(ui, |ui| {
                    let r = Button::new().label("disabled").disabled(true).show(ui);
                    Tooltip::on(&r, "Never shown: a disabled trigger skips its tooltip.").show(ui);

                    let r = Button::new()
                        .label("disabled, explains")
                        .disabled(true)
                        .show(ui);
                    Tooltip::on(&r, "when_disabled(true) is for 'why is this off' hints.")
                        .when_disabled(true)
                        .show(ui);
                });
                scaffold::row(ui, |ui| {
                    for (label, tip) in [
                        ("one", "Hover, then move to the next item within a second."),
                        ("two", "This one showed at once — the warmup window."),
                        ("three", "Scanning a row stays quick."),
                        (
                            "four",
                            "Leave the row for a second and the next one waits again.",
                        ),
                        ("five", "Last one."),
                    ] {
                        let r = Button::new().id_salt(label).label(label).show(ui);
                        Tooltip::on(&r, tip).show(ui);
                    }
                });
            });
        });
}

fn context_menu_section(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Context menu")
        .apis(&[
            api!(Menu::context as fn(&'static Response) -> Menu<'static>),
            api!(MenuItem::shortcut),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Right-click the button or either surface. An item click, an outside click or \
                 Escape closes the menu, and ↑ ↓ walk its items. The right surface's menu \
                 has a looser theme.",
            );
            scaffold::row(ui, |ui| {
                let trigger = Button::new().label("right-click me").show(ui);
                DemoMenu {
                    trigger: &trigger,
                    style: None,
                }
                .show(ui);
                scaffold::readout(ui, k, "last action", s.action.unwrap_or("—"));
            });
            let roomy = roomy_menu_theme(ui);
            scaffold::tiles(ui, |ui| {
                for (label, roomy) in [("default theme", None), ("roomy theme", Some(&roomy))] {
                    let surface = Panel::zstack()
                        .id_salt(label)
                        .size((Sizing::fixed(260.0), Sizing::fixed(90.0)))
                        .child_align(Align::CENTER)
                        .sense(Sense::CLICK)
                        .chrome(scaffold::raised_chrome(k))
                        .show(ui, |ui| {
                            Text::new(label).style(&k.t.caption()).show(ui);
                        })
                        .response;
                    DemoMenu {
                        trigger: &surface,
                        style: roomy,
                    }
                    .show(ui);
                }
            });
        });
}

fn menu_bar_section(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Menu bar")
        .apis(&[api!(MenuBar::new)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Click a title to open its menu. While one is open, moving onto another title \
                 opens that one, and ← → move between the menus.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    MenuBar::new().show(ui, |bar| {
                        for (title, rows) in [
                            ("File", ["New", "Open…", "Save"]),
                            ("Edit", ["Undo", "Redo", "Copy"]),
                            ("View", ["Zoom In", "Zoom Out", "Fit"]),
                        ] {
                            bar.menu(title, |ui| {
                                for row in rows {
                                    menu_item(ui, MenuItem::new(row).id_salt(row), row);
                                }
                            });
                        }
                    });
                    scaffold::readout(ui, k, "last action", s.action.unwrap_or("—"));
                });
            });
        });
}

fn roomy_menu_theme(ui: &Ui) -> MenuTheme {
    let mut t = ui.theme().menu.clone();
    t.padding = Spacing::all(10.0);
    t.gap = 4.0;
    t.item.defaults.padding = Spacing::xy(12.0, 8.0);
    t.item.gap = 32.0;
    t.separator.thickness = 2.0;
    t.separator.margin = Spacing::xy(0.0, 8.0);
    t
}

#[derive(Debug)]
struct DemoMenu<'a> {
    trigger: &'a Response,
    /// Restyles through the theme bundle every menu widget reads; every `style` setter takes an
    /// `Option`, so "styled or default" is a threaded value, not a branch.
    style: Option<&'a MenuTheme>,
}

/// Records `row`, whose pick is `label`.
fn menu_item(ui: &mut Ui, row: MenuItem<'_>, label: &'static str) {
    row.show(ui).on_click(ui, move |_| {
        Action::set(|s: &mut State| &mut s.action, Some(label))
    });
}

impl DemoMenu<'_> {
    fn show(self, ui: &mut Ui) {
        let Self { trigger, style } = self;
        let mut menu = Menu::context(trigger).size(SizeSpec::HUG).style(style);
        if style.is_some() {
            menu = menu.min_size((260.0, 0.0)).max_size((320.0, 280.0));
        }
        menu.show(ui, |ui| {
            let item = style.map(|s| &s.item);
            let rule = style.map(|s| &s.separator);
            for (label, shortcut) in [
                ("Copy", Shortcut::ctrl('C')),
                ("Cut", Shortcut::ctrl('X')),
                ("Paste", Shortcut::ctrl('V')),
            ] {
                let row = MenuItem::new(label).id_salt(label);
                menu_item(ui, row.shortcut(shortcut).style(item), label);
            }
            MenuSeparator::new().style(rule).show(ui);
            MenuItem::new("Disabled")
                .disabled(true)
                .style(item)
                .show(ui);
            MenuSeparator::new().style(rule).show(ui);
            let row = MenuItem::new("Delete").shortcut(Shortcut::key(Key::Backspace));
            menu_item(ui, row.style(item), "Delete");
        });
    }
}
