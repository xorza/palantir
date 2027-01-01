//! The dock widget: the split walk, one strip-over-content pane per group, and the drag-docking
//! gesture.

use std::convert::Infallible;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::dock::allowed_splits::AllowedSplits;
use crate::widgets::dock::dock_focus::{self, DockFocus};
use crate::widgets::dock::dock_node::{DockNode, NodeIdx};
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_path::DockPath;
use crate::widgets::dock::dock_state::{DockState, RATIO_MIN};
use crate::widgets::dock::dock_tab::{self, DockTab};
use crate::widgets::dock::dock_tabs::DockTabs;
use crate::widgets::dock::dock_theme::DockTheme;
use crate::widgets::dock::pane_geometry::DropTarget;
use crate::widgets::dock::pane_geometry::PaneGeometry;
use crate::widgets::dock::tab_drag::{DragChip, TabDrag};
use crate::widgets::dock::tab_group::TabGroup;
use crate::widgets::dock::tab_group::TabGroupId;
use crate::widgets::edit::Edit;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::panel::Panel;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tab_carry;
use crate::widgets::tabs::tab_item::{TabItem, TabItemBuf};
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tabs::tab_strip::{ChipDrag, TabOverflow, TabStrip};
use crate::widgets::tabs::tabs_theme::TabsTheme;
use crate::widgets::text::Text;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, HandlerCtx, On, Recorder, Widget, WidgetInput};
use palantir_core::{
    Configure, CursorIcon, Layer, Layers, PointerButton, Recording, Response, Size, Sizing, Ui,
    WidgetId,
};

/// The docked pane tree: splits onto [`Splitter`]s, leaves as a [`TabStrip`] over a group-keyed
/// content area, and the drag gesture that moves a tab. The app owns the tree; what a person does
/// to it comes as a [`DockOperation`], which the app applies ahead of the record that shows it,
/// through an undo of its own where it has one:
///
/// ```no_run
/// # use palantir_core::{Configure, Ui, WidgetId};
/// # use palantir_widgets::{DockOperation, DockState, DockTabs, DockView};
/// # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// # enum Tab { Main }
/// enum Action { Dock(DockOperation<Tab>) }
///
/// fn update(dock: &mut DockState<Tab>, action: Action) {
///     match action {
///         Action::Dock(operation) => dock.apply(operation),
///     }
/// }
///
/// fn record<D>(ui: &mut Ui<Action>, dock: &DockState<Tab>, tabs: &mut D)
/// where
///     D: DockTabs<Tab = Tab, Action = Action>,
/// {
///     DockView::new(dock)
///         .id(WidgetId::from_hash("app.dock"))
///         .min_pane(220.0)
///         .show(ui, tabs)
///         .on_event(ui, Action::Dock);
/// }
/// ```
///
/// The keyboard focus and the focused group go together: the focus that comes into a pane gives a
/// [`DockOperation::FocusGroup`], and an operation that focuses another group takes the focus into
/// its pane, never into the dock from outside it. So an app that drops a `FocusGroup` keeps the
/// focus where it was.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct DockView<'a, T> {
    widget: Widget,
    state: &'a DockState<T>,
    min_pane: f32,
    overflow: TabOverflow,
    allowed_splits: AllowedSplits,
    edge_fraction: f32,
    style: Option<&'a DockTheme>,
    tabs_style: Option<&'a TabsTheme>,
    menu_style: Option<&'a MenuTheme>,
}

/// The split wedges' reach: the inner half of a pane's content is the join zone.
const DEFAULT_EDGE_FRACTION: f32 = 0.25;

impl<'a, T: DockTab> DockView<'a, T> {
    /// A view over `state`. Every part's id derives from the view's own, as
    /// [`Self::pane_id`] does. Fills both axes by default.
    #[track_caller]
    pub fn new(state: &'a DockState<T>) -> Self {
        Self {
            widget: Widget::new(),
            state,
            min_pane: 0.0,
            overflow: TabOverflow::default(),
            allowed_splits: AllowedSplits::ALL,
            edge_fraction: DEFAULT_EDGE_FRACTION,
            style: None,
            tabs_style: None,
            menu_style: None,
        }
    }

