//! The dock widget: the split walk, one strip-over-content pane per group, and the drag-docking gesture.

use crate::common::content_hash::ContentHash;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::math::domain;
use crate::scene::layer::Layer;
use crate::theme::dock::DockTheme;
use crate::theme::menu::MenuTheme;
use crate::theme::tabs::TabsTheme;
use crate::ui::Ui;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::dock::allowed_splits::AllowedSplits;
use crate::widgets::dock::dock_node::{DockNode, NodeIdx};
use crate::widgets::dock::dock_operation::DockOperation;
use crate::widgets::dock::dock_path::DockPath;
use crate::widgets::dock::dock_state::{DockState, RATIO_MIN};
use crate::widgets::dock::dock_tab::DockTab;
use crate::widgets::dock::dock_tabs::{DockTabMenu, DockTabs};
use crate::widgets::dock::pane_geometry::DropTarget;
use crate::widgets::dock::pane_geometry::PaneGeometry;
use crate::widgets::dock::tab_drag::TabDrag;
use crate::widgets::dock::tab_group::TabGroup;
use crate::widgets::dock::tab_group::TabGroupId;
use crate::widgets::menu::Menu;
use crate::widgets::panel::Panel;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tab_carry::TabCarry;
use crate::widgets::tabs::tab_item::{TabItem, TabItemBuf};
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_strip::{ChipDrag, TabOverflow, TabStrip};
use crate::widgets::text::Text;
use crate::window::cursor_icon::CursorIcon;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::rc::Rc;

/// The docked pane tree: splits onto [`Splitter`]s, leaves as a [`TabStrip`] over a group-keyed content area, and the drag gesture that moves a tab.
///
/// **Two passes, not one.** The walk cannot see this frame's layout, so a tab click learned
/// mid-walk would draw the pane it replaced: a scan runs ahead of it and its operations apply
/// first. Who applies is in the type, `M`: [`DockView::new`] over `&mut DockState` applies them
/// itself, as egui_dock's `DockArea::new(&mut state)` does
/// (<https://docs.rs/egui_dock/latest/egui_dock/struct.DockArea.html>);
/// [`DockView::emitting`] hands them to the caller, for one that routes each through its own undo,
/// with [`DockView::scan`] before it.
///
/// ```no_run
/// # use palantir::{DockState, DockTabs, DockView, Ui, WidgetId};
/// # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// # enum Tab { Main }
/// # fn demo<D: DockTabs<Tab = Tab>>(ui: &mut Ui<D::Action>, dock: &mut DockState<Tab>, tabs: &mut D) {
/// DockView::new(WidgetId::from_hash("app.dock"), dock)
///     .min_pane(220.0)
///     .show(ui, tabs);
/// # }
/// ```
///
/// ```no_run
/// # use palantir::{DockOperation, DockState, DockTabs, DockView, Ui, WidgetId};
/// # #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// # enum Tab { Main }
/// # fn demo<D: DockTabs<Tab = Tab>>(ui: &mut Ui<D::Action>, dock: &mut DockState<Tab>, tabs: &mut D) {
/// let id = WidgetId::from_hash("app.dock");
/// let mut operations: Vec<DockOperation<Tab>> = Vec::new();
/// DockView::scan(ui, id, dock, &mut operations);
/// for operation in operations.drain(..) {
///     dock.apply(operation);
/// }
/// DockView::emitting(id, dock, &mut operations).show(ui, tabs);
/// for operation in operations.drain(..) {
///     dock.apply(operation);
/// }
/// # }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct DockView<'a, T, M = Applying<'a, T>> {
    /// The id the scan reads, which `show` holds the recorded id to.
    dock: WidgetId,
    widget: Widget,
    mode: M,
    /// The tab type, which `mode` holds; named here so the default mode can name it.
    tab: PhantomData<fn(T)>,
    min_pane: f32,
    overflow: TabOverflow,
    allowed_splits: AllowedSplits,
    edge_fraction: f32,
    style: Option<&'a DockTheme>,
    tabs_style: Option<&'a TabsTheme>,
    menu_style: Option<&'a MenuTheme>,
}

