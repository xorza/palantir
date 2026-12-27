//! [`Input`], the live input state machine: what survives across input events and the latest
//! arranged frame they meet. The types it reads and hands out are in `primitives::input`. Refused:
//! one merged module, a cycle through `scene`, which imports `Sense`, and `cascade`, which this
//! imports.

pub(crate) mod arranged;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod capture;
mod focus;
pub(crate) mod frame_edges;
mod ime;
pub(crate) mod input_queue;
pub(crate) mod key_reader;
mod keyboard;
mod pointer;
pub(crate) mod press_rules;
mod scopes;
pub(crate) mod target_scroll_delta;
mod watches;

use std::mem;
use std::time::Duration;

use glam::Vec2;

use crate::cascade::{TabDir, TabDomain};
use crate::input::arranged::Arranged;
use crate::input::capture::{PressMotion, Release, ReleaseKind};
use crate::input::focus::{Focus, FocusCause, FocusEntry};
use crate::input::frame_edges::{Edge, FrameEdges, PointerAround, PointerStep, StepKind};
use crate::input::ime::Ime;
use crate::input::input_queue::{HeldEvent, InputQueue, KeyRole};
use crate::input::key_reader::KeyReader;
use crate::input::keyboard::{HeldKey, Keyboard};
use crate::input::pointer::Pointer;
use crate::input::press_rules::PressRules;
use crate::input::scopes::Scopes;
use crate::input::watches::Watches;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::input_policy::{InputPolicy, InputSignal};
use crate::primitives::input::interaction::click::Click;
use crate::primitives::input::interaction::drag::DragPhase;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::input::watch::{KeyboardWake, PointerWake};
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::axis::Axis;
use crate::scene::plane::Plane;

fn pointer_in_widget_space(pointer: Vec2, layout_origin: Vec2, transform: TranslateScale) -> Vec2 {
    let surface_origin = transform.apply_point(layout_origin);
    transform.inverse_vector(pointer - surface_origin)
}

/// What a record pass reads of the pointer's place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HoverState {
    hovered: Option<WidgetId>,
    drop_target: Option<WidgetId>,
}

/// What input leaves behind between events: the pointer and what it routes to, each button's
/// capture, focus, modifiers and IME composition, plus this frame's edges for the record passes.
/// [`Ui`](crate::Ui) is its public face.
///
/// It owns the latest arranged frame, so no read takes it as a parameter. Refused: the cascade and
/// layout on `Ui`, which threaded them through 27 signatures here.
#[derive(Debug)]
pub(crate) struct Input {
    /// Written by the engines; the encoder and damage read it too.
    pub(crate) arranged: Arranged,
    pointer: Pointer,
    keyboard: Keyboard,
    ime: Ime,
    focus: Focus,
    edges: FrameEdges,
    /// No widget can hold non-default interaction state this frame (`focused` excluded), so
    /// [`Recorder::response_for`](crate::widget::Recorder::response_for) can skip the interaction half. Taken per
    /// record pass; `false` before the first fill.
    frame_quiescent: bool,
    /// What [`Self::hovered`] and [`Self::drop_target`] were as the last record pass opened.
    hover_read: HoverState,
    /// Where the pointer was as the last record pass opened.
    pointer_read: Option<Vec2>,
    scopes: Scopes,
    /// Which signal starts a record, kept until the app sets another.
    input_policy: InputPolicy,
    /// Whether the frame's input moved something a record reads for a look: a hover, a press, the
    /// focus, a watched level.
    levels_moved: bool,
    /// The focus and the hover the rows were last told of.
    told: Told,
    signal_since_last_frame: InputSignal,
    /// Wake-gate watches, cleared as a frame's first pass opens. The masks persist across silent
    /// frames so a dormant popup is paged in by the next click.
    watches: Watches,
    queue: InputQueue,
}

/// Who holds a level a row hears the edges of.
#[derive(Clone, Copy, Debug, Default)]
struct Told {
    focused: Option<WidgetId>,
    hovered: Option<WidgetId>,
}

/// A level that went from one widget to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Handover {
    pub(crate) from: Option<WidgetId>,
    pub(crate) to: Option<WidgetId>,
}

impl Handover {
    /// Have `held` be `now`, and say what moved, if it did.
    fn of(held: &mut Option<WidgetId>, now: Option<WidgetId>) -> Option<Self> {
        let from = mem::replace(held, now);
        (from != now).then_some(Self { from, to: now })
    }
}

#[derive(Clone, Copy, Debug)]
struct Traversal {
    domain: TabDomain,
    to: TraversalMove,
}

/// Where a traversal moves focus in its domain.
#[derive(Clone, Copy, Debug)]
enum TraversalMove {
    Step(TabDir),
    End(TabEnd),
}

impl Input {
    pub(crate) fn new() -> Self {
        Self {
            arranged: Arranged::default(),
            pointer: Pointer::default(),
            keyboard: Keyboard::default(),
            ime: Ime::default(),
            focus: Focus::default(),
            edges: FrameEdges::default(),
            frame_quiescent: false,
            hover_read: HoverState::default(),
            pointer_read: None,
            scopes: Scopes::default(),
            input_policy: InputPolicy::default(),
            levels_moved: false,
            told: Told::default(),
            signal_since_last_frame: InputSignal::default(),
            watches: Watches::default(),
            queue: InputQueue::default(),
        }
    }

    pub(crate) fn clear_watches(&mut self) {
        self.watches.clear();
    }

    /// Start handing the frame's edges to the rows: resolve the scope path and take focus keys.
    pub(crate) fn open_dispatch(&mut self) {
        self.resolve_scopes();
        self.traverse_focus();
        self.focus.route_keys();
    }

    /// Route keys by the focus and the overlays as they stand now.
    pub(crate) fn resolve_scopes(&mut self) {
        self.scopes
            .resolve(self.focus.focused(), &self.arranged.cascade);
    }

    pub(crate) fn edge(&self, idx: usize) -> Option<Edge> {
        self.edges.get(idx)
    }

    pub(crate) fn is_met(&self, idx: usize) -> bool {
        self.edges.is_met(idx)
    }

    /// A row or a behavior took the edge at `idx`.
    pub(crate) fn meet_edge(&mut self, idx: usize) {
        self.edges.meet(idx);
    }

