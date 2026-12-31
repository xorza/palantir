//! Dock: panes of tabs that a person splits, joins and resizes.

use palantir::widget::Recorder;
use palantir::{
    Block, Button, Chrome, ColorPicker, Configure, DockDrop, DockOperation, DockState, DockTabMenu,
    DockTabs, DockView, InternedStr, MenuItem, Panel, RgbaF32, Size, SizeSpec, SplitHalf,
    SplitSide, SplitSize, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, note};
use crate::style::VIOLET;

const SOURCE: Source = Source {
    file: "pages/dock.rs",
    text: include_str!("dock.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    dock: DockState<Tab>,
    /// What the canvas shows, and the colors pane picks.
    color: RgbaF32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Tab {
    Canvas,
    Colors,
    History,
    Console,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    /// What the view asks: to move a tab, to split a pane, to resize one.
    Operate(DockOperation<Tab>),
    Color(RgbaF32),
    Reset,
}

impl Tab {
    /// All but the canvas, which never closes.
    const CLOSABLE: [Self; 3] = [Self::Colors, Self::History, Self::Console];

    const fn name(self) -> &'static str {
        match self {
            Self::Canvas => "Canvas",
            Self::Colors => "Colors",
            Self::History => "History",
            Self::Console => "Console",
        }
    }
}

impl Default for State {
    fn default() -> Self {
        let mut dock = DockState::new(Tab::Canvas);
        let first = dock.primary().id();
        for tab in Tab::CLOSABLE {
            dock.apply(DockOperation::OpenTab { tab });
        }
        // The console keeps its height as the window grows.
        let size = SplitSize::Fixed {
            half: SplitHalf::Second,
            px: 150.0,
        };
        for (tab, side, size) in [
            (Tab::Console, SplitSide::Bottom, size),
            (Tab::Colors, SplitSide::Right, SplitSize::HALF),
        ] {
            let to = DockDrop::Split {
                group: first,
                side,
                size,
            };
            dock.apply(DockOperation::MoveTab { tab, to });
        }
        dock.apply(DockOperation::ActivateTab { tab: Tab::Canvas });
        Self {
            dock,
            color: VIOLET,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Operate(operation) => self.dock.apply(operation),
            Edit::Color(color) => self.color = color,
            Edit::Reset => *self = Self::default(),
        }
    }
}

const DOCK: Demo = Demo::new("Panes of an editor", SOURCE, "fn dock")
    .about("Drag a tab to the edge of a pane to split it, or into another strip. Drag the line between two panes.")
    .whole(560.0);
const PANES: Demo = Demo::new("What the panes hold", SOURCE, "impl DockTabs for Panes")
    .about("The view asks the app for the name and the body of each tab, and for the menu a right-click on it opens.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.dock;
    DOCK.show(ui, app, |ui| dock(ui, state));
    PANES.show(ui, app, |ui| {
        note(
            ui,
            "A closed tab comes back into the pane that was used last.",
        );
        Panel::hstack().gap(12.0).show(ui, |ui| {
            for tab in Tab::CLOSABLE {
                Button::new()
                    .id_salt(tab)
                    .label(tab.name())
                    .disabled(state.dock.find_tab(tab).is_some())
                    .show(ui)
                    .on_click(ui, move |_| operate(DockOperation::OpenTab { tab }));
            }
            Button::new()
                .label("Lay them out again")
                .show(ui)
                .on_click(ui, |_| Action::Dock(Edit::Reset));
        });
    });
}

const fn operate(operation: DockOperation<Tab>) -> Action {
    Action::Dock(Edit::Operate(operation))
}

fn dock(ui: &mut Ui, state: &State) {
    let mut panes = Panes { color: state.color };
    DockView::new(&state.dock)
        .min_pane(120.0)
        .show(ui, &mut panes)
        .on_event(ui, operate);
}

#[derive(Debug)]
struct Panes {
    color: RgbaF32,
}

impl DockTabs for Panes {
    type Tab = Tab;
    type Action = Action;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(tab.name())
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, size: Option<Size>) {
        let color = self.color;
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(12.0)
            .show(ui, |ui| match tab {
                Tab::Canvas => {
                    Block::new()
                        .size(SizeSpec::FILL)
                        .chrome(Chrome::rounded(color, 9.0))
                        .show(ui);
                }
                Tab::Colors => {
                    ColorPicker::new(color)
                        .show(ui)
                        .on_change(ui, |color| Action::Dock(Edit::Color(color)));
                }
                Tab::History => note(ui, "Pick a color in the other pane: the canvas shows it."),
                Tab::Console => {
                    let size = size.unwrap_or_default();
                    let line = fmt!(ui, "This pane is {:.0} × {:.0} px", size.w, size.h);
                    palantir::Text::new(line).show(ui);
                }
            });
    }

    fn has_tab_menu(&mut self, _tab: Tab) -> bool {
        true
    }

    fn tab_menu(&mut self, ui: &mut Ui, menu: DockTabMenu<Tab>) {
        for (name, side) in [
            ("Split right", SplitSide::Right),
            ("Split down", SplitSide::Bottom),
        ] {
            let to = DockDrop::Split {
                group: menu.group,
                side,
                size: SplitSize::HALF,
            };
            let operation = DockOperation::MoveTab { tab: menu.tab, to };
            MenuItem::new(name)
                .id_salt(name)
                .show(ui)
                .on_click(ui, move |_| operate(operation));
        }
    }
}