    /// Record the pane tree and the drag feedback over it.
    pub fn show<D: DockTabs<Tab = T>>(
        self,
        ui: &mut Ui<D::Action>,
        tabs: &mut D,
    ) -> Response<DockOperation<T>> {
        let app_theme = ui.theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&app_theme.dock);
        let Self {
            mut widget,
            state,
            min_pane,
            overflow,
            allowed_splits,
            edge_fraction,
            style: _,
            tabs_style,
            menu_style,
        } = self;
        widget.configure().default_size(Sizing::FILL);
        let response = widget.response(ui).making();
        let id = response.id;
        DockFocus::settle(ui, id, state);
        // A chip the last frame did not show in the group is not the one the pointer holds.
        let carried = ui
            .state::<TabDrag<T>>(id)
            .and_then(|drag| drag.carry.carried())
            .filter(|_| !response.disabled)
            .and_then(|tab| {
                let group = state.find_tab(tab)?.group;
                let chip = TabStrip::chip_id(DockView::strip_id(id, group), TabKey::from_hash(tab));
                let shown = ui.layout_rect(chip).is_some();
                shown.then_some(CarriedTab { tab, group })
            });
        // Classified before the walk, so the strip it lands in records its caret, and kept for
        // the release: the drop lands where the frame showed it.
        let drop = carried.and_then(|CarriedTab { tab, .. }| {
            let rules = SplitRules {
                allowed: allowed_splits,
                edge_fraction,
            };
            drop_target(ui, id, state, tab, rules)
                .filter(|target| state.accepts_move(tab, target.drop()))
        });
        if let Some(CarriedTab { group, .. }) = carried {
            ui.with_state::<TabDrag<T>, _>(id, |_, drag| drag.target = drop);
            tab_carry::give_up_on_escape(
                ui,
                DockView::strip_id(id, group),
                response.making(),
                TabDrag::<T>::give_up,
            );
        }
        ui.with_state::<StripTabs<T>, _>(id, |_, strips| {
            strips.0.clear();
            strips.0.extend(state.all_tabs());
        });
        let mut cx = DockCtx {
            dock: response,
            state,
            tabs,
            min_pane,
            overflow,
            theme,
            tabs_style,
            menu_style,
            carried,
            drop,
            first_tab: 0,
        };
        widget.record(ui, None, Layers::new(), |ui| {
            cx.node(ui, DockState::<T>::ROOT, DockPath::ROOT);
            cx.tab_menu(ui);
            if let Some(CarriedTab { tab, .. }) = carried {
                ui.set_cursor(CursorIcon::Grabbing);
                cx.drag_feedback(ui, tab);
            }
        });
        response
    }

    /// Floor either pane's extent on the split axis at `px`, a *length*, while a divider is
    /// dragged. Default `0.0`.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn min_pane(mut self, px: f32) -> Self {
        self.min_pane = domain::length(px);
        self
    }

    /// What each pane's strip does with chips that do not fit. Default [`TabOverflow::Scroll`].
    pub const fn overflow(mut self, overflow: TabOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Which split directions a tab drag offers. Default [`AllowedSplits::ALL`].
    pub const fn allowed_splits(mut self, allowed: AllowedSplits) -> Self {
        self.allowed_splits = allowed;
        self
    }

    /// How far in from each edge of a pane's content a dragged tab splits rather than joins,
    /// as a fraction of that content's width or height. Default `0.25`, which leaves the
    /// inner half as the join zone; `0.0` offers no split, and `0.5` no join.
    ///
    /// # Panics
    ///
    /// Panics unless `fraction` is in `0..=0.5`.
    #[track_caller]
    pub const fn edge_fraction(mut self, fraction: f32) -> Self {
        assert!(
            fraction >= 0.0 && fraction <= 0.5,
            "edge_fraction must be in 0..=0.5",
        );
        self.edge_fraction = fraction;
        self
    }

    /// Per-instance override of [`WidgetsTheme::dock`]: the drop wash and the
    /// carried chip.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a DockTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Per-instance override of [`WidgetsTheme::tabs`] for every pane's strip.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn tabs_style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.tabs_style = valid::style(s);
        self
    }

    /// Per-instance override of [`WidgetsTheme::menu`] for the tab menus and
    /// the strips' overflow menus.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = valid::style(s);
        self
    }
}