/// A [`DockView`] that applies its operations to the tree itself, as [`DockView::new`] builds
/// one.
#[derive(Debug)]
pub struct Applying<'a, T>(&'a mut DockState<T>);

/// A [`DockView`] that hands its operations to the caller, as [`DockView::emitting`] builds one.
#[derive(Debug)]
pub struct Emitting<'a, T> {
    state: &'a DockState<T>,
    operations: &'a mut Vec<DockOperation<T>>,
}

/// The split wedges' reach: the inner half of a pane's content is the join zone.
const DEFAULT_EDGE_FRACTION: f32 = 0.25;

impl<'a, T: DockTab> DockView<'a, T, Applying<'a, T>> {
    /// A view over `state` under the id `dock` that applies every operation it decides to `state`,
    /// over a buffer it keeps between frames. `dock` is the id every part's id derives from.
    pub fn new(dock: WidgetId, state: &'a mut DockState<T>) -> Self {
        Self::with_mode(dock, Applying(state))
    }

    /// Record the pane tree and the drag feedback over it, applying the operations a scan of
    /// last frame and this frame's walk decide.
    ///
    /// # Panics
    ///
    /// Panics when a `Configure` id setter (`id`, `id_salt`, `auto_id`) moved the view off the
    /// id `new` took, which the scan reads.
    #[track_caller]
    pub fn show<D: DockTabs<Tab = T>>(self, ui: &mut Ui<D::Action>, tabs: &mut D) -> Response {
        let DockView {
            dock,
            widget,
            mode: Applying(state),
            tab,
            min_pane,
            overflow,
            allowed_splits,
            edge_fraction,
            style,
            tabs_style,
            menu_style,
        } = self;
        ui.with_state::<DockOpBuf<T>, _>(dock, |ui, buf| {
            let operations = &mut buf.operations;
            operations.clear();
            DockView::<T, Emitting<'_, T>>::scan(ui, dock, state, operations);
            for operation in operations.drain(..) {
                state.apply(operation);
            }
            let response = DockView::<T, Emitting<'_, T>> {
                dock,
                widget,
                mode: Emitting {
                    state: &*state,
                    operations: &mut *operations,
                },
                tab,
                min_pane,
                overflow,
                allowed_splits,
                edge_fraction,
                style,
                tabs_style,
                menu_style,
            }
            .show(ui, tabs);
            for operation in operations.drain(..) {
                state.apply(operation);
            }
            response
        })
    }
}

