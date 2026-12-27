//! Dock: an editor's panes, which split, join, resize and close.

use palantir::widget::Recorder;
use palantir::{
    Align, AllowedSplits, Block, Button, Chrome, ColorPicker, Configure, Corners, DockDrop,
    DockOperation, DockState, DockTabMenu, DockTabs, DockView, InternedStr, MenuItem, Panel,
    RgbaF32, Size, SizeSpec, SplitHalf, SplitSide, SplitSize, TabChip, TabOverflow, Text, TextWrap,
    fmt,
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

const SPLITS: [Choice<AllowedSplits>; 4] = [
    choice!("All", AllowedSplits::ALL),
    choice!("Side by side", AllowedSplits::ROW),
    choice!("Stacked", AllowedSplits::COL),
    choice!("None", AllowedSplits::NONE),
];
const OVERFLOWS: [Choice<TabOverflow>; 2] = [
    choice!("Scroll", TabOverflow::Scroll),
    choice!("Scroll and list", TabOverflow::Menu),
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Tab {
    Canvas,
    Color,
    Notes,
    Log,
}

impl Tab {
    /// Those that close and open again; the canvas stays.
    const OPENABLE: [Self; 3] = [Self::Color, Self::Notes, Self::Log];

    const fn label(self) -> &'static str {
        match self {
            Self::Canvas => "Canvas",
            Self::Color => "Color",
            Self::Notes => "Notes",
            Self::Log => "Log",
        }
    }
}

#[derive(Debug)]
pub(crate) struct DockDemo {
    min_pane: f32,
    splits: AllowedSplits,
    overflow: TabOverflow,
    menus: bool,
    dock: DockState<Tab>,
    last: Option<DockOperation<Tab>>,
    paint: RgbaF32,
}

impl Default for DockDemo {
    fn default() -> Self {
        // The log keeps its height as the window grows, as an editor's panel does.
        let log = SplitSize::Fixed {
            half: SplitHalf::Second,
            px: 110.0,
        };
        Self {
            min_pane: 80.0,
            splits: AllowedSplits::ALL,
            overflow: TabOverflow::Scroll,
            menus: true,
            dock: arranged(&[
                (Tab::Color, SplitSide::Right, SplitSize::Ratio(0.6)),
                (Tab::Log, SplitSide::Bottom, log),
            ]),
            last: None,
            paint: RgbaF32::hex(0x3b82f6),
        }
    }
}

/// All four tabs in one pane, then each of `split` moved out of it to a side of its own.
fn arranged(split: &[(Tab, SplitSide, SplitSize)]) -> DockState<Tab> {
    let mut dock = DockState::new(Tab::Canvas);
    let group = dock.primary().id();
    for tab in Tab::OPENABLE {
        dock.apply(DockOperation::OpenTab { tab });
    }
    for &(tab, side, size) in split {
        let to = DockDrop::Split { group, side, size };
        dock.apply(DockOperation::MoveTab { tab, to });
    }
    dock.apply(DockOperation::ActivateTab { tab: Tab::Canvas });
    dock
}

impl Demo for DockDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Develop],
            apis: &[
                api!(DockState::<Tab>::new),
                api!(DockState::<Tab>::apply),
                api!(type DockView),
                api!(DockView::<Tab>::allowed_splits),
                api!(DockView::<Tab>::min_pane),
                api!(type DockOperation),
                api!(type DockTabs),
            ],
        }),
        label: "Dock",
        blurb: "Tabbed panes a person arranges; the app keeps the arrangement and may save it.",
        gestures: &[
            Gesture::Act("drag a tab"),
            Gesture::Act("drag a divider"),
            Gesture::Act("right-click"),
        ],
        source: source!("src/demos/control/dock.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Editor",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "One pane",
            set: |d| {
                *d = Self {
                    dock: arranged(&[]),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Side by side only",
            set: |d| {
                *d = Self {
                    splits: AllowedSplits::ROW,
                    dock: arranged(&[(Tab::Notes, SplitSide::Left, SplitSize::Ratio(0.3))]),
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let min_pane = Number {
            range: 40.0..=240.0,
            step: 10.0,
            unit: " px",
        };
        inspector.number(field!(min_pane), min_pane);
        inspector.choice(field!(splits), &SPLITS);
        inspector.choice(field!(overflow), &OVERFLOWS);
        inspector.flag(field!(menus));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let mut panes = Panes {
            k,
            menus: self.menus,
            paint: self.paint,
            last: self.last,
        };
        DockView::new(&self.dock)
            .min_pane(self.min_pane)
            .allowed_splits(self.splits)
            .overflow(self.overflow)
            .show(ui, &mut panes)
            .on_operation(ui, operate);
        self.reopen_buttons(ui);
    }
}

fn operate(operation: DockOperation<Tab>) -> Action {
    change(move |demo: &mut DockDemo| demo.operate(operation))
}

impl DockDemo {
    fn operate(&mut self, operation: DockOperation<Tab>) {
        self.last = Some(operation);
        self.dock.apply(operation);
    }

    /// A button for each closed tab, which opens it in the pane in focus.
    fn reopen_buttons(&self, ui: &mut Ui) {
        Panel::hstack()
            .align(Align::BOTTOM_RIGHT)
            .margin(M.space.md)
            .gap(M.space.sm)
            .show(ui, |ui| {
                for tab in Tab::OPENABLE {
                    if self.dock.find_tab(tab).is_some() {
                        continue;
                    }
                    let label = fmt!(ui, "+ {}", tab.label());
                    Button::new()
                        .id_salt(tab)
                        .label(label)
                        .show(ui)
                        .on_click(ui, move |_| {
                            change(move |demo: &mut Self| {
                                demo.dock.apply(DockOperation::OpenTab { tab });
                            })
                        });
                }
            });
    }
}

/// What the panes show.
#[derive(Debug)]
struct Panes {
    k: Kit,
    menus: bool,
    paint: RgbaF32,
    last: Option<DockOperation<Tab>>,
}

impl DockTabs for Panes {
    type Tab = Tab;

    type Action = Action;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(tab.label())
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, _size: Option<Size>) {
        let k = self.k;
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(M.space.md)
            .gap(M.space.sm)
            .chrome(k.t.card())
            .show(ui, |ui| match tab {
                Tab::Canvas => {
                    let paint = Chrome::rounded(self.paint, Corners::all(M.radius.card));
                    Block::new().size(SizeSpec::FILL).chrome(paint).show(ui);
                }
                Tab::Color => {
                    ColorPicker::new(self.paint)
                        .show(ui)
                        .on_change(ui, |paint| {
                            change(move |demo: &mut DockDemo| demo.paint = paint)
                        });
                }
                Tab::Notes => {
                    Text::new("Drag this tab to another pane's edge to split it.")
                        .style(&k.t.body())
                        .size(SizeSpec::FILL_W)
                        .text_wrap(TextWrap::Wrap)
                        .show(ui);
                }
                Tab::Log => {
                    let line = described(ui, self.last);
                    Text::new(line).style(&k.t.mono(k.t.ink)).show(ui);
                }
            });
    }

    fn closable(&mut self, tab: Tab) -> bool {
        tab != Tab::Canvas
    }

    fn chip(&mut self, ui: &mut Ui, tab: Tab, chip: &TabChip) {
        chip.show_label(ui);
        if tab == Tab::Color {
            Block::new()
                .id(chip.id.with("dot"))
                .size(8.0)
                .chrome(Chrome::rounded(self.paint, Corners::all(4.0)))
                .show(ui);
        }
    }

    fn has_tab_menu(&mut self, _tab: Tab) -> bool {
        self.menus
    }

    fn tab_menu(&mut self, ui: &mut Ui, menu: DockTabMenu<Tab>) {
        for (label, side) in [
            ("Split right", SplitSide::Right),
            ("Split down", SplitSide::Bottom),
        ] {
            let to = DockDrop::Split {
                group: menu.group,
                side,
                size: SplitSize::HALF,
            };
            let split = DockOperation::MoveTab { tab: menu.tab, to };
            MenuItem::new(label)
                .id_salt(label)
                .show(ui)
                .on_click(ui, move |_| operate(split));
        }
    }
}

fn described(ui: &mut Ui, operation: Option<DockOperation<Tab>>) -> InternedStr {
    match operation {
        None => ui.intern("no change yet"),
        Some(DockOperation::ActivateTab { tab }) => fmt!(ui, "{} shown", tab.label()),
        Some(DockOperation::OpenTab { tab }) => fmt!(ui, "{} opened", tab.label()),
        Some(DockOperation::CloseTab { tab }) => fmt!(ui, "{} closed", tab.label()),
        Some(DockOperation::MoveTab { tab, .. }) => fmt!(ui, "{} moved", tab.label()),
        Some(DockOperation::SetSize { size, .. }) => match size {
            SplitSize::Ratio(ratio) => fmt!(ui, "a split at {ratio:.2}"),
            SplitSize::Fixed { px, .. } => fmt!(ui, "a pane at {px:.0} px"),
        },
        Some(_) => ui.intern("another pane in focus"),
    }
}