/// The drop of `tab` the pointer indicates: the pane containing it, classified into a zone. Not a
/// hover test, since an inert pane hovers nothing. `None` off the panes; a release there cancels,
/// as it does over a drop [`DockState::accepts_move`] refuses.
fn drop_target<T: DockTab>(
    ui: &mut Recorder,
    dock: WidgetId,
    state: &DockState<T>,
    tab: T,
    rules: SplitRules,
) -> Option<DropTarget> {
    let SplitRules {
        allowed,
        edge_fraction,
    } = rules;
    let p = ui.pointer_pos()?;
    let (group, pane) = state.groups().find_map(|g| {
        let rect = ui.response_for(DockView::pane_id(dock, g.id)).rect?;
        rect.contains(p).then_some((g, rect))
    })?;
    let strip_id = DockView::strip_id(dock, group.id);
    let strip = ui.response_for(strip_id).rect?;
    let keys = group.tabs.iter().map(|&tab| TabKey::from_hash(tab));
    let geometry = PaneGeometry {
        group: group.id,
        pane,
        strip,
        strip_slot: TabStrip::drop_slot(ui, strip_id, keys, p.x),
        tabs: group.tabs.len(),
        can_split: state.can_split_with(tab, group.id),
        allowed,
        edge_fraction,
    };
    Some(geometry.classify(p))
}

/// The arranged size of a group's content area, `None` before its first layout and while it has
/// none.
fn content_size(ui: &mut Recorder, dock: WidgetId, group: TabGroupId) -> Option<Size> {
    ui.tracked_size(DockView::content_id(dock, group))
        .filter(|size| size.w > 0.0 && size.h > 0.0)
}

/// The ids of a dock's parts, derived from the id `dock` of its view.
impl DockView<'_, ()> {
    /// The pane container of `group`, its strip and content; the rect drops key off.
    pub fn pane_id(dock: WidgetId, group: TabGroupId) -> WidgetId {
        dock.with(("pane", group))
    }

    /// The content area of `group`, where its tab's body records.
    pub fn content_id(dock: WidgetId, group: TabGroupId) -> WidgetId {
        dock.with(("content", group))
    }

    /// The tab strip of `group`, which [`TabStrip::chip_id`] and [`TabStrip::dragging`] take.
    pub fn strip_id(dock: WidgetId, group: TabGroupId) -> WidgetId {
        dock.with(("strip", group))
    }

    /// The splitter of the split at `path`.
    pub fn splitter_id(dock: WidgetId, path: DockPath) -> WidgetId {
        dock.with(("splitter", path))
    }
}

impl<T> Configure for DockView<'_, T> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

/// The tab a drag carries, and the group whose strip holds its chip.
#[derive(Clone, Copy, Debug)]
struct CarriedTab<T> {
    tab: T,
    group: TabGroupId,
}

/// The tabs of every strip, one strip after another in record order: what a strip's slot names,
/// kept on the dock's own id so a warm frame allocates none.
#[derive(Debug)]
struct StripTabs<T>(Vec<T>);

impl<T> Default for StripTabs<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// The chip whose menu a right-click last opened, kept on the dock's own id: one menu at a time,
/// since it is modal.
#[derive(Clone, Copy, Debug)]
struct TabMenu<T>(Option<TabMenuTarget<T>>);

impl<T> Default for TabMenu<T> {
    fn default() -> Self {
        Self(None)
    }
}

#[derive(Clone, Copy, Debug)]
struct TabMenuTarget<T> {
    tab: T,
    group: TabGroupId,
}

impl<T: DockTab> TabMenuTarget<T> {
    fn chip(&self, dock: WidgetId) -> WidgetId {
        TabStrip::chip_id(
            DockView::strip_id(dock, self.group),
            TabKey::from_hash(self.tab),
        )
    }
}

/// Open the menu of the tab `target` where a right click hits its chip `chip`.
fn open_tab_menu<T: DockTab>(
    &mut (target, chip): &mut (TabMenuTarget<T>, WidgetId),
    menu: &mut TabMenu<T>,
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, Infallible>,
) {
    if let WidgetInput::Click(PointerButton::Right, click) = input {
        menu.0 = Some(target);
        Menu::open_at(ctx.commands, chip, click.at);
    }
}