impl<'a, T: DockTab> DockView<'a, T, Emitting<'a, T>> {
    /// A view over `state` under the id `dock`, emitting into `operations`, for a caller that
    /// routes each through its own undo. The widget never mutates the tree; every decision
    /// arrives as an operation. `dock` is the id [`Self::scan`] reads and every part's id derives
    /// from; [`Self::show`] refuses another, so the two calls cannot part.
    pub fn emitting(
        dock: WidgetId,
        state: &'a DockState<T>,
        operations: &'a mut Vec<DockOperation<T>>,
    ) -> Self {
        Self::with_mode(dock, Emitting { state, operations })
    }

    /// Record the pane tree and the drag feedback over it.
    ///
    /// # Panics
    ///
    /// Panics when a `Configure` id setter (`id`, `id_salt`, `auto_id`) moved the view off the
    /// id `emitting` took: [`Self::scan`] reads that id, so every click, close and drag would be
    /// lost.
    #[track_caller]
    pub fn show<D: DockTabs<Tab = T>>(self, ui: &mut Ui<D::Action>, tabs: &mut D) -> Response {
        let app_theme = Rc::clone(ui.theme());
        let theme = self.style.unwrap_or(&app_theme.dock);
        let Self {
            dock,
            mut widget,
            mode: Emitting { state, operations },
            tab: _,
            min_pane,
            overflow,
            allowed_splits,
            edge_fraction,
            style: _,
            tabs_style,
            menu_style,
        } = self;
        widget.configure().default_size(SizeSpec::FILL);
        let response = widget.response(ui);
        let id = response.id;
        assert!(
            id == dock,
            "a dock view records under the id it was built with, which the scan reads",
        );
        // Most callers apply what the scan asked for before this.
        if let Some(last) = ui.state::<DockFocus>(dock).copied()
            && last.asked
            && last.held == Some(state.focused())
        {
            ui.set_state(
                dock,
                DockFocus {
                    asked: false,
                    ..last
                },
            );
        }
        // A body this frame no longer shows takes the focus in it along, so its pane keeps it.
        if focused_body(ui, id, state).is_none()
            && let Some(group) = state
                .groups()
                .find(|group| ui.is_focus_within(group.id.content_id(id)))
        {
            ui.set_focus(group.id.pane_id(id));
        }
        let carried = carried::<T>(ui, id);
        // Classified before the walk, so the strip it lands in records its caret, and kept for
        // the scan that sees the release: the drop lands where the frame showed it.
        let drop = carried.and_then(|tab| {
            let rules = SplitRules {
                allowed: allowed_splits,
                edge_fraction,
            };
            drop_target(ui, id, state, tab, rules)
                .filter(|target| state.accepts_move(tab, target.drop()))
        });
        if let Some(tab) = carried {
            ui.set_state(id, TabDrag { tab, target: drop });
        }
        let mut cx = DockCtx {
            dock: id,
            state,
            operations,
            tabs,
            min_pane,
            overflow,
            theme,
            tabs_style,
            menu_style,
            carried,
            drop,
        };
        widget.record(ui, None, |ui| {
            cx.node(ui, DockState::<T>::ROOT, DockPath::ROOT);
            cx.tab_menu(ui);
            if let Some(tab) = carried {
                ui.request_cursor(CursorIcon::Grabbing);
                cx.drag_feedback(ui, tab);
            }
        });
        response
    }

    /// Navigation-phase scan: the focused group follows keyboard focus into a pane, and keyboard
    /// focus follows an operation that focused another group, or closed the pane it was in, out of
    /// the pane it left, never into the dock from outside it; then chip responses (close beats activation, then drag arming),
    /// then the drag lifecycle.
    ///
    /// **Run before [`Self::show`], and apply what it emits.**
    pub fn scan(
        ui: &mut Recorder,
        dock: WidgetId,
        state: &DockState<T>,
        operations: &mut Vec<DockOperation<T>>,
    ) {
        let focused = state.focused();
        let held = focused_body(ui, dock, state).or_else(|| {
            state
                .groups()
                .map(|group| group.id)
                .find(|group| ui.is_focus_within(group.pane_id(dock)))
        });
        let last = ui.state::<DockFocus>(dock).copied();
        let mut asked = false;
        if let Some(group) = held.filter(|&group| group != focused) {
            if last.is_some_and(|last| last.held == held && !last.asked) {
                ui.set_focus(focused.pane_id(dock));
            } else {
                operations.push(DockOperation::FocusGroup { group });
                asked = true;
            }
        }
        let mut now = DockFocus { held, asked };
        let closed = last
            .and_then(|last| last.held)
            .filter(|&group| held.is_none() && state.group(group).is_none());
        if let Some(closed) = closed
            && (ui.focused().is_none() || ui.is_focus_within(closed.pane_id(dock)))
        {
            ui.set_focus(focused.pane_id(dock));
            now.held = Some(focused);
        }
        let overlay = |id| ui.cascade().overlay_root_of(id);
        // Focus an overlay has, or is about to: on a widget the last pass did not record, or on none
        // while a close gives it back. It says nothing yet of which pane holds the keyboard.
        let away = match ui.focused() {
            Some(focus) => !ui.cascade().contains(focus) || overlay(focus) != overlay(dock),
            None => ui.focus_returns_into(dock),
        };
        if last != Some(now) && !away {
            ui.set_state(dock, now);
        }
        let mut carry = TabCarry::new(carried::<T>(ui, dock));
        for group in state.groups() {
            let hits = TabStrip::scan(
                ui,
                group.id.strip_id(dock),
                group.tabs.iter().map(|&tab| TabKey::of(tab)),
            );
            let tab_at = |slot: Option<usize>| slot.map(|slot| group.tabs[slot]);
            if let Some(tab) = tab_at(hits.closed) {
                operations.push(DockOperation::CloseTab { tab });
            }
            if let Some(tab) = tab_at(hits.clicked) {
                operations.push(DockOperation::ActivateTab { tab });
            }
            if carry.begin(tab_at(hits.drag_started))
                && let Some(tab) = carry.carried()
            {
                ui.set_state(dock, TabDrag { tab, target: None });
            }
        }
        let was_carrying = carry.carried().is_some();
        let strip = carry
            .carried()
            .and_then(|tab| state.find_tab(tab))
            .map(|at| at.group.strip_id(dock));
        carry.cancel(ui, strip);
        let released = carry.follow(|tab| {
            state.find_tab(tab).map_or(DragState::None, |at| {
                TabStrip::chip_drag(ui, at.group.strip_id(dock), TabKey::of(tab))
            })
        });
        if let Some(tab) = released
            && let Some(target) = ui.state::<TabDrag<T>>(dock).and_then(|d| d.target)
        {
            operations.push(DockOperation::MoveTab {
                tab,
                to: target.drop(),
            });
        }
        if was_carrying && carry.carried().is_none() {
            end_drag::<T>(ui, dock);
        }
    }
}