    /// The widget rows were last told has the focus, where the arranged frame no longer shows it: told
    /// gone now.
    pub(crate) fn take_gone_focus(&mut self) -> Option<WidgetId> {
        let cascade = &self.arranged.cascade;
        self.told.focused.take_if(|id| !cascade.shows(*id))
    }

    /// [`Self::take_gone_focus`] for the hover.
    pub(crate) fn take_gone_hover(&mut self) -> Option<WidgetId> {
        let cascade = &self.arranged.cascade;
        self.told.hovered.take_if(|id| !cascade.shows(*id))
    }

    /// The focus the rows were not told of yet, told now. One on a widget the arranged frame does
    /// not show yet is told once it does, as no row is there to hear it.
    pub(crate) fn take_focus_handover(&mut self) -> Option<Handover> {
        let focused = self.focus.focused();
        let shown = focused.filter(|&id| self.arranged.cascade.shows(id));
        Handover::of(&mut self.told.focused, shown)
    }

    /// Whether the rows were told of the focus where it is now.
    pub(crate) fn focus_is_told(&self) -> bool {
        self.told.focused == self.focus.focused()
    }

    /// The hover the rows were not told of yet, told now. A disabled widget is hovered by none.
    pub(crate) fn take_hover_handover(&mut self) -> Option<Handover> {
        let hovered = self.hovered().filter(|&id| !self.is_disabled(id));
        Handover::of(&mut self.told.hovered, hovered)
    }

    /// Whether the arranged frame holds `id` disabled, itself or by an ancestor.
    pub(crate) fn is_disabled(&self, id: WidgetId) -> bool {
        let cascade = &self.arranged.cascade;
        cascade
            .endpoint(id)
            .is_some_and(|at| cascade.entry(at).disabled)
    }

    /// Whether every edge of the frame met a row and nothing a look reads moved.
    pub(crate) fn is_spent(&self) -> bool {
        self.edges.all_met() && !self.levels_moved
    }

    /// Whether `press` is granted to the scope `reader`'s parent sits in.
    pub(crate) fn is_granted(&mut self, press: KeyPress, reader: KeyReader) -> bool {
        if self.scopes.silences(reader.plane) {
            return false;
        }
        let scope = self.scopes.reader(reader.parent, &self.arranged.cascade);
        self.scopes.reaches(press.class(), scope)
    }

    /// Whether a press of `class` is for `owner` itself: its scope is granted it, and the focus is
    /// in it or it is an overlay, which hears keys wherever the focus is. Refused: the grant alone,
    /// which the outermost scope has while nothing is focused, so a field no one entered would
    /// type.
    pub(crate) fn is_granted_to(&self, class: KeyClass, owner: WidgetId) -> bool {
        self.scopes.grants(class, owner)
            && (self.focus_is_in(owner) || self.scopes.is_overlay(owner))
    }

    /// The topmost overlay that takes the keys from what lies under it.
    pub(crate) fn blocking_root(&self) -> Option<WidgetId> {
        self.scopes.blocking_root(&self.arranged.cascade)
    }

    /// The committed text the frame's [`Edge::Text`]s span,
    /// lent out until [`Self::put_typed`].
    pub(crate) fn take_typed(&mut self) -> String {
        self.edges.take_text()
    }

    pub(crate) fn put_typed(&mut self, text: String) {
        self.edges.put_text(text);
    }

    /// Whether the focus is on `id` or in its subtree.
    pub(crate) fn focus_is_in(&self, id: WidgetId) -> bool {
        self.focus.focused() == Some(id) || self.is_focus_within(id)
    }

    /// `at`, a point of the surface, in `id`'s own space from its corner; the corner where the
    /// arranged frame holds no `id`.
    pub(crate) fn local_point(&self, id: WidgetId, at: Vec2) -> Vec2 {
        let Some(place) = self.arranged.cascade.endpoint(id) else {
            return Vec2::ZERO;
        };
        let corner = self.arranged.layout.arranged_rect(place).min;
        pointer_in_widget_space(at, corner, self.arranged.cascade.entry(place).transform)
    }

    /// `travel`, a way on the surface, in `id`'s own space.
    pub(crate) fn local_travel(&self, id: WidgetId, travel: Vec2) -> Vec2 {
        let cascade = &self.arranged.cascade;
        cascade.endpoint(id).map_or(travel, |at| {
            cascade.entry(at).transform.inverse_vector(travel)
        })
    }

    /// The click a key makes of `id`: one, at its center.
    pub(crate) fn click_by_key(&self, id: WidgetId, mods: Modifiers) -> Click {
        let at = self
            .arranged
            .cascade
            .screen_rect(id)
            .map_or(Vec2::ZERO, Rect::center);
        Click {
            count: 1,
            at,
            local: self.local_point(id, at),
            mods,
        }
    }

    /// Route keys by the cascade a pass of this frame left. The frame's first keeps the route the
    /// dispatch gave its keys, though a command moved the focus since.
    pub(crate) fn route_keys(&mut self) {
        self.resolve_scopes();
        self.focus.route_keys();
    }

    /// Start a record pass: snapshot quiescence.
    pub(crate) fn pre_record(&mut self) {
        self.snapshot_frame_quiescent();
        self.hover_read = self.hover_state();
        self.pointer_read = self.pointer.pos;
        self.focus.begin_pass();
    }

    /// Move focus for each unclaimed Tab and Shift+Tab ([`KeyClass::Focus`]), removing those
    /// presses from the key stream, and for arrows, Home and End inside an arrow group
    /// ([`Configure::arrow_focus`](crate::Configure::arrow_focus)) no scope takes. Scopes resolve
    /// again after each move.
    fn traverse_focus(&mut self) {
        let mut i = 0;
        while i < self.edges.presses().len() {
            let press = self.edges.presses()[i];
            let Some(Traversal { domain, to }) = self.traversal(press) else {
                i += 1;
                continue;
            };
            let cascade = &self.arranged.cascade;
            let next = match to {
                TraversalMove::Step(dir) => {
                    cascade.next_tab_stop(domain, self.focus.focused(), dir)
                }
                TraversalMove::End(end) => cascade.tab_stop_at(domain, end),
            };
            if let Some(next) = next {
                self.focus.move_to(Some(next), FocusCause::Keyboard);
                self.levels_moved = true;
            }
            self.edges.spend_press(i);
            self.scopes
                .resolve(self.focus.focused(), &self.arranged.cascade);
        }
    }

