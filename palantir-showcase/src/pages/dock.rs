//! A live dock: drag a chip to another pane's edge to split, into its strip to join, onto a
//! divider to resize.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::kit::Kit;
use crate::scaffold::tokens::M;
use palantir::widget::Recorder;
use palantir::{
    Block, Button, Chrome, ColorPicker, Configure, Corners, DockDrop, DockOperation, DockState,
    DockTabMenu, DockTabs, DockView, InternedStr, MenuItem, Panel, RgbaF32, Size, SizeSpec, Sizing,
    SplitHalf, SplitSide, SplitSize, TabChip, Text, WidgetId, fmt,
};
use std::mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Canvas,
    Layers,
    History,
    Console,
}

const OPENABLE: [Tab; 3] = [Tab::Layers, Tab::History, Tab::Console];

impl Tab {
    const fn label(self) -> &'static str {
        match self {
            Self::Canvas => "canvas",
            Self::Layers => "layers",
            Self::History => "history",
            Self::Console => "console",
        }
    }

    const fn blurb(self) -> &'static str {
        match self {
            Self::Canvas => "The pinned tab, showing the color Layers picks. It refuses to close.",
            Self::Layers => {
                "Pick the canvas color here; drag this chip onto a pane's edge to split."
            }
            Self::History => "The last operation a gesture asked of the arrangement.",
            Self::Console => "Right-click a chip for the split menu.",
        }
    }
}

#[derive(Debug)]
struct State {
    dock: DockState<Tab>,
    /// The frame's operation sink, reused so the page allocates once.
    operations: Vec<DockOperation<Tab>>,
    /// The last operation a gesture asked of the arrangement, for the log.
    last: Option<DockOperation<Tab>>,
    /// The canvas's color, which the layers pane picks.
    color: RgbaF32,
}

impl State {
    fn operate(&mut self, operation: DockOperation<Tab>) {
        self.last = Some(operation);
        self.dock.apply(operation);
    }

    fn apply_operations(&mut self) {
        for operation in mem::take(&mut self.operations) {
            self.operate(operation);
        }
    }
}

impl Default for State {
    fn default() -> Self {
        let mut dock = DockState::new(Tab::Canvas);
        let primary = dock.primary().id();
        for tab in OPENABLE {
            dock.apply(DockOperation::OpenTab { tab });
        }
        // The console keeps its height as the window grows, as an editor's panel does.
        dock.apply(DockOperation::MoveTab {
            tab: Tab::Console,
            to: DockDrop::Split {
                group: primary,
                side: SplitSide::Bottom,
                size: SplitSize::Fixed {
                    half: SplitHalf::Second,
                    px: 180.0,
                },
            },
        });
        dock.apply(DockOperation::ActivateTab { tab: Tab::Canvas });
        Self {
            dock,
            operations: Vec::new(),
            last: None,
            color: RgbaF32::hex(0x3b82f6),
        }
    }
}

/// What the panes show: the canvas's color, which the layers pane picks, and the last operation.
#[derive(Debug)]
struct Panes {
    k: Kit,
    color: RgbaF32,
    last: Option<DockOperation<Tab>>,
}

impl DockTabs for Panes {
    type Tab = Tab;