/// Give what the strip whose tabs start at `first` does as the dock's own.
fn operate_strip<T: DockTab>(
    first: &mut usize,
    strips: &mut StripTabs<T>,
    operation: &TabOperation,
    ctx: &mut HandlerCtx<'_, DockOperation<T>>,
) {
    let tab_at = |slot: usize| strips.0[*first + slot];
    ctx.events.push(match *operation {
        TabOperation::Activate(slot) => DockOperation::ActivateTab { tab: tab_at(slot) },
        TabOperation::Close(slot) => DockOperation::CloseTab { tab: tab_at(slot) },
        TabOperation::Move(_) => unreachable!("a dock carries its tabs itself"),
    });
}

/// Where a dock lets a carried tab split a pane.
#[derive(Clone, Copy, Debug)]
struct SplitRules {
    allowed: AllowedSplits,
    edge_fraction: f32,
}

#[derive(Debug)]
struct DockCtx<'c, T, D> {
    /// The dock's own id, which holds the open tab menu's target.
    dock: Response<DockOperation<T>>,
    state: &'c DockState<T>,
    tabs: &'c mut D,
    min_pane: f32,
    overflow: TabOverflow,
    /// Borrowed from the part `show` holds, so the theme outlives every `Ui` reborrow.
    theme: &'c DockTheme,
    tabs_style: Option<&'c TabsTheme>,
    menu_style: Option<&'c MenuTheme>,
    carried: Option<CarriedTab<T>>,
    /// Where the carried tab would land, from last frame's geometry.
    drop: Option<DropTarget>,
    /// Where the next strip's tabs start in [`StripTabs`].
    first_tab: usize,
}

