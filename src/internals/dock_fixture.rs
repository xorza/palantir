//! A settled dock as a recordable scene, at a real editor's scale.

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::interned_str::InternedStr;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recorder;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::dock::dock_operation::{DockDrop, DockOperation};
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_tabs::DockTabs;
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::dock::split_side::SplitSide;
use crate::widgets::panel::Panel;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tab_chip::TabChip;
use crate::widgets::text::Text;
use std::convert::Infallible;

/// Three panes and two dividers (canvas beside a console, an output pane under it) and five tabs across three strips; each body is one line of its title. Shared by the allocation gates and visual suite.
#[derive(Debug)]
pub struct DockFixture {
    dock: DockState<Tab>,
    panes: Panes,
    operations: Vec<DockOperation<Tab>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Canvas,
    Layers,
    History,
    Console,
    Output,
}

impl Tab {
    const fn title(self) -> &'static str {
        match self {
            Self::Canvas => "canvas",
            Self::Layers => "layers",
            Self::History => "history",
            Self::Console => "console",
            Self::Output => "output",
        }
    }
}

impl Default for DockFixture {
    fn default() -> Self {
        let mut dock = DockState::new(Tab::Canvas);
        let primary = dock.primary().id();
        for tab in [Tab::Layers, Tab::History, Tab::Console, Tab::Output] {
            dock.apply(DockOperation::OpenTab { tab });
        }
        dock.apply(DockOperation::MoveTab {
            tab: Tab::Console,
            to: DockDrop::Split {
                group: primary,
                side: SplitSide::Right,
                size: SplitSize::HALF,
            },
        });
        let right = dock.focused();
        dock.apply(DockOperation::MoveTab {
            tab: Tab::Output,
            to: DockDrop::Split {
                group: right,
                side: SplitSide::Bottom,
                size: SplitSize::HALF,
            },
        });
        dock.apply(DockOperation::ActivateTab { tab: Tab::Canvas });
        Self {
            dock,
            panes: Panes,
            operations: Vec::new(),
        }
    }
}

impl DockFixture {
    /// The id the fixture's dock records under.
    fn id() -> WidgetId {
        WidgetId::from_hash("dock_fixture.dock")
    }

    /// Record one frame through an applying [`DockView`], the one-call surface.
    pub fn record(&mut self, ui: &mut Ui) {
        DockView::new(Self::id(), &mut self.dock).show(ui, &mut self.panes);
    }

    /// Record one frame through the two-call surface: scan responses into the reused operation buffer, apply, then show.
    pub fn record_scanned(&mut self, ui: &mut Ui) {
        self.operations.clear();
        DockView::scan(ui, Self::id(), &self.dock, &mut self.operations);
        for operation in self.operations.drain(..) {
            self.dock.apply(operation);
        }
        DockView::emitting(Self::id(), &self.dock, &mut self.operations)
            .min_pane(120.0)
            .show(ui, &mut self.panes);
        for operation in self.operations.drain(..) {
            self.dock.apply(operation);
        }
    }
}

#[derive(Debug)]
struct Panes;

impl DockTabs for Panes {
    type Tab = Tab;
    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(tab.title())
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, _size: Option<Size>) {
        Panel::vstack()
            .id_salt(("pane", tab.title()))
            .size(SizeSpec::FILL)
            .padding(14.0)
            .show(ui, |ui| {
                Text::new(tab.title()).id_salt("body").show(ui);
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
}