    fn traversal(&self, press: KeyPress) -> Option<Traversal> {
        let cascade = &self.arranged.cascade;
        match press.class() {
            KeyClass::Focus if !self.scopes.path_takes(KeyClass::Focus) => {
                let dir = if press.mods.contains(Modifiers::SHIFT) {
                    TabDir::Prev
                } else {
                    TabDir::Next
                };
                Some(Traversal {
                    domain: cascade
                        .tab_domain(self.focus.focused(), self.scopes.blocking_root(cascade)),
                    to: TraversalMove::Step(dir),
                })
            }
            KeyClass::Caret if press.mods == Modifiers::NONE => {
                let focused = self.focus.focused()?;
                // A group under an open menu stands still: the menu has the arrows.
                if self.silenced(cascade.endpoint(focused)?.plane) {
                    return None;
                }
                let group = cascade.arrow_group_of(focused)?;
                let to = match (group.axis, press.key) {
                    (Axis::Y, Key::ArrowDown) | (Axis::X, Key::ArrowRight) => {
                        TraversalMove::Step(TabDir::Next)
                    }
                    (Axis::Y, Key::ArrowUp) | (Axis::X, Key::ArrowLeft) => {
                        TraversalMove::Step(TabDir::Prev)
                    }
                    (_, Key::Home) => TraversalMove::End(TabEnd::First),
                    (_, Key::End) => TraversalMove::End(TabEnd::Last),
                    _ => return None,
                };
                let claimed = self
                    .scopes
                    .path_takes_within(KeyClass::Caret, group.id, cascade);
                (!claimed).then_some(Traversal {
                    domain: TabDomain::Within(group.id),
                    to,
                })
            }
            _ => None,
        }
    }

