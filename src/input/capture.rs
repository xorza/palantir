//! The per-button press-capture state machine: what a press latched onto, whether it became a
//! drag, how it ended, and how presses chain into double- and triple-click runs.
//!
//! Kept together because the invariants hold across the set: a capture always has a press origin,
//! a drag latch always has a capture, click and drag-stop never coexist, and the run tracker never
//! half-exists.

use crate::cascade::PressTarget;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::pointer_button_phase::PointerButtonPhase;
use crate::primitives::input::interaction::pointer_button_state::PointerButtonState;
use crate::primitives::input::interaction::pointer_edge::PointerEdge;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use glam::Vec2;
use std::time::Duration;

/// A mouse's travel (logical px) from the press origin before a gesture latches as a drag on a
/// widget that senses one; the release then emits no click.
pub(crate) const DRAG_THRESHOLD: f32 = 4.0;

/// [`DRAG_THRESHOLD`] of a finger, which rolls and slips as it taps, as Flutter's
/// [`kTouchSlop`](https://api.flutter.dev/flutter/gestures/kTouchSlop-constant.html).
const TOUCH_DRAG_THRESHOLD: f32 = 18.0;

/// Maximum interval between two clicks on the same widget for a double-click when no platform
/// setting is read: the Windows and macOS default, and what a host with no desktop keeps, so a
/// test repeats. The winit host reads the platform's own setting in its place.
pub const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// A mouse's maximum travel (logical px) between two clicks for a double-click. Held fixed: macOS
/// and Wayland have no setting for it, Windows a rectangle in physical pixels (`SM_CXDOUBLECLK`),
/// and X11's XSETTINGS `Net/DoubleClickDistance`. [`TextEdit`](crate::TextEdit)'s word and
/// all-selection read the run it bounds rather than keeping a radius of their own.
pub const DOUBLE_CLICK_RADIUS: f32 = 5.0;

/// [`DOUBLE_CLICK_RADIUS`] of a finger, which lifts and lands again without looking, as Flutter's
/// [`kDoubleTapSlop`](https://api.flutter.dev/flutter/gestures/kDoubleTapSlop-constant.html).
const TOUCH_DOUBLE_TAP_RADIUS: f32 = 100.0;

impl PointerKind {
    /// How far a press of this kind travels before it is a drag, logical px.
    pub(crate) const fn drag_threshold(self) -> f32 {
        match self {
            Self::Mouse => DRAG_THRESHOLD,
            Self::Touch => TOUCH_DRAG_THRESHOLD,
        }
    }

    /// Whether a press of this kind that traveled `travel` is a drag.
    pub(super) fn is_drag(self, travel: Vec2) -> bool {
        let threshold = self.drag_threshold();
        travel.length_squared() >= threshold * threshold
    }

    /// How far apart two presses of this kind land and still chain into one run, logical px.
    const fn double_click_radius(self) -> f32 {
        match self {
            Self::Mouse => DOUBLE_CLICK_RADIUS,
            Self::Touch => TOUCH_DOUBLE_TAP_RADIUS,
        }
    }
}

/// Per-button capture, one slot per [`PointerButton`]. Three all-or-nothing pieces make the
/// invariants in the module doc unrepresentable to break.
#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Capture {
    press: Option<Press>,
    /// One-frame edge: how a capture ended this frame. Cleared by [`Self::end_frame`].
    release: Option<Release>,
    /// Multi-press run tracker; persists across presses, replaced by the next press.
    run: Option<PressRun>,
}

impl Capture {
    /// Latch a press of `kind` on `target` at `pos`, chaining the run when it lands on the same
    /// target within `interval` and the kind's radius of a previous press of that kind; any break
    /// restarts at 1. `count` saturates. The one reader of whether `target` senses a drag.
    pub(super) fn begin_press(
        &mut self,
        target: PressTarget,
        pos: Vec2,
        kind: PointerKind,
        now: Duration,
        interval: Duration,
    ) {
        let count = match &self.run {
            Some(run)
                if run.target == target.id
                    && run.kind == kind
                    && now.saturating_sub(run.at) <= interval
                    && pos.distance(run.pos) <= kind.double_click_radius() =>
            {
                run.count.saturating_add(1)
            }
            _ => 1,
        };
        self.run = Some(PressRun {
            at: now,
            target: target.id,
            pos,
            kind,
            count,
        });
        self.press = Some(Press {
            target: target.id,
            kind,
            origin: pos,
            travel: Vec2::ZERO,
            count,
            fresh: true,
            drag: if target.sense.contains(Sense::DRAG) {
                PressDrag::Pending
            } else {
                PressDrag::Never
            },
        });
    }

