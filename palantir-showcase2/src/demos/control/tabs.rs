//! Tabs: a notebook's pages in a view of their own, or as a strip over the app's content.

use crate::action::Ui;
use palantir::{
    Align, Block, Button, Chrome, Configure, Corners, Key, Panel, Shortcut, ShortcutMods, SizeSpec,
    Sizing, TabChip, TabItem, TabKey, TabMove, TabOverflow, TabStrip, TabbedView, Text,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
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
    /// The strip's chips, made anew each frame, as a frame's labels last as long as it.
    chips: Vec<TabItem>,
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
            chips: Vec::with_capacity(PAGES.len()),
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
                api!(TabMove::apply::<u8>),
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

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.choice("part", &mut self.part, &PARTS);
        let width = Number {
            range: 160.0..=800.0,
            step: 8.0,
            unit: " px",
        };
        inspector.number("width", &mut self.width, width);
        inspector.flag("closable", &mut self.closable);
        inspector.flag("draggable", &mut self.draggable);
        inspector.choice("overflow", &mut self.overflow, &OVERFLOWS);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        let mut edit = Edit::default();
        let size = (Sizing::fixed(self.width), Sizing::fixed(220.0));
        let notebook = Panel::vstack().size(size).padding(12.0).chrome(k.t.card());
        notebook.show(ui, |ui| match self.part {
            Part::View => {
                let view = TabbedView::new(&mut self.shown, &self.pages)
                    .closable(self.closable)
                    .draggable(self.draggable)
                    .overflow(self.overflow)
                    .show(ui, |ui, page| leaf(ui, k, self.pages[page]));
                edit = Edit {
                    closed: view.closed,
                    moved: view.reordered,
                };
            }
            Part::Strip => {
                self.chips.clear();
                for page in &self.pages {
                    self.chips.push(TabItem {
                        closable: self.closable,
                        draggable: self.draggable,
                        ..TabItem::new(TabKey::of(page), ui.intern(*page))
                    });
                }
                let strip = TabStrip::new(&self.chips)
                    .selected_idx(self.shown)
                    .overflow(self.overflow)
                    .show(ui, chip);
                if let Some(page) = strip.activated {
                    self.shown = page;
                }
                edit = Edit {
                    closed: strip.closed,
                    moved: strip.reordered,
                };
                leaf(ui, k, self.pages[self.shown]);
            }
        });
        self.apply(edit);
        self.add_button(ui);
    }
}

/// What the tabs ask of the list they show.
#[derive(Clone, Copy, Debug, Default)]
struct Edit {
    closed: Option<usize>,
    moved: Option<TabMove>,
}

impl Tabs {
    /// The page shown stays shown; closing it shows the one that took its place, or the one before
    /// at the end. The last page stays.
    fn apply(&mut self, edit: Edit) {
        if let Some(closed) = edit.closed
            && self.pages.len() > 1
        {
            self.pages.remove(closed);
            if closed < self.shown || self.shown == self.pages.len() {
                self.shown -= 1;
            }
        }
        if let Some(moved) = edit.moved {
            let shown = self.pages[self.shown];
            moved.apply(&mut self.pages);
            let at = self.pages.iter().position(|&page| page == shown);
            self.shown = at.expect("a move keeps every page");
        }
    }

    fn add_button(&mut self, ui: &mut Ui) {
        let next = PAGES.into_iter().find(|page| !self.pages.contains(page));
        let add = Button::new()
            .label("+ Page")
            .disabled(next.is_none())
            .align(Align::BOTTOM_RIGHT)
            .margin(M.space.md);
        if add.show(ui).clicked()
            && let Some(page) = next
        {
            self.pages.push(page);
            self.shown = self.pages.len() - 1;
        }
    }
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
    use palantir::TabMove;

    use crate::demos::control::tabs::{Edit, Tabs};

    /// A move addresses the list before it: "Plan" from 0 to 2 passes "Targets" and lands at 1.
    /// The page shown stays shown through a move or a close beside it; closing it shows the page
    /// that took its place, or the one before at the end.
    #[test]
    fn an_edit_keeps_the_page_shown() {
        let (close, no_close) = (Some, None);
        for (shown, closed, moved, pages, after) in [
            (
                0,
                no_close,
                Some(TabMove { from: 0, to: 2 }),
                &["Targets", "Plan", "Log"][..],
                1,
            ),
            (
                1,
                no_close,
                Some(TabMove { from: 2, to: 0 }),
                &["Log", "Plan", "Targets"],
                2,
            ),
            (1, close(0), None, &["Targets", "Log"], 0),
            (1, close(2), None, &["Plan", "Targets"], 1),
            (1, close(1), None, &["Plan", "Log"], 1),
            (2, close(2), None, &["Plan", "Targets"], 1),
        ] {
            let mut tabs = Tabs {
                shown,
                ..Tabs::default()
            };
            tabs.apply(Edit { closed, moved });
            assert_eq!(tabs.pages, pages, "{shown} shown, {closed:?} {moved:?}");
            assert_eq!(tabs.shown, after, "{shown} shown, {closed:?} {moved:?}");
        }
        let mut one = Tabs {
            pages: vec!["Plan"],
            ..Tabs::default()
        };
        one.apply(Edit {
            closed: Some(0),
            moved: None,
        });
        assert_eq!(one.pages, ["Plan"], "the last page stays");
    }
}