impl<T: DockTab, D: DockTabs<Tab = T>> DockCtx<'_, T, D> {
    fn node(&mut self, ui: &mut Ui<D::Action>, idx: NodeIdx, path: DockPath) {
        let state = self.state;
        match state.node(idx) {
            DockNode::Group(group) => self.group(ui, group),
            DockNode::Split(split) => {
                let split = *split;
                let size = split.size();
                // A ratio's clamp floors the drag too, so a release keeps what the drag drew; a
                // fixed split's pixels have no clamp but the panes' floor.
                let min_ratio = match size {
                    SplitSize::Ratio(_) => RATIO_MIN,
                    SplitSize::Fixed { .. } => 0.0,
                };
                let splitter = DockView::splitter_id(self.dock.id, path);
                let seam = Splitter::along(split.axis(), size)
                    .id(splitter)
                    // The id is a place in the tree, which passes to another split as a pane
                    // closes.
                    .split_key(WidgetId::from_hash(state.groups_at(split)))
                    .min_pane(self.min_pane)
                    .min_ratio(min_ratio)
                    .show(ui, |ui, half| {
                        let child_path = match half {
                            SplitHalf::First => path.first(),
                            SplitHalf::Second => path.second(),
                        };
                        self.node(ui, split.child(half), child_path);
                    });
                self.dock.handle_events(
                    ui,
                    &seam,
                    path,
                    |&mut split, (): &mut (), edit: &Edit<SplitSize>, ctx| {
                        if let Edit::Changed(size) = *edit {
                            ctx.events.push(DockOperation::<T>::SetSize { split, size });
                        }
                    },
                );
            }
        }
    }

    fn group(&mut self, ui: &mut Ui<D::Action>, group: &TabGroup<T>) {
        dock_focus::follow_into_pane(ui, self.dock, group.id);
        let dock = self.dock.id;
        Panel::vstack()
            .id(DockView::pane_id(dock, group.id))
            .size(Sizing::FILL)
            .focusable(true)
            .show(ui, |ui| {
                self.strip(ui, group);
                let size = content_size(ui, dock, group.id);
                let tab = group.active_tab();
                let tabs = &mut *self.tabs;
                Panel::vstack()
                    .id(DockView::content_id(dock, group.id))
                    .size(Sizing::FILL)
                    .show(ui, |ui| {
                        Panel::vstack()
                            .id(dock_tab::body_id(dock, tab))
                            .size(Sizing::FILL)
                            .show(ui, |ui| tabs.body(ui, tab, size));
                    });
            });
    }

    fn strip(&mut self, ui: &mut Ui<D::Action>, group: &TabGroup<T>) {
        let strip_id = DockView::strip_id(self.dock.id, group.id);
        let focused = self.state.focused() == group.id;
        let drag = ChipDrag::Dock {
            caret: self.drop.and_then(|drop| drop.caret_in(group.id)),
            carrying: self
                .carried
                .is_some_and(|carried| carried.group == group.id),
        };
        let strip = ui.with_state::<TabItemBuf, _>(strip_id, |ui, buf| {
            buf.items.clear();
            buf.items.reserve(group.tabs.len());
            for &tab in &group.tabs {
                let label = self.tabs.label(ui, tab);
                buf.items.push(TabItem {
                    key: TabKey::from_hash(tab),
                    label,
                    closable: tab != self.state.pinned() && self.tabs.is_closable(tab),
                    draggable: self.tabs.is_draggable(tab),
                });
            }
            TabStrip::new(&buf.items)
                .id(strip_id)
                .selected_idx(group.active)
                .focused(focused)
                .overflow(self.overflow)
                .style(self.tabs_style)
                .menu_style(self.menu_style)
                .drag(drag)
                .show(ui, |ui, chip| {
                    self.tabs.chip(ui, group.tabs[chip.idx], chip);
                })
        });
        let first = self.first_tab;
        self.dock
            .handle_events(ui, &strip, first, operate_strip::<T>);
        self.first_tab += group.tabs.len();
        for &tab in &group.tabs {
            if self.tabs.is_draggable(tab) {
                let chip = TabStrip::chip_id(strip_id, TabKey::from_hash(tab));
                self.dock.handle(
                    ui,
                    On::Input(chip),
                    DragChip { tab, chip },
                    DragChip::update,
                );
            }
        }
        // Only where the app declares a menu, as an empty one would still eat the next click.
        for &tab in &group.tabs {
            if self.tabs.has_tab_menu(tab) {
                let target = TabMenuTarget {
                    tab,
                    group: group.id,
                };
                let chip = target.chip(self.dock.id);
                let dock: Response = self.dock.making();
                dock.handle(ui, On::Input(chip), (target, chip), open_tab_menu);
            }
        }
    }

    /// The open tab menu, if any: one per dock, recorded once the panes are.
    fn tab_menu(&mut self, ui: &mut Ui<D::Action>) {
        let Some(TabMenu(Some(target))) = ui.state::<TabMenu<T>>(self.dock.id).copied() else {
            return;
        };
        let chip = target.chip(self.dock.id);
        // The app can remove or move the tab while its menu is open; a menu for a chip that is
        // gone would act on a tab that is not there.
        if self
            .state
            .find_tab(target.tab)
            .is_none_or(|at| at.group != target.group)
        {
            Menu::close_now(ui, chip);
            ui.with_state::<TabMenu<T>, _>(self.dock.id, |_, menu| *menu = TabMenu(None));
            return;
        }
        let tabs = &mut *self.tabs;
        Menu::for_id(chip).style(self.menu_style).show(ui, |ui| {
            tabs.tab_menu(ui, target.tab, target.group);
        });
    }

    /// The drag's tooltip-layer feedback: a wash over the drop region and a ghost chip; a strip
    /// drop's caret is the strip's own. Both sense nothing, so hit-testing is unaffected.
    fn drag_feedback(&mut self, ui: &mut Recorder, tab: T) {
        let dock = self.dock.id;
        if let Some(DropTarget::Region { wash: r, .. }) = self.drop {
            let preview = self.theme.preview.clone();
            ui.layer(Layer::Tooltip)
                .at(r.min)
                .max_size(r.size)
                .show(|ui| {
                    Panel::zstack()
                        .id(dock.with("preview"))
                        .size(Sizing::FILL)
                        .chrome(preview)
                        .show(ui, |_| {});
                });
        }
        let Some(p) = ui.pointer_pos() else {
            return;
        };
        let label = self.tabs.label(ui, tab);
        let ghost = self.theme.ghost.chrome.clone();
        let ghost_text = self.theme.ghost.text.apply(&ui.theme().text);
        let padding = self.theme.ghost_padding;
        ui.layer(Layer::Tooltip)
            .at(p + self.theme.ghost_offset)
            .show(|ui| {
                Panel::hstack()
                    .id(dock.with("ghost"))
                    .padding(padding)
                    .chrome(ghost)
                    .show(ui, |ui| {
                        Text::new(label)
                            .id(dock.with("ghost_label"))
                            .style(&ghost_text)
                            .show(ui);
                    });
            });
    }
}