    type Action = Action;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(tab.label())
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, size: Option<Size>) {
        let k = self.k;
        Panel::vstack()
            .size(SizeSpec::FILL)
            .padding(M.space.md)
            .gap(M.space.sm)
            .chrome(k.t.card())
            .show(ui, |ui| {
                Text::new(tab.label()).style(&k.t.body()).show(ui);
                Text::new(tab.blurb()).style(&k.t.caption()).show(ui);
                match tab {
                    Tab::Canvas => {
                        Block::new()
                            .size(SizeSpec::FILL)
                            .chrome(Chrome::rounded(self.color, Corners::all(M.radius.card)))
                            .show(ui);
                    }
                    Tab::Layers => {
                        ColorPicker::new(self.color)
                            .show(ui)
                            .on_change(ui, |v| Action::set(|s: &mut State| &mut s.color, v));
                    }
                    Tab::History => {
                        let last = describe(ui, self.last);
                        Text::new(last).style(&k.t.mono(k.t.ink)).show(ui);
                    }
                    Tab::Console => {}
                }
                let measured = match size {
                    Some(s) => fmt!(ui, "content area {:.0} x {:.0}", s.w, s.h),
                    None => ui.intern("content area not laid out yet"),
                };
                Text::new(measured).style(&k.t.caption()).show(ui);
            });
    }

    fn chip(&mut self, ui: &mut Ui, tab: Tab, chip: &TabChip) {
        chip.show_label(ui);
        if tab == Tab::Canvas {
            Block::new()
                .id(chip.id.with("dot"))
                .size((Sizing::fixed(6.0), Sizing::fixed(6.0)))
                .chrome(Chrome::rounded(chip.text.color, Corners::all(3.0)))
                .show(ui);
        }
    }

    fn has_tab_menu(&mut self, _tab: Tab) -> bool {
        true
    }

    fn tab_menu(&mut self, ui: &mut Ui, menu: DockTabMenu<Tab>) {
        for (label, side) in [
            ("Split right", SplitSide::Right),
            ("Split down", SplitSide::Bottom),
        ] {
            let operation = DockOperation::MoveTab {
                tab: menu.tab,
                to: DockDrop::Split {
                    group: menu.group,
                    side,
                    size: SplitSize::HALF,
                },
            };
            MenuItem::new(label)
                .id_salt(label)
                .show(ui)
                .on_click(ui, move |_| {
                    Action::page(move |s: &mut State| s.operate(operation))
                });
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<State, _>(|_, s| {
        reopen_row(ui, k, s);
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            // The scan settles the arrangement before the record walks it, so a click draws on
            // the frame it lands.
            s.operations.clear();
            let dock_id = WidgetId::from_hash("showcase::dock");
            DockView::scan(ui, dock_id, &s.dock, &mut s.operations);
            s.apply_operations();
            let mut panes = Panes {
                k,
                color: s.color,
                last: s.last,
            };
            DockView::emitting(dock_id, &s.dock, &mut s.operations)
                .min_pane(140.0)
                .show(ui, &mut panes);
            s.apply_operations();
        });
    });
}

/// Re-open closed tabs so the demo can't be emptied down to the pinned pane.
fn reopen_row(ui: &mut Ui, k: Kit, s: &mut State) {
    let all_open = OPENABLE.iter().all(|&t| s.dock.find_tab(t).is_some());
    let line = if all_open {
        "every tab is open — drag a chip onto a pane edge to split it"
    } else {
        "closed tabs reopen in the focused pane:"
    };
    scaffold::row(ui, |ui| {
        Text::new(line).style(&k.t.caption()).show(ui);
        for tab in OPENABLE {
            if s.dock.find_tab(tab).is_some() {
                continue;
            }
            if Button::new()
                .id_salt(tab.label())
                .label(tab.label())
                .show(ui)
                .clicked()
            {
                s.dock.apply(DockOperation::OpenTab { tab });
            }
        }
        if Button::new()
            .id_salt("reset")
            .label("Reset layout")
            .show(ui)
            .clicked()
        {
            *s = State::default();
        }
    });
}

fn describe(ui: &mut Ui, operation: Option<DockOperation<Tab>>) -> InternedStr {
    match operation {
        None => ui.intern("—"),
        Some(DockOperation::ActivateTab { tab }) => fmt!(ui, "activated {}", tab.label()),
        Some(DockOperation::OpenTab { tab }) => fmt!(ui, "opened {}", tab.label()),
        Some(DockOperation::CloseTab { tab }) => fmt!(ui, "closed {}", tab.label()),
        Some(DockOperation::MoveTab { tab, .. }) => fmt!(ui, "moved {}", tab.label()),
        Some(DockOperation::SetSize {
            size: SplitSize::Ratio(ratio),
            ..
        }) => fmt!(ui, "resized a split to {ratio:.2}"),
        Some(DockOperation::SetSize {
            size: SplitSize::Fixed { px, .. },
            ..
        }) => fmt!(ui, "resized a pane to {px:.0} px"),
        Some(_) => ui.intern("focused a pane"),
    }
}