    /// End the in-flight press and record how, or `None` where none was held: the only way a press
    /// leaves a capture. Every end writes a [`Release`], which both downstream collations read;
    /// without one, a widget committing on its drag's end never commits.
    fn end_press(&mut self, kind: impl FnOnce(&Press) -> ReleaseKind) -> Option<ReleaseKind> {
        let press = self.press.take()?;
        let kind = kind(&press);
        self.release = Some(Release {
            target: press.target,
            kind,
        });
        Some(kind)
    }

    /// End the press as `pointer` lands its release, where `hit` finds the clickable widget under
    /// it: a latched drag's stop, else a click back on the widget with its press's run number,
    /// else a miss. `None` when no press was held.
    pub(super) fn release_on(
        &mut self,
        hit: impl FnOnce() -> Option<WidgetId>,
    ) -> Option<ReleaseKind> {
        self.end_press(|press| {
            if press.drag.is_latched() {
                ReleaseKind::DragStopped
            } else if hit() == Some(press.target) {
                ReleaseKind::Click { count: press.count }
            } else {
                ReleaseKind::Miss
            }
        })
    }

    /// Carry a held press's travel to `pos`. Crossing its kind's threshold ends the multi-click
    /// run and latches a drag, or, where the target senses none, leaves the press a first click.
    pub(super) fn travel_to(&mut self, pos: Vec2) -> PressMotion {
        let Some(press) = &mut self.press else {
            return PressMotion::Still;
        };
        let travel = pos - press.origin;
        let moved = travel != press.travel;
        press.travel = travel;
        if press.drag.is_latched() {
            return if moved {
                PressMotion::Traveled
            } else {
                PressMotion::Still
            };
        }
        if !press.kind.is_drag(travel) {
            return PressMotion::Still;
        }
        self.run = None;
        if press.drag == PressDrag::Never {
            press.count = 1;
            return PressMotion::Still;
        }
        press.drag = PressDrag::Started;
        PressMotion::Latched
    }

    /// Every position times `ratio`, as the logical px they are in became others. A latched drag
    /// keeps its origin: its reader adds the travel to a start in the old px, and what it drags
    /// stays under the pointer.
    pub(super) fn restate(&mut self, ratio: f32) {
        if let Some(press) = &mut self.press {
            if press.drag.is_latched() {
                press.travel = (press.origin + press.travel) * ratio - press.origin;
            } else {
                press.origin *= ratio;
                press.travel *= ratio;
            }
        }
        if let Some(run) = &mut self.run {
            run.pos *= ratio;
        }
    }

    pub(super) const fn break_run(&mut self) {
        self.run = None;
    }

    pub(super) const fn end_frame(&mut self) {
        self.release = None;
        if let Some(press) = &mut self.press {
            press.fresh = false;
            if matches!(press.drag, PressDrag::Started) {
                press.drag = PressDrag::Active;
            }
        }
    }

    pub(super) const fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    pub(super) fn pressed_on(&self) -> Option<WidgetId> {
        self.press.map(|press| press.target)
    }

    /// How this frame's end of a press went, if one ended.
    pub(super) fn ended(&self) -> Option<ReleaseKind> {
        self.release.map(|release| release.kind)
    }

    /// This frame's edges of `button`'s capture, each on the widget it lands on: a fresh press, a
    /// drag that started, and how the capture ended. One of the three, unless a full
    /// [`InputQueue`](crate::input::input_queue::InputQueue) flushed.
    pub(super) fn edges(&self, button: PointerButton) -> impl Iterator<Item = PointerAction> {
        let of = move |id, edge| PointerAction { id, button, edge };
        let pressed = self
            .press
            .filter(|press| press.fresh)
            .map(|press| of(press.target, PointerEdge::Pressed { count: press.count }));
        let dragging = self
            .press
            .filter(|press| press.drag == PressDrag::Started)
            .map(|press| of(press.target, PointerEdge::DragStarted));
        let ended = self.release.and_then(|release| {
            let edge = match release.kind {
                ReleaseKind::Click { count } => PointerEdge::Clicked { count },
                ReleaseKind::DragStopped => PointerEdge::DragStopped,
                ReleaseKind::DragCut => PointerEdge::DragCut,
                ReleaseKind::Miss => return None,
            };
            Some(of(release.target, edge))
        });
        [pressed, dragging, ended].into_iter().flatten()
    }