    /// Move focus to the Tab stop at `end` under `ancestor` at the end of this frame. See
    /// [`Recorder::set_focus_within`](crate::widget::Recorder::set_focus_within).
    pub(crate) const fn set_focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.focus.enter_within(FocusEntry {
            within: ancestor,
            end,
            cause: FocusCause::Program,
        });
    }

    /// [`Self::set_focus_within`] for a key a widget read as a move of focus.
    pub(crate) const fn enter_focus_by_key(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.focus.enter_within(FocusEntry {
            within: ancestor,
            end,
            cause: FocusCause::Keyboard,
        });
    }

    /// [`Self::set_focus`] for a key a widget read as a move of focus.
    pub(crate) const fn move_focus_by_key(&mut self, id: WidgetId) {
        self.focus.move_to(Some(id), FocusCause::Keyboard);
    }

    /// See [`Focus::acted_by_key`].
    pub(crate) const fn acted_by_key(&mut self) {
        self.levels_moved = true;
        self.focus.acted_by_key();
    }

    /// Currently focused widget id, or `None`. See [`Window::focused`](crate::Window::focused).
    #[inline]
    pub(crate) const fn focus(&self) -> Option<WidgetId> {
        self.focus.focused()
    }

    /// The composition, while the widget it arrived for still holds focus; a move this frame hides
    /// it, and [`Self::settle`] retires it.
    pub(crate) fn ime_preedit(&self) -> Option<ImePreedit<'_>> {
        self.ime.shown_to(self.focus.focused())
    }

    #[inline]
    pub(crate) const fn focus_visible(&self) -> bool {
        self.focus.visible()
    }

    /// Currently held modifier keys, and a watch of them. See
    /// [`Recorder::modifiers`](crate::widget::Recorder::modifiers).
    #[inline]
    pub(crate) const fn modifiers(&mut self) -> Modifiers {
        self.watch_keyboard(KeyboardWake::MODIFIER);
        self.keyboard.modifiers
    }

    /// [`Self::modifiers`] with no watch. See [`Recorder::peek_modifiers`](crate::widget::Recorder::peek_modifiers).
    #[inline]
    pub(crate) const fn peek_modifiers(&self) -> Modifiers {
        self.keyboard.modifiers
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface, and a watch of
    /// it. See [`Recorder::pointer_pos`](crate::widget::Recorder::pointer_pos).
    #[inline]
    pub(crate) const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.watch_pointer(PointerWake::MOVE);
        self.pointer.pos
    }

    /// [`Self::pointer_pos`] with no watch. See
    /// [`Recorder::peek_pointer_pos`](crate::widget::Recorder::peek_pointer_pos).
    #[inline]
    pub(crate) const fn peek_pointer_pos(&self) -> Option<Vec2> {
        self.pointer.pos
    }

    /// The widget the pointer hovers, under every button's capture ([`Pointer::hovered`]).
    #[inline]
    pub(crate) fn hovered(&self) -> Option<WidgetId> {
        self.pointer.hovered(&self.arranged.cascade)
    }

    /// What [`Recorder::drop_target`](crate::widget::Recorder::drop_target) reads.
    #[inline]
    pub(crate) const fn drop_target(&self) -> Option<WidgetId> {
        self.pointer.drop_target()
    }

    fn hover_state(&self) -> HoverState {
        HoverState {
            hovered: self.hovered(),
            drop_target: self.drop_target(),
        }
    }

    #[inline]
    pub(crate) const fn input_policy(&self) -> InputPolicy {
        self.input_policy
    }

    #[inline]
    pub(crate) const fn set_input_policy(&mut self, policy: InputPolicy) {
        self.input_policy = policy;
    }

    #[inline]
    pub(crate) const fn signal_since_last_frame(&self) -> InputSignal {
        self.signal_since_last_frame
    }

    /// Move keyboard focus to `id` now. See [`Recorder::set_focus`](crate::widget::Recorder::set_focus).
    #[inline]
    pub(crate) const fn set_focus(&mut self, id: WidgetId) {
        self.move_focus(Some(id));
    }

    /// Leave nothing focused. See [`Recorder::clear_focus`](crate::widget::Recorder::clear_focus).
    #[inline]
    pub(crate) const fn clear_focus(&mut self) {
        self.move_focus(None);
    }

    /// Move focus. Does not re-route this pass; see [`Scopes`].
    const fn move_focus(&mut self, id: Option<WidgetId>) {
        self.focus.move_to(id, FocusCause::Program);
    }

    pub(crate) const fn watch_pointer(&mut self, flags: PointerWake) {
        self.watches.pointer_mask.insert(flags);
    }

    /// Declare interest in off-focus keyboard categories, as
    /// [`Recorder::keyboard_events`](crate::widget::Recorder::keyboard_events) does.
    #[inline]
    pub(crate) const fn watch_keyboard(&mut self, flags: KeyboardWake) {
        self.watches.keyboard_mask.insert(flags);
    }

    /// Wake for a press or a release of `key`, whatever the modifiers.
    pub(crate) fn watch_key(&mut self, key: Key) {
        self.watches.watch_key(key);
    }

    pub(crate) fn watch_shortcut(&mut self, shortcut: Shortcut) {
        self.watches.watch_shortcut(shortcut);
    }

    /// The raw keyboard stream as seen from `reader`'s plane; plane-gated only, to keep arrival
    /// order.
    pub(crate) fn keyboard_events_at(&self, reader: Plane) -> &[KeyPress] {
        if self.silenced(reader) {
            return &[];
        }
        self.edges.presses()
    }

    /// Whether a row recorded on `plane` hears what no scope routes.
    pub(crate) fn hears(&self, plane: Plane) -> bool {
        !self.silenced(plane)
    }

    /// Whether an overlay's scope cuts `reader`'s plane off (strictly below, so its own body keeps
    /// reading).
    fn silenced(&self, reader: Plane) -> bool {
        self.scopes.silences(reader)
    }

    /// The pointer watch stream as seen from `reader`'s plane, gated like `keyboard_events`.
    /// Watches bypass hit-testing, so a `Main`-layer `SCROLL` watcher would otherwise keep
    /// receiving events under a modal.
    pub(crate) fn pointer_events_at(&self, reader: Plane) -> &[PointerEvent] {
        if self.silenced(reader) {
            return &[];
        }
        &self.pointer.events
    }

    /// Whether `shortcut` was pressed and granted to the scope `reader`'s parent sits in.
    pub(crate) fn shortcut_pressed_at(&mut self, reader: KeyReader, shortcut: Shortcut) -> bool {
        self.watches.watch_shortcut(shortcut);
        self.granted_presses(reader)
            .any(|press| shortcut.matches(press))
    }

    /// Whether `key` was pressed, whatever the modifiers, and granted to the scope `reader`'s
    /// parent sits in.
    pub(crate) fn key_pressed_at(&mut self, reader: KeyReader, key: Key) -> bool {
        self.watches.watch_key(key);
        self.granted_presses(reader)
            .any(|press| press.key.same_key(key))
    }

    /// Whether a key of `class` went down this frame, whatever its key and modifiers, and is
    /// granted to the scope `reader`'s parent sits in. An OS repeat is no strike: a held key
    /// activates once, though the scope still takes its repeats. Watches nothing, as its reader is
    /// focused.
    pub(crate) fn class_struck_at(&mut self, reader: KeyReader, class: KeyClass) -> bool {
        self.granted_presses(reader)
            .any(|press| !press.repeat && press.class() == class)
    }

    /// This frame's presses granted to the scope `reader`'s parent sits in, in arrival order.
    fn granted_presses(&mut self, reader: KeyReader) -> impl Iterator<Item = KeyPress> {
        let presses: &[KeyPress] = if self.scopes.silences(reader.plane) {
            &[]
        } else {
            self.edges.presses()
        };
        let scope = if presses.is_empty() {
            None
        } else {
            self.scopes.reader(reader.parent, &self.arranged.cascade)
        };
        let scopes = &self.scopes;
        presses
            .iter()
            .copied()
            .filter(move |press| scopes.reaches(press.class(), scope))
    }

    /// Whether `key` is down now, whatever the modifiers. A fact of the keyboard, as the
    /// modifiers are, so not routed.
    pub(crate) fn key_held(&mut self, key: Key) -> bool {
        self.watches.watch_key(key);
        self.keyboard.is_held(key)
    }

    /// Whether a button that went down on `id` is held.
    pub(crate) fn is_pressed(&self, id: WidgetId) -> bool {
        PointerButton::ALL
            .iter()
            .any(|&button| self.pointer.capture(button).pressed_on() == Some(id))
    }

    /// Whether a key is down, or a button pressed on a widget.
    pub(crate) fn is_held(&self) -> bool {
        self.keyboard.holds_any() || self.pointer.any_press()
    }

    /// Whether `key` came up this frame, or was held when the surface lost the keyboard.
    pub(crate) fn key_released(&mut self, key: Key) -> bool {
        self.watches.watch_key(key);
        self.keyboard.was_released(key)
    }

    /// Every edge the pointer produced this frame, in order. A widget the arranged frame holds
    /// disabled has none: the press still latched on it, so nothing behind it takes the input.
    #[inline]
    pub(crate) fn pointer_actions(&self) -> impl Iterator<Item = PointerAction> + '_ {
        self.edges
            .actions()
            .filter(|action| !self.is_disabled(action.id))
    }

    /// Push a pointer event; returns whether it should wake the next frame. An off-surface press
    /// wakes even with no `pos`, but the event is pushed only when there is a position.
    fn push_pointer_event(
        &mut self,
        sense: PointerWake,
        pos: Option<Vec2>,
        make: impl FnOnce(Vec2) -> PointerEvent,
    ) -> bool {
        if !self.watches.pointer_mask.contains(sense) {
            return false;
        }
        if let Some(pos) = pos {
            let event = make(pos);
            self.pointer.events.push(event);
            self.edges.push_watched(event);
        }
        true
    }

    /// Push `Leave`, which belongs to no single watch class and carries no position.
    fn push_unclassed(&mut self, event: PointerEvent) -> bool {
        if self.watches.pointer_mask.is_empty() {
            return false;
        }
        self.pointer.events.push(event);
        self.edges.push_watched(event);
        true
    }

    /// Accumulate one scroll delta on the current targets and wake watchers.
    fn on_scroll(&mut self, wheel: WheelDelta) -> bool {
        let mut delivered = false;
        for share in self
            .pointer
            .targets
            .scroll
            .route(wheel)
            .into_iter()
            .flatten()
        {
            let delta = self.pointer.delta_mut(share.target);
            delta.wheel += share.delta;
            if let Some(around) = self.around_pointer() {
                let turned = ScrollDelta {
                    wheel: share.delta,
                    ..ScrollDelta::NONE
                };
                self.edges.add_scroll(share.target, turned, around);
            }
            delivered = true;
        }
        let watched = self.push_positioned(PointerWake::SCROLL, |pos| PointerEvent::Scroll {
            pos,
            delta: wheel,
        });
        if delivered || watched {
            self.queue.note_delta();
        }
        delivered || watched
    }

    /// Push for position-routed events (scroll, pinch); they wake only with a pointer on the
    /// surface.
    fn push_positioned(
        &mut self,
        wake: PointerWake,
        make: impl FnOnce(Vec2) -> PointerEvent,
    ) -> bool {
        self.pointer.pos.is_some() && self.push_pointer_event(wake, self.pointer.pos, make)
    }

    /// Feed a palantir-native input event, hit-tested against this frame's latest cascade.
    /// `now` is the arrival time on the host's clock.
    pub(crate) fn on_input(
        &mut self,
        event: InputEvent<'_>,
        rules: PressRules,
        now: Duration,
    ) -> InputDelta {
        if !event.is_valid() {
            return InputDelta::default();
        }
        let crossed = self.queue.note_arrival(&event, self.pointer.pos);
        if self.queue.is_empty() {
            if self.ready(&event) {
                return self.apply(event, rules, now);
            }
            self.wait_out_lost_release(&event);
        }
        if self.queue.is_full() {
            while let Some(held) = self.queue.front() {
                self.queue.pop_front();
                self.cut_lost_release(&held.event);
                self.apply_held(held, rules);
            }
            self.cut_lost_release(&event);
            self.apply(event, rules, now);
        } else {
            self.queue.defer(event, now, crossed);
        }
        InputDelta {
            repaint_requested: true,
        }
    }

    /// Where `event` shows a lost release, cut that gesture off. A flush does so as it applies
    /// `event` ([`InputQueue::is_full`]), so the cut and the press share a frame.
    fn cut_lost_release(&mut self, event: &InputEvent<'_>) {
        if let Some(button) = self.lost_release(event) {
            let ended = self.cut_gesture(button);
            self.raise(ended);
        }
    }

    /// The button whose release `event` shows was lost: a press of a button still held.
    const fn lost_release(&self, event: &InputEvent<'_>) -> Option<PointerButton> {
        match *event {
            InputEvent::PointerPressed { button, .. }
                if self.pointer.capture(button).is_pressed() =>
            {
                Some(button)
            }
            _ => None,
        }
    }

    /// End `button`'s held press, if any, as a cut-off gesture, not as a release that hit-tests a
    /// click nobody made; its end is an edge of the frame it lands in.
    fn cut_gesture(&mut self, button: PointerButton) -> bool {
        let Some(release) = self.pointer.capture_mut(button).abandon_press() else {
            return false;
        };
        self.end_gesture(button, release);
        true
    }

    /// `button`'s press ended now, as `release` says.
    fn end_gesture(&mut self, button: PointerButton, release: Release) {
        self.push_release(button, release);
        self.note_release(button, release.kind);
    }

    fn push_release(&mut self, button: PointerButton, release: Release) {
        self.edges.push_step(PointerStep {
            id: release.target,
            button,
            kind: release.step(),
            around: PointerAround {
                at: release.at,
                over: self.pointer.drop_target(),
                mods: self.keyboard.modifiers,
            },
        });
    }

    /// The input around the pointer now; `None` off the surface.
    fn around_pointer(&self) -> Option<PointerAround> {
        Some(PointerAround {
            at: self.pointer.pos?,
            over: self.pointer.drop_target(),
            mods: self.keyboard.modifiers,
        })
    }

    /// `button`'s press ended this frame as `kind`.
    const fn note_release(&mut self, button: PointerButton, kind: ReleaseKind) {
        self.queue.note_capture(button);
        if kind.is_action() {
            self.queue.note_action();
        }
    }

    /// [`Self::cut_lost_release`] for an `event` [`Self::ready`] refused, as soon as a cancel may
    /// land, so the frame before the one `event` waits for sees the gesture's end.
    fn wait_out_lost_release(&mut self, event: &InputEvent<'_>) {
        if self
            .lost_release(event)
            .is_some_and(|button| self.queue.admits(&InputEvent::PointerCanceled(button)))
        {
            self.cut_lost_release(event);
        }
    }

    fn apply_held(&mut self, held: HeldEvent, rules: PressRules) {
        // Out for the call: `apply` holds no event, so it writes no text.
        let text = mem::take(&mut self.queue.text);
        let event = held.event.with_text(&text[held.text.range()]);
        self.apply(event, rules, held.at);
        self.queue.text = text;
    }

    /// Whether `event` applies this frame (see [`InputQueue`]): the queue admits it, the window has
    /// shown a frame for it to land on, and it is no press after a lost release, which waits a frame
    /// so its gesture's end is seen. Where the pointer is and the modifiers held need no frame.
    fn ready(&self, event: &InputEvent<'_>) -> bool {
        let lands = self.arranged.cascade.key.is_some()
            || matches!(
                event,
                InputEvent::PointerMoved(_)
                    | InputEvent::PointerLeft
                    | InputEvent::ModifiersChanged(_)
            );
        lands && self.queue.admits(event) && self.lost_release(event).is_none()
    }

    /// Admit the events the queue held for the frame starting now, a frame's worth, in order.
    /// Returns whether input owes the next frame.
    pub(crate) fn admit_held(&mut self, rules: PressRules) -> bool {
        self.queue.next_frame();
        // An eviction's release edge (see `settle`) belongs to the frame starting now, so that
        // button's next change waits a frame, as after any release.
        for button in PointerButton::ALL {
            if let Some(kind) = self.pointer.capture(button).ended() {
                self.note_release(button, kind);
            }
        }
        while let Some(held) = self.queue.front() {
            if !self.ready(&held.event) {
                self.wait_out_lost_release(&held.event);
                break;
            }
            self.queue.pop_front();
            self.apply_held(held, rules);
        }
        self.signal_since_last_frame >= self.input_policy.record_threshold()
            || !self.queue.is_empty()
    }

    /// Apply `event`, which the queue admitted, and say whether it asks for a frame.
    fn apply(&mut self, event: InputEvent<'_>, rules: PressRules, now: Duration) -> InputDelta {
        // Past the screen above the event is at least `Inert`, enough to force a record under
        // `InputPolicy::Always`.
        self.signal_since_last_frame.raise(InputSignal::Inert);
        // A key is an edge alone, unless the record reads whether it is down.
        let moves_level = match event {
            InputEvent::KeyDown { key, .. } | InputEvent::KeyUp { key } => {
                self.watches.watches_key(key)
            }
            InputEvent::ImeCommit(_) => false,
            _ => true,
        };
        let repaint = match event {
            InputEvent::PointerMoved(p) => self.on_pointer_moved(p),
            InputEvent::PointerLeft => self.on_pointer_left(),
            InputEvent::PointerPressed { button, kind } => {
                self.on_pointer_pressed(button, kind, rules, now)
            }
            InputEvent::PointerReleased(button) => self.on_pointer_released(button),
            InputEvent::PointerCanceled(button) => self.cut_gesture(button),
            InputEvent::Scroll(wheel) => self.on_scroll(wheel),
            InputEvent::Pinch(factor) => self.on_pinch(factor),
            InputEvent::KeyDown {
                key,
                repeat,
                physical,
                text,
            } => self.on_key_down(KeyPress {
                key,
                mods: self.keyboard.modifiers,
                repeat,
                physical,
                text,
                pointer: self.pointer.pos,
            }),
            InputEvent::ImeCommit(text) => self.on_ime_commit(text),
            InputEvent::ImePreedit(preedit) => {
                let idle = self.ime_preedit().is_none();
                self.ime.compose(preedit, self.focus.focused());
                if idle && self.ime_preedit().is_some() {
                    self.edges.push_compose();
                    self.queue.note_text();
                }
                self.ime.owner.is_some()
            }
            InputEvent::KeyUp { key } => {
                let watched = self.keyboard.release(key, &self.watches);
                if watched {
                    self.edges.push_key_up(key);
                }
                watched
            }
            InputEvent::SurfaceFocusLost => self.on_surface_focus_lost(),
            InputEvent::ModifiersChanged(m) => {
                let changed = mem::replace(&mut self.keyboard.modifiers, m) != m;
                let drags = changed && self.restate_drags();
                drags || self.watches.keyboard_mask.contains(KeyboardWake::MODIFIER)
            }
        };
        self.raise(repaint);
        self.levels_moved |= repaint && moves_level;
        InputDelta {
            repaint_requested: repaint,
        }
    }

    fn raise(&mut self, repaint: bool) {
        if repaint {
            self.signal_since_last_frame.raise(InputSignal::Repaint);
        }
    }

    fn on_pointer_moved(&mut self, p: Vec2) -> bool {
        let prev = self.pointer.targets;
        let motions = self.pointer.move_to(p);
        self.refresh_pointer_targets();
        for button in PointerButton::ALL {
            let phase = match motions[button.idx()] {
                PressMotion::Still => continue,
                PressMotion::Latched => {
                    self.queue.note_capture(button);
                    DragPhase::Started
                }
                PressMotion::Traveled => {
                    self.queue.note_travel(button);
                    DragPhase::Moved
                }
            };
            self.push_drag(button, phase);
        }
        let move_watched = self.push_pointer_event(PointerWake::MOVE, Some(p), PointerEvent::Moved);
        self.pointer.targets != prev || self.pointer.any_press() || move_watched
    }

    /// Keep the edge of `button`'s drag, which stands where the pointer is.
    fn push_drag(&mut self, button: PointerButton, phase: DragPhase) {
        let cap = self.pointer.capture(button);
        if let (Some(id), Some(travel), Some(around)) =
            (cap.pressed_on(), cap.travel(), self.around_pointer())
        {
            self.edges.push_step(PointerStep {
                id,
                button,
                kind: StepKind::Dragged { phase, travel },
                around,
            });
        }
    }

    /// Tell each drag how it stands, as a step of its own, and say whether one did.
    fn restate_drags(&mut self) -> bool {
        let mut any = false;
        for button in PointerButton::ALL {
            if self.pointer.capture(button).is_dragging() {
                self.push_drag(button, DragPhase::Moved);
                any = true;
            }
        }
        any
    }

    /// Tell the watchers of the pointer's moves its place in the px of a new scale, as an edge of the
    /// frame that follows.
    fn push_restated_place(&mut self) {
        if let Some(pos) = self.pointer.pos
            && self.watches.pointer_mask.contains(PointerWake::MOVE)
        {
            self.edges.push_watched(PointerEvent::Moved(pos));
        }
    }

    fn on_pointer_left(&mut self) -> bool {
        let observable = self.pointer.targets.any() || self.pointer.any_press();
        self.pointer.pos = None;
        self.refresh_pointer_targets();
        let pointer_watched = self.push_unclassed(PointerEvent::Left);
        observable || pointer_watched
    }

    fn on_pointer_pressed(
        &mut self,
        button: PointerButton,
        kind: PointerKind,
        rules: PressRules,
        now: Duration,
    ) -> bool {
        let pointer_pos = self.pointer.pos;
        let targets = pointer_pos.map(|p| self.arranged.cascade.hit_test_press(p));
        let hit = targets.and_then(|t| t.click);
        let buttons_watched = self.push_pointer_event(PointerWake::BUTTONS, pointer_pos, |pos| {
            PointerEvent::Pressed { pos, button }
        });
        for (idx, cap) in self.pointer.captures.iter_mut().enumerate() {
            if idx != button.idx() {
                cap.break_run();
            }
        }
        let cap = self.pointer.capture_mut(button);
        debug_assert!(
            !cap.is_pressed(),
            "a press of a held button ends the lost capture before it applies",
        );
        match hit.zip(pointer_pos) {
            Some((target, pos)) => {
                let step = cap.begin_press(target, pos, kind, now, rules.double_click);
                self.edges.push_step(PointerStep {
                    id: target.id,
                    button,
                    kind: step,
                    around: PointerAround {
                        at: pos,
                        over: self.pointer.drop_target(),
                        mods: self.keyboard.modifiers,
                    },
                });
                self.queue.note_capture(button);
            }
            None => cap.break_run(),
        }
        if buttons_watched {
            self.queue.note_delta();
        }
        // Focus updates on the left button only, via a separate hit test (focusability is
        // independent of clickability).
        let focus_shown = if button == PointerButton::Left {
            let next = match (targets.and_then(|t| t.focus), rules.focus_policy) {
                (Some(id), _) => Some(id),
                (None, FocusPolicy::ClearOnMiss) => None,
                (None, FocusPolicy::PreserveOnMiss) => self.focus.focused(),
            };
            self.focus
                .press(next, hit.map(|target| target.id), &self.arranged.cascade)
        } else {
            self.focus.hide_ring()
        };
        // A press on inert surface is a no-op, so `OnDelta` stays on the paint-anim path.
        hit.is_some() || focus_shown || buttons_watched
    }

    fn on_pointer_released(&mut self, button: PointerButton) -> bool {
        let pointer_pos = self.pointer.pos;
        let cascade = &self.arranged.cascade;
        let release = self
            .pointer
            .capture_mut(button)
            .release_on(|| Some(cascade.hit_test_press(pointer_pos?).click?.id));
        if let Some(release) = release {
            self.end_gesture(button, release);
        }
        let buttons_watched = self.push_pointer_event(PointerWake::BUTTONS, pointer_pos, |pos| {
            PointerEvent::Released { pos, button }
        });
        if buttons_watched {
            self.queue.note_delta();
        }
        release.is_some() || buttons_watched
    }

    fn on_pinch(&mut self, factor: ZoomFactor) -> bool {
        let target = self.pointer.targets.pinch;
        if let Some(target) = target {
            let delta = self.pointer.delta_mut(target);
            delta.zoom = delta.zoom.combine(factor);
            if let Some(around) = self.around_pointer() {
                let pinched = ScrollDelta {
                    zoom: factor,
                    ..ScrollDelta::NONE
                };
                self.edges.add_scroll(target, pinched, around);
            }
        }
        let watched = self.push_positioned(PointerWake::PINCH, |pos| PointerEvent::Pinch {
            pos,
            factor,
        });
        if target.is_some() || watched {
            self.queue.note_delta();
        }
        target.is_some() || watched
    }

    fn on_key_down(&mut self, press: KeyPress) -> bool {
        let KeyPress {
            key,
            repeat,
            physical,
            text,
            ..
        } = press;
        // Held whether or not anyone reads the press: a later frame may ask.
        self.keyboard.hold(HeldKey { key, physical }, repeat);
        // Wake when a focused widget would consume the key, a chord watcher asked for it, or a
        // `KeyboardWake::KEY` watcher records raw keys. A bare modifier wakes only a watcher that
        // asked, as widgets get modifier state via `ModifiersChanged`.
        let bare_modifier = input_queue::is_bare_modifier(key, text);
        let class = press.class();
        let traverses = class == KeyClass::Focus && self.arranged.cascade.has_tab_stop();
        let observable = (self.focus.focused().is_some() && !bare_modifier)
            || traverses
            || self.watches.matches_press(press)
            || self.watches.keyboard_mask.contains(KeyboardWake::KEY);
        if observable {
            self.edges.push_press(press);
            let acts = !press.types_text()
                || class == KeyClass::Space && {
                    self.scopes
                        .resolve(self.focus.focused(), &self.arranged.cascade);
                    self.scopes.space_acts()
                };
            let role = if acts {
                KeyRole::Commands
            } else {
                KeyRole::Types
            };
            self.queue.note_key(press, role);
        }
        observable
    }

    /// Committed text, typed in place among the presses; the composition it replaces ends.
    fn on_ime_commit(&mut self, text: &str) -> bool {
        self.ime.end();
        let observable = self.focus.focused().is_some();
        if observable {
            self.edges.type_text(text);
            self.queue.note_text();
        }
        observable
    }

    fn on_surface_focus_lost(&mut self) -> bool {
        // The platform stops reporting modifiers while another surface is focused, so a
        // stale value is not observable.
        let mut repaint = self.keyboard.modifiers != Modifiers::NONE || !self.ime.text.is_empty();
        let released = self.keyboard.lose_surface(&self.watches);
        repaint |= !released.is_empty();
        for &key in released {
            self.edges.push_key_up(key);
        }
        for button in PointerButton::ALL {
            repaint |= self.cut_gesture(button);
        }
        // The input method's composition belongs to the surface that had the keyboard.
        self.ime.retire();
        repaint
    }

    /// Whether the record itself reads an edge the app acts on, so an earlier widget of the pass may
    /// show what was before it, and the frame records again.
    pub(crate) fn settles(&self) -> bool {
        self.edges.settles()
    }

    /// Clear this frame's edges and signals without touching cascade-dependent state, so a
    /// second pass sees no click fire twice.
    pub(crate) fn clear_edges(&mut self) {
        self.pointer.end_frame();
        self.keyboard.end_frame();
        self.edges.clear();
        self.signal_since_last_frame = InputSignal::None;
        self.levels_moved = false;
    }

    /// Re-resolve what the pointer hits. Also routes the held pointer after cold-start warmup,
    /// whose events hit an empty cascade.
    pub(crate) fn refresh_pointer_targets(&mut self) {
        self.pointer.retarget(&self.arranged.cascade);
    }

    /// The scale the arranged layout and every position kept here are in; `None` before the first
    /// layout.
    pub(crate) fn arranged_scale(&self) -> Option<f32> {
        Some(self.arranged.cascade.key?.scale_factor())
    }

    /// The arranged layout went from `from` to `to` physical px a logical one: say every position
    /// kept in logical px again in the new ones, as the pointer stands still on the surface.
    /// Refused: a move fed before the frame, which reads a new point against the old layout and
    /// turns a still press into a drag.
    pub(crate) fn restate_scale(&mut self, from: f32, to: f32) {
        let ratio = from / to;
        self.pointer.restate(ratio);
        self.queue.restate(ratio);
    }

    /// Once-per-frame close-out after the final record pass: recompute hover, drop transient flags,
    /// cut a press on a widget that left the tree or shows no more, as focus drops it. Returns
    /// whether the pointer now stands otherwise than that pass read it: over another widget or, in a
    /// drag, another drop target, as its own layout moved what lies under it; or, for a watcher of
    /// its moves or a held press, at another place, as a new scale says it.
    #[must_use]
    pub(crate) fn settle(&mut self) -> bool {
        self.clear_edges();
        // `modifiers` persists: a held shift must stay `true` across frames.
        //
        // The cut ends a capture through the same call a release does; dropping the press alone
        // would skip `DragState::Cut`, losing the commit of `Slider` and `DragValue`.
        for button in PointerButton::ALL {
            let cap = self.pointer.capture_mut(button);
            let vanished = cap
                .pressed_on()
                .is_some_and(|target| !self.arranged.cascade.shows(target));
            if vanished && let Some(release) = cap.abandon_press() {
                // The release edge belongs to the next frame; raise the signal so it records
                // instead of dropping the edge.
                self.push_release(button, release);
                self.signal_since_last_frame.raise(InputSignal::Repaint);
            }
        }
        if self.focus.reconcile(&self.arranged.cascade) {
            // The next frame records against the new focus (ring, scope path), so it must not
            // repaint the retained tree.
            self.signal_since_last_frame.raise(InputSignal::Repaint);
        }
        // A composition hidden by a focus move would come back when focus does.
        if self.ime.owner != self.focus.focused() {
            self.ime.retire();
        }
        self.refresh_pointer_targets();
        let place_read =
            self.watches.pointer_mask.contains(PointerWake::MOVE) || self.pointer.any_press();
        let restated = place_read && self.pointer.pos != self.pointer_read;
        if restated {
            self.push_restated_place();
        }
        // A drag tells its drop target with each step, so one that a layout moved is a step.
        if restated || self.drop_target() != self.hover_read.drop_target {
            self.restate_drags();
        }
        restated || self.hover_state() != self.hover_read
    }

    /// True when focus sits on `ancestor` or in its subtree, per the arranged frame.
    #[inline]
    pub(crate) fn is_focus_within(&self, ancestor: WidgetId) -> bool {
        self.focus
            .focused()
            .is_some_and(|focused| self.arranged.cascade.is_within(focused, ancestor))
    }

    /// See [`Focus::returns_into`].
    #[inline]
    pub(crate) fn focus_returns_into(&self, ancestor: WidgetId) -> bool {
        self.focus.returns_into(ancestor, &self.arranged.cascade)
    }

    /// See [`Focus::holds_keys`].
    #[inline]
    pub(crate) fn holds_keys(&self, id: WidgetId) -> bool {
        self.focus.holds_keys(id, &self.arranged.cascade)
    }

    /// True when the pointer's hover target is `ancestor` or in its subtree, per the arranged
    /// frame.
    #[inline]
    pub(crate) fn is_hover_within(&self, ancestor: WidgetId) -> bool {
        self.hovered()
            .is_some_and(|hovered| self.arranged.cascade.is_within(hovered, ancestor))
    }

    /// True when the drop target is `ancestor` or in its subtree, per the arranged frame.
    #[inline]
    pub(crate) fn is_drop_within(&self, ancestor: WidgetId) -> bool {
        self.drop_target()
            .is_some_and(|target| self.arranged.cascade.is_within(target, ancestor))
    }

    fn scroll_delta_for(&self, id: WidgetId) -> ScrollDelta {
        self.pointer.delta(id).copied().unwrap_or_default()
    }

    /// Snapshot into [`Self::frame_quiescent`] whether any widget can hold non-default interaction
    /// state. `focused` is excluded because [`crate::widget::Recorder::set_focus`] can set it mid-record. The
    /// pointer test covers the routed targets, so the fast path opens only while the pointer is
    /// off the surface.
    fn snapshot_frame_quiescent(&mut self) {
        debug_assert!(
            self.pointer.pos.is_some() || !self.pointer.targets.any(),
            "a routed target outlived the pointer, so `pointer_pos.is_none()` \
             no longer answers for it",
        );
        self.frame_quiescent = self.pointer.pos.is_none()
            && self.pointer.target_deltas.is_empty()
            && self
                .pointer
                .captures
                .iter()
                .all(|c| !c.is_pressed() && c.ended().is_none());
    }

    /// `id`'s response, where the arranged frame holds it, which the reading pass resolved at
    /// `resolved_at` ([`Cascade::endpoint_at`](crate::cascade::Cascade::endpoint_at)).
    pub(crate) fn response(&self, id: WidgetId, resolved_at: usize) -> Response {
        let at = self.arranged.cascade.endpoint_at(id, resolved_at);
        // Geometry half, needed every frame. `entries` is AoS so the fields share a cache line.
        let entry = at.map(|at| *self.arranged.cascade.entry(at));
        let rect = entry.map(|e| e.rect);
        let layout_rect = at.map(|at| self.arranged.layout.arranged_rect(at));
        let transform = entry.map_or(TranslateScale::IDENTITY, |e| e.transform);
        // Cascade flattens parent-disabled into each entry: effective ancestor-or-self disabled,
        // one frame stale.
        let disabled = entry.is_some_and(|e| e.disabled);

        // Built once so a new field cannot be filled on one path and defaulted on the other.
        // `focused` is read live since `set_focus` can run after `frame_quiescent`.
        let mut state = Response {
            rect,
            layout_rect,
            transform,
            disabled,
            focused: self.focus.focused() == Some(id),
            ..Response::idle(id)
        };

        // On a quiescent frame every remaining field is default; skip the capture scan and
        // scroll/zoom lookups.
        if self.frame_quiescent {
            return state;
        }

        state.pointer_over = self.pointer.hovers(id, &self.arranged.cascade);

        for button in PointerButton::ALL {
            *state.button_mut(button) = self.pointer.capture(button).button_state(id, transform);
        }

        state.scroll = self.scroll_delta_for(id);
        state.pointer_local = self
            .pointer
            .pos
            .zip(layout_rect)
            .map(|(pointer, layout)| pointer_in_widget_space(pointer, layout.min, transform));

        state
    }
}