impl<'a, T, M> DockView<'a, T, M> {
    fn with_mode(dock: WidgetId, mode: M) -> Self {
        Self {
            dock,
            widget: Widget::zstack().id(dock),
            mode,
            tab: PhantomData,
            min_pane: 0.0,
            overflow: TabOverflow::default(),
            allowed_splits: AllowedSplits::ALL,
            edge_fraction: DEFAULT_EDGE_FRACTION,
            style: None,
            tabs_style: None,
            menu_style: None,
        }
    }
    /// Floor either pane's extent on the split axis at `px`, a *length*, while a divider is
    /// dragged. Default `0.0`.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](crate::widget::domain::is_length).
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

    /// Per-instance override of [`Theme::dock`](crate::Theme::dock): the drop wash and the carried chip.
    pub fn style(mut self, s: impl Into<Option<&'a DockTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Per-instance override of [`Theme::tabs`](crate::Theme::tabs) for every pane's strip.
    pub fn tabs_style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.tabs_style = s.into();
        self
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu) for the tab menus and the
    /// strips' overflow menus.
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = s.into();
        self
    }
}

/// The group whose pane held keyboard focus at the last scan with focus not away in an overlay over
/// the dock, whose close gives focus back to the pane it came from. Where it still does and another
/// group is focused, an operation moved the focused group; where it does not, keyboard focus moved.
/// Refused: the focused group the last scan saw, which reads the same after a press that focuses
/// one group and an operation that focuses the first again, both between two scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DockFocus {
    held: Option<TabGroupId>,
    /// The scan asked for `held` to be the focused group and has not seen it be: a caller may
    /// apply an operation only after the frame, whose second pass scans before that.
    asked: bool,
}

fn carried<T: DockTab>(ui: &Recorder, dock: WidgetId) -> Option<T> {
    ui.state::<TabDrag<T>>(dock).map(|drag| drag.tab)
}

fn end_drag<T: DockTab>(ui: &mut Recorder, dock: WidgetId) {
    ui.remove_state::<TabDrag<T>>(dock);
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
        let rect = ui.response_for(g.id.pane_id(dock)).rect?;
        rect.contains(p).then_some((g, rect))
    })?;
    let strip_id = group.id.strip_id(dock);
    let strip = ui.response_for(strip_id).rect?;
    let keys = group.tabs.iter().map(|&tab| TabKey::of(tab));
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

/// The body of `tab` in the dock `dock`, whose widgets' state is the tab's own.
fn body_id(dock: WidgetId, tab: impl DockTab) -> WidgetId {
    dock.with(("body", TabKey::of(tab)))
}

/// The group that shows the body keyboard focus is in, which a move of the tab takes to another
/// pane than the one it was last arranged in.
fn focused_body<T: DockTab>(
    ui: &Recorder,
    dock: WidgetId,
    state: &DockState<T>,
) -> Option<TabGroupId> {
    state
        .groups()
        .find(|group| ui.is_focus_within(body_id(dock, group.active_tab())))
        .map(|group| group.id)
}

