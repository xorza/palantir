//! [`Pointer`]: where the pointer is, what it routes to, and each button's capture.

use crate::cascade::{Cascade, HitTargets};
use crate::input::capture::Capture;
use crate::input::target_scroll_delta::TargetScrollDelta;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use glam::Vec2;

/// What the pointer leaves behind between events, and this frame's deltas and events.
#[derive(Debug, Default)]
pub(super) struct Pointer {
    pub(super) pos: Option<Vec2>,
    /// What `pos` hits; empty off the surface.
    pub(super) targets: HitTargets,
    pub(super) target_deltas: Vec<TargetScrollDelta>,
    pub(super) captures: [Capture; PointerButton::COUNT],
    pub(super) events: Vec<PointerEvent>,
}

impl Pointer {
    /// Move to `p`, carrying every held press's travel; a press whose travel crosses its
    /// kind's threshold latches a drag, a right-drag's latch suppressing its click too, and ends
    /// its multi-click run. Returns the buttons whose press latched one.
    pub(super) fn move_to(&mut self, p: Vec2) -> [bool; PointerButton::COUNT] {
        self.pos = Some(p);
        self.captures.each_mut().map(|cap| cap.travel_to(p))
    }

    pub(super) const fn capture(&self, b: PointerButton) -> &Capture {
        &self.captures[b.idx()]
    }

    pub(super) const fn capture_mut(&mut self, b: PointerButton) -> &mut Capture {
        &mut self.captures[b.idx()]
    }

    /// The widget the pointer hovers: the topmost under it, unless a held press of any button
    /// belongs to another widget, as a pointer capture holds every button's gesture (W3C Pointer
    /// Events, `setPointerCapture`). The one hover every reader reads.
    pub(super) fn hovered(&self) -> Option<WidgetId> {
        let hovered = self.targets.hover?;
        self.captures
            .iter()
            .all(|cap| cap.pressed_on().is_none_or(|target| target == hovered))
            .then_some(hovered)
    }

    /// Whether any button holds a live capture; a captured widget tracks the pointer wherever it
    /// is.
    pub(super) fn any_press(&self) -> bool {
        self.captures.iter().any(Capture::is_pressed)
    }

    pub(super) fn delta(&self, target: WidgetId) -> Option<&ScrollDelta> {
        self.target_deltas
            .iter()
            .find(|deltas| deltas.target == target)
            .map(|deltas| &deltas.delta)
    }

    pub(super) fn delta_mut(&mut self, target: WidgetId) -> &mut ScrollDelta {
        if let Some(idx) = self
            .target_deltas
            .iter()
            .position(|deltas| deltas.target == target)
        {
            return &mut self.target_deltas[idx].delta;
        }
        self.target_deltas.push(TargetScrollDelta::new(target));
        &mut self.target_deltas.last_mut().unwrap().delta
    }

    /// Re-resolve [`Self::targets`] from `pos`; their one owner.
    pub(super) fn retarget(&mut self, cascade: &Cascade) {
        self.targets = self
            .pos
            .map_or_else(HitTargets::default, |pos| cascade.hit_test_targets(pos));
    }

    /// Forget this frame's edges.
    pub(super) fn end_frame(&mut self) {
        for cap in &mut self.captures {
            cap.end_frame();
        }
        self.events.clear();
        self.target_deltas.clear();
    }
}
