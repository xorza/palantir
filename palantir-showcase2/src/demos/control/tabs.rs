//! Tabs: a notebook's pages in a view of their own, or as a strip over the app's content.

use palantir::Recording;
use palantir::{
    Align, Block, Button, Chrome, Configure, Corners, Key, Panel, Shortcut, ShortcutMods, SizeSpec,
    Sizing, TabChip, TabItem, TabKey, TabOperation, TabOverflow, TabStrip, TabbedView, Text,
    WidgetId,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::change;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    View,
    Strip,
}
const PARTS: [Choice<Part>; 2] = [
    choice!("View", Part::View),
    choice!("Strip alone", Part::Strip),
];
const OVERFLOWS: [Choice<TabOverflow>; 2] = [
    choice!("Scroll", TabOverflow::Scroll),
    choice!("Scroll and list", TabOverflow::Menu),
];

/// The pages a notebook may hold, in the order "+" opens them.
const PAGES: [&str; 8] = [
    "Plan", "Targets", "Log", "Weather", "Sketches", "Gear", "Budget", "Index",
];

#[derive(Debug)]
pub(crate) struct Tabs {
    part: Part,
    width: f32,
    closable: bool,
    draggable: bool,
    overflow: TabOverflow,
    /// The open pages, in their order, which a close, a drag and "+" change.
    pages: Vec<&'static str>,
    shown: usize,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            part: Part::View,
            width: 400.0,
            closable: true,
            draggable: true,
            overflow: TabOverflow::Scroll,
            pages: PAGES[..3].to_vec(),
            shown: 0,
        }
    }
}

impl Demo for Tabs {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Develop],
            apis: &[
                api!(type TabbedView),
                api!(TabStrip::new),
                api!(TabStrip::selected_idx as fn(TabStrip<'static>, usize) -> TabStrip<'static>),
                api!(TabChip::show_label),
                api!(TabOperation::apply::<u8>),
                api!(TabOverflow::Menu),
            ],
        }),
        label: "Tabs",
        blurb: "They close, reorder by drag and scroll where they do not fit; the app keeps the list.",
        gestures: &[
            Gesture::Act("drag"),
            Gesture::Act("←→"),
            Gesture::Chord(Shortcut::new(ShortcutMods::CTRL, Key::Tab)),
        ],
        source: source!("src/demos/control/tabs.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "View",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Strip alone",
            set: |d| {
                *d = Self {
                    part: Part::Strip,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "More than fit",
            set: |d| {
                *d = Self {
                    width: 320.0,
                    overflow: TabOverflow::Menu,
                    pages: PAGES.to_vec(),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Fixed",
            set: |d| {
                *d = Self {
                    closable: false,
                    draggable: false,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(part), &PARTS);
        let width = Number {
            range: 160.0..=800.0,
            step: 8.0,
            unit: " px",
        };
        inspector.number(field!(width), width);
        inspector.flag(field!(closable));
        inspector.flag(field!(draggable));
        inspector.choice(field!(overflow), &OVERFLOWS);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let size = (Sizing::fixed(self.width), Sizing::fixed(220.0));
        let notebook = Panel::vstack().size(size).padding(12.0).chrome(k.t.card());
        notebook.show(ui, |ui| {
            let tabs = match self.part {
                Part::View => {
                    TabbedView::new(self.shown, &self.pages, |name| name)
                        .closable(self.closable)
                        .draggable(self.draggable)
                        .overflow(self.overflow)
                        .show(ui, |ui, page| leaf(ui, k, self.pages[page]))
                        .response
                }
                Part::Strip => {
                    // Kept in the window, so a record allocates none.
                    let strip = ui.with_state(chips_id(), |ui, chips: &mut Vec<TabItem>| {
                        chips.clear();
                        chips.extend(self.pages.iter().map(|page| TabItem {
                            closable: self.closable,
                            draggable: self.draggable,
                            ..TabItem::new(TabKey::of(page), ui.intern(*page))
                        }));
                        TabStrip::new(chips)
                            .selected_idx(self.shown)
                            .overflow(self.overflow)
                            .show(ui, chip)
                    });
                    leaf(ui, k, self.pages[self.shown]);
                    strip
                }
            };
            tabs.on_event(ui, operate);
        });
        self.add_button(ui);
    }
}

fn operate(operation: TabOperation) -> Action {
    change(move |demo: &mut Tabs| demo.operate(operation))
}

impl Tabs {
    /// Do as the tabs ask with the pages, of which the last stays.
    fn operate(&mut self, operation: TabOperation) {
        if matches!(operation, TabOperation::Close(_)) && self.pages.len() == 1 {
            return;
        }
        operation.apply(&mut self.shown, &mut self.pages);
    }

    fn add_button(&self, ui: &mut Ui) {
        let next = PAGES.into_iter().find(|page| !self.pages.contains(page));
        let add = Button::new()
            .label("+ Page")
            .disabled(next.is_none())
            .align(Align::BOTTOM_RIGHT)
            .margin(M.space.md);
        let add = add.show(ui);
        if let Some(page) = next {
            add.on_click(ui, move |_| {
                change(move |demo: &mut Self| {
                    demo.pages.push(page);
                    demo.shown = demo.pages.len() - 1;
                })
            });
        }
    }
}

fn chips_id() -> WidgetId {
    WidgetId::from_hash("showcase::tabs::chips")
}

/// The chip's own frame and close button, with a dot after the label of the page being written.
fn chip(ui: &mut Ui, chip: &TabChip) {
    chip.show_label(ui);
    if chip.key == TabKey::of("Log") {
        Block::new()
            .id(chip.id.with("dot"))
            .size(6.0)
            .chrome(Chrome::rounded(chip.text.color, Corners::all(3.0)))
            .show(ui);
    }
}

fn leaf(ui: &mut Ui, k: Kit, page: &'static str) {
    Panel::vstack()
        .size(SizeSpec::FILL)
        .padding(M.space.lg)
        .gap(M.space.sm)
        .show(ui, |ui| {
            Text::new(page).style(&k.t.title()).show(ui);
            Text::new("Drag its tab to move the page.")
                .style(&k.t.dim())
                .show(ui);
        });
}

#[cfg(test)]
mod tests {
    use palantir::{TabMove, TabOperation};

    use crate::demos::control::tabs::Tabs;

    #[test]
    fn the_last_page_stays() {
        let mut tabs = Tabs::default();
        tabs.operate(TabOperation::Move(TabMove { from: 0, to: 2 }));
        assert_eq!(tabs.pages, ["Targets", "Plan", "Log"]);
        assert_eq!(tabs.shown, 1);
        for _ in 0..3 {
            tabs.operate(TabOperation::Close(0));
        }
        assert_eq!(tabs.pages, ["Log"]);
        assert_eq!(tabs.shown, 0);
    }
}