/// Read by a harness to know what it already fed.
impl Input {
    /// Whether input waits for a later frame (one change of a kind per frame).
    pub(crate) const fn has_held_input(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The modifier set once every held event has landed; the live `modifiers` lags what a
    /// feeder already sent.
    pub(crate) fn modifiers_after_held_input(&self) -> Modifiers {
        self.queue
            .last_held_modifiers()
            .unwrap_or(self.keyboard.modifiers)
    }

    /// The pointer's position once every held event has landed, where a press sent now goes down.
    pub(crate) fn pointer_pos_after_held_input(&self) -> Option<Vec2> {
        self.queue.pointer_pos_after(self.pointer.pos)
    }

    /// How many more events may wait before the queue flushes ([`InputQueue::is_full`]).
    pub(crate) fn held_input_room(&self) -> usize {
        self.queue.room()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::cascade_key::CascadeKey;
    use crate::input::Input;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::scroll_targets::ScrollTargets;

    /// Routing state the widget suites assert on.
    impl Input {
        /// The input of a window that has shown an empty frame, so an event lands as it comes.
        pub(crate) fn shown() -> Self {
            let mut input = Self::new();
            input.arranged.cascade.key = Some(CascadeKey::default());
            input
        }

        pub(crate) const fn scroll_targets(&self) -> ScrollTargets {
            self.pointer.targets.scroll
        }

        pub(crate) const fn pinch_target(&self) -> Option<WidgetId> {
            self.pointer.targets.pinch
        }
    }
}

#[cfg(test)]
mod tests;
