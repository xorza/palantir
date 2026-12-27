//! What the application answers about each tab, and the menu bundle handed to one answer.

use crate::primitives::geometry::size::Size;
use crate::primitives::text::interned_str::InternedStr;
use crate::ui::Ui;
use crate::ui::recorder::Recorder;
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_tab::DockTab;
use crate::widgets::dock::tab_group::TabGroupId;
use crate::widgets::tabs::tab_chip::TabChip;

/// What a [`DockView`](crate::DockView) asks the application about each tab it draws. A trait, since seven questions per tab do not fit in closures without boxing per frame; each runs per visible tab per frame, so keep them cheap.
pub trait DockTabs {
    /// The application's own tab key — a small `Copy` enum or index.
    type Tab: DockTab;
    /// What the rows its bodies make give, the app's [action](crate::App::Action).
    type Action: 'static;

    /// The tab's name, for the overflow menu and [`TabChip::show_label`]; intern through [`Recorder::intern`] or [`fmt!`](crate::fmt).
    fn label(&mut self, ui: &mut Recorder, tab: Self::Tab) -> InternedStr;

    /// The tab's body, recorded into the pane's content area; `size` is its arranged size, `None` before the pane's first layout and while the pane has no room. A frame whose layout changes the size records again with the new one.
    ///
    /// Its widgets' state is the tab's own: it follows the tab from pane to pane, and goes with the
    /// widgets when another tab of the pane shows.
    fn body(&mut self, ui: &mut Ui<Self::Action>, tab: Self::Tab, size: Option<Size>);

    /// Whether the chip carries a close button. Not asked for the pinned tab, which has none.
    fn closable(&mut self, _tab: Self::Tab) -> bool {
        true
    }

    /// Whether `tab` can be dragged.
    fn draggable(&mut self, _tab: Self::Tab) -> bool {
        true
    }

    /// What `tab`'s chip shows between its padding and its close button: an icon, the name, a
    /// status mark, in `chip`'s ink to follow its hover and selection. The name alone by default.
    fn chip(&mut self, ui: &mut Ui<Self::Action>, _tab: Self::Tab, chip: &TabChip) {
        chip.show_label(ui);
    }

    /// Whether a right-click on `tab`'s chip opens a menu, which [`Self::tab_menu`] then fills.
    fn has_tab_menu(&mut self, _tab: Self::Tab) -> bool {
        false
    }

    /// The chip's right-click menu: records [`MenuItem`](crate::MenuItem)s into the open menu.
    /// Opens only for a tab [`Self::has_tab_menu`] answers `true` for.
    fn tab_menu(&mut self, _ui: &mut Ui<Self::Action>, _menu: DockTabMenu<'_, Self::Tab>) {}
}

/// What [`DockTabs::tab_menu`] is handed: the right-clicked chip, its pane and the operation sink.
#[derive(Debug)]
pub struct DockTabMenu<'a, T> {
    /// The right-clicked tab.
    pub tab: T,
    /// Its pane.
    pub group: TabGroupId,
    /// Where an item's operation goes; drained by the application's queue or an applying [`DockView`](crate::DockView).
    pub operations: &'a mut Vec<DockOperation<T>>,
}