    /// What `id` reads of this button: a live press is `Down` while fresh, `Held` after, else a
    /// release edge is `Up`; a latched drag carries its travel in `id`'s frame through
    /// `transform`, else a release that ended one is its stop. Read off the press, not the live
    /// pointer, so leaving the window mid-drag does not end the gesture.
    pub(super) fn button_state(
        &self,
        id: WidgetId,
        transform: TranslateScale,
    ) -> PointerButtonState {
        let press = self.press.filter(|press| press.target == id);
        let release = self.release.filter(|release| release.target == id);
        let phase = match (press, release) {
            (Some(press), _) if press.fresh => PointerButtonPhase::Down { count: press.count },
            (Some(_), _) => PointerButtonPhase::Held,
            (None, Some(release)) => PointerButtonPhase::Up {
                click: release.kind.click(),
            },
            (None, None) => PointerButtonPhase::Idle,
        };
        let drag = match (press, release) {
            (Some(press), _) if press.drag.is_latched() => {
                let delta = transform.inverse_vector(press.travel);
                if press.drag == PressDrag::Started {
                    DragState::Started { delta }
                } else {
                    DragState::Active { delta }
                }
            }
            (Some(_), _) => DragState::None,
            (None, Some(release)) => match release.kind {
                ReleaseKind::DragStopped => DragState::Stopped,
                ReleaseKind::DragCut => DragState::Cut,
                ReleaseKind::Click { .. } | ReleaseKind::Miss => DragState::None,
            },
            (None, None) => DragState::None,
        };
        PointerButtonState::new(phase, drag)
    }

    /// End the press because the gesture was cut off (the widget left the tree, the surface lost
    /// focus, the system took the press back, or its release was lost). A latched drag still owes
    /// the edge that ends it; an unlatched press is a [`ReleaseKind::Miss`].
    pub(super) fn abandon_press(&mut self) -> Option<ReleaseKind> {
        self.end_press(|press| {
            if press.drag.is_latched() {
                ReleaseKind::DragCut
            } else {
                ReleaseKind::Miss
            }
        })
    }
}

/// One in-flight press.
#[derive(Clone, Copy, Debug)]
struct Press {
    target: WidgetId,
    kind: PointerKind,
    origin: Vec2,
    /// Surface-space travel since [`Self::origin`], refreshed on every pointer move. Retained
    /// rather than read from the live pointer: a drag survives the pointer leaving the window,
    /// where the live pointer is `None`. The reader applies its own widget's transform.
    travel: Vec2,
    /// Position in the multi-press run (1 = single, 2 = double, ...), stamped at press time.
    count: u8,
    /// One-frame edge: the press landed this frame (`PointerButtonPhase::Down`).
    fresh: bool,
    drag: PressDrag,
}

/// Where a [`Press`] stands on the way to a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PressDrag {
    /// Its target senses no [`Sense::DRAG`]: travel ends the multi-click run and nothing else.
    Never,
    /// Not past its kind's threshold yet.
    Pending,
    /// Latched this frame.
    Started,
    Active,
}

impl PressDrag {
    const fn is_latched(self) -> bool {
        matches!(self, Self::Started | Self::Active)
    }
}

/// What one pointer move did to a button's press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PressMotion {
    /// Nothing a frame must read before the press ends.
    Still,
    /// It latched the drag now.
    Latched,
    /// It carried a drag latched before.
    Traveled,
}

/// One-frame edge: how this button's capture ended. One value, so a click and a drag-stop cannot
/// coexist.
#[derive(Clone, Copy, Debug)]
struct Release {
    target: WidgetId,
    kind: ReleaseKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReleaseKind {
    /// Released back on the captured widget with no drag latched; `count` is the press run's
    /// number, from [`Press::count`].
    Click { count: u8 },
    /// A latched drag was released: the commit edge.
    DragStopped,
    /// A latched drag was cut off, with no release.
    DragCut,
    /// Released off the widget with no drag latched (`PointerButtonPhase::Up`).
    Miss,
}

impl ReleaseKind {
    /// Whether apps act on this end, which reaches past the one widget that held the press.
    pub(super) const fn is_action(self) -> bool {
        !matches!(self, Self::Miss)
    }

    /// The click this release completed and its place in the press run; `None` when a drag ate it
    /// or it landed off the widget.
    pub(super) const fn click(self) -> Option<u8> {
        match self {
            Self::Click { count } => Some(count),
            Self::DragStopped | Self::DragCut | Self::Miss => None,
        }
    }
}

/// Multi-press run state: where, when and on what the last press landed. The next press chains
/// (`count + 1`) when it is of the same `kind`, on the same `target`, within the double-click
/// interval and the kind's radius; any break restarts at 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PressRun {
    at: Duration,
    target: WidgetId,
    pos: Vec2,
    kind: PointerKind,
    count: u8,
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::input::capture::{Capture, PressRun};
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::pointer::PointerKind;
    use glam::Vec2;
    use std::time::Duration;

    impl PressRun {
        pub(crate) const fn new(
            at: Duration,
            target: WidgetId,
            pos: Vec2,
            kind: PointerKind,
            count: u8,
        ) -> Self {
            Self {
                at,
                target,
                pos,
                kind,
                count,
            }
        }
    }

    impl Capture {
        pub(crate) fn after(run: PressRun) -> Self {
            Self {
                run: Some(run),
                ..Self::default()
            }
        }

        pub(crate) fn press_count(&self) -> Option<u8> {
            self.press.map(|press| press.count)
        }

        pub(crate) const fn run(&self) -> Option<PressRun> {
            self.run
        }
    }
}