/// The arranged size of a group's content area, `None` before its first layout and while it has
/// none.
fn content_size(ui: &mut Recorder, dock: WidgetId, group: TabGroupId) -> Option<Size> {
    ui.tracked_size(group.content_id(dock))
        .filter(|size| size.w > 0.0 && size.h > 0.0)
}

impl<T, M> Configure for DockView<'_, T, M> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// Scratch an applying [`DockView`] keeps between frames, so it allocates once.
#[derive(Debug)]
struct DockOpBuf<T> {
    operations: Vec<DockOperation<T>>,
}

impl<T> Default for DockOpBuf<T> {
    fn default() -> Self {
        Self {
            operations: Vec::new(),
        }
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

/// Opens the menu of a tab on a right-click of its chip.
#[derive(Debug)]
struct OpensTabMenu<T> {
    chip: WidgetId,
    target: TabMenuTarget<T>,
}

impl<T: DockTab> Behavior for OpensTabMenu<T> {
    type State = TabMenu<T>;
    type Event = Infallible;

    fn update(
        &mut self,
        menu: &mut TabMenu<T>,
        input: WidgetInput<'_>,
        _: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let WidgetInput::Click(PointerButton::Right, click) = input {
            menu.0 = Some(self.target);
            Menu::open_at(commands, self.chip, click.at);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct TabMenuTarget<T> {
    tab: T,
    group: TabGroupId,
}

impl<T: DockTab> TabMenuTarget<T> {
    fn chip(&self, dock: WidgetId) -> WidgetId {
        TabStrip::chip_id(self.group.strip_id(dock), TabKey::of(self.tab))
    }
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
    dock: WidgetId,
    state: &'c DockState<T>,
    operations: &'c mut Vec<DockOperation<T>>,
    tabs: &'c mut D,
    min_pane: f32,
    overflow: TabOverflow,
    /// Borrowed from the `Rc<Theme>` clone `show` holds, so the theme outlives every `Ui` reborrow.
    theme: &'c DockTheme,
    tabs_style: Option<&'c TabsTheme>,
    menu_style: Option<&'c MenuTheme>,
    /// The tab a drag carries.
    carried: Option<T>,
    /// Where the carried tab would land, from last frame's geometry.
    drop: Option<DropTarget>,
}

impl<T: DockTab, D: DockTabs<Tab = T>> DockCtx<'_, T, D> {
    fn node(&mut self, ui: &mut Ui<D::Action>, idx: NodeIdx, path: DockPath) {
        let state = self.state;
        match state.node(idx) {
            DockNode::Group(group) => self.group(ui, group),
            DockNode::Split(split) => {
                let split = *split;
                let mut live = split.size();
                // A ratio's clamp floors the drag too, so a release keeps what the drag drew; a
                // fixed split's pixels have no clamp but the panes' floor.
                let min_ratio = match live {
                    SplitSize::Ratio(_) => RATIO_MIN,
                    SplitSize::Fixed { .. } => 0.0,
                };
                let hit = Splitter::along(split.axis(), &mut live)
                    .id(path.splitter_id(self.dock))
                    // The id is a place in the tree, which passes to another split as a pane
                    // closes.
                    .split_key(ContentHash::of(state.groups_at(split)))
                    .min_pane(self.min_pane)
                    .min_ratio(min_ratio)
                    .show(ui, |ui, half| {
                        let child_path = match half {
                            SplitHalf::First => path.first(),
                            SplitHalf::Second => path.second(),
                        };
                        self.node(ui, split.child(half), child_path);
                    });
                if hit.changed {
                    self.operations.push(DockOperation::SetSize {
                        split: path,
                        size: live,
                    });
                }
            }
        }
    }

    fn group(&mut self, ui: &mut Ui<D::Action>, group: &TabGroup<T>) {
        let dock = self.dock;
        Panel::vstack()
            .id(group.id.pane_id(dock))
            .size(SizeSpec::FILL)
            .focusable(true)
            .show(ui, |ui| {
                self.strip(ui, group);
                let size = content_size(ui, dock, group.id);
                let tab = group.active_tab();
                let tabs = &mut *self.tabs;
                Panel::vstack()
                    .id(group.id.content_id(dock))
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| {
                        Panel::vstack()
                            .id(body_id(dock, tab))
                            .size(SizeSpec::FILL)
                            .show(ui, |ui| tabs.body(ui, tab, size));
                    });
            });
    }

    fn strip(&mut self, ui: &mut Ui<D::Action>, group: &TabGroup<T>) {
        let strip_id = group.id.strip_id(self.dock);
        let focused = self.state.focused() == group.id;
        let drag = ChipDrag::Dock {
            caret: self.drop.and_then(|drop| drop.caret_in(group.id)),
            carrying: self.carried.is_some_and(|tab| group.tabs.contains(&tab)),
        };
        let activated = ui.with_state::<TabItemBuf, _>(strip_id, |ui, buf| {
            buf.items.clear();
            buf.items.reserve(group.tabs.len());
            for &tab in &group.tabs {
                let label = self.tabs.label(ui, tab);
                buf.items.push(TabItem {
                    key: TabKey::of(tab),
                    label,
                    closable: tab != self.state.pinned() && self.tabs.closable(tab),
                    draggable: self.tabs.draggable(tab),
                });
            }
            let hit = TabStrip::new(&buf.items)
                .id(strip_id)
                .selected_idx(group.active)
                .focused(focused)
                .overflow(self.overflow)
                .style(self.tabs_style)
                .menu_style(self.menu_style)
                .drag(drag)
                .show(ui, |ui, chip| {
                    self.tabs.chip(ui, group.tabs[chip.idx], chip);
                });
            hit.unscanned
        });
        // The scan sees only chip and close-button ids; keyboard moves and popup entries have none,
        // so they land a frame later.
        if let Some(slot) = activated
            && let Some(&tab) = group.tabs.get(slot)
        {
            self.operations.push(DockOperation::ActivateTab { tab });
        }
        // Only where the app declares a menu, as an empty one would still eat the next click.
        for &tab in &group.tabs {
            if self.tabs.has_tab_menu(tab) {
                let target = TabMenuTarget {
                    tab,
                    group: group.id,
                };
                let chip = target.chip(self.dock);
                ui.behave(chip, self.dock, OpensTabMenu { chip, target });
            }
        }
    }

    /// The open tab menu, if any: one per dock, recorded once the panes are.
    fn tab_menu(&mut self, ui: &mut Ui<D::Action>) {
        let Some(TabMenu(Some(target))) = ui.state::<TabMenu<T>>(self.dock).copied() else {
            return;
        };
        let chip = target.chip(self.dock);
        // The app can remove or move the tab while its menu is open; a menu for a chip that is
        // gone would act on a tab that is not there.
        if self
            .state
            .find_tab(target.tab)
            .is_none_or(|at| at.group != target.group)
        {
            Menu::close_now(ui, chip);
            ui.remove_state::<TabMenu<T>>(self.dock);
            return;
        }
        let tabs = &mut *self.tabs;
        Menu::for_id(chip)
            .style(self.menu_style)
            .size(SizeSpec::HUG)
            .show(ui, |ui| {
                tabs.tab_menu(
                    ui,
                    DockTabMenu {
                        tab: target.tab,
                        group: target.group,
                    },
                );
            });
    }

    /// The drag's tooltip-layer feedback: a wash over the drop region and a ghost chip; a strip
    /// drop's caret is the strip's own. Both sense nothing, so hit-testing is unaffected.
    fn drag_feedback(&mut self, ui: &mut Recorder, tab: T) {
        let dock = self.dock;
        if let Some(DropTarget::Region { wash: r, .. }) = self.drop {
            let preview = self.theme.preview.clone();
            ui.layer(Layer::Tooltip)
                .at(r.min)
                .max_size(r.size)
                .show(|ui| {
                    Panel::zstack()
                        .id(dock.with("preview"))
                        .size(SizeSpec::FILL)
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
                    .size(SizeSpec::HUG)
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
