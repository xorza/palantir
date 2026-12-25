//! [`Pointer`]: where the pointer is, what it routes to, and each button's capture.

use crate::cascade::{Cascade, HitTargets};
use crate::input::capture::{Capture, PressMotion};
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
    /// Move to `p`, carrying every held press's travel, and say what that did to each button's.
    pub(super) fn move_to(&mut self, p: Vec2) -> [PressMotion; PointerButton::COUNT] {
        self.pos = Some(p);
        self.captures.each_mut().map(|cap| cap.travel_to(p))
    }

    /// Every position times `ratio`, as the logical px they are in became others.
    pub(super) fn restate(&mut self, ratio: f32) {
        self.pos = self.pos.map(|pos| pos * ratio);
        for cap in &mut self.captures {
            cap.restate(ratio);
        }
    }

    pub(super) const fn capture(&self, b: PointerButton) -> &Capture {
        &self.captures[b.idx()]
    }

    pub(super) const fn capture_mut(&mut self, b: PointerButton) -> &mut Capture {
        &mut self.captures[b.idx()]
    }

    /// The widget the pointer hovers: the topmost under it, or, under a held press of any button,
    /// the widget that holds it while the topmost is that widget or inside it, as a pointer capture
    /// makes its element the one hovered (W3C Pointer Events, `setPointerCapture`). None where two
    /// widgets hold a press each. The one hover every reader reads.
    pub(super) fn hovered(&self, cascade: &Cascade) -> Option<WidgetId> {
        self.hover_candidate()
            .filter(|&id| self.is_over(id, cascade))
    }

    /// The topmost widget under the pointer that senses it, a held press or not.
    pub(super) const fn drop_target(&self) -> Option<WidgetId> {
        self.targets.hover
    }

    /// Whether `id` is [`Self::hovered`], with no look into `cascade` for any widget but the one
    /// that may be.
    pub(super) fn hovers(&self, id: WidgetId, cascade: &Cascade) -> bool {
        self.hover_candidate() == Some(id) && self.is_over(id, cascade)
    }

    fn hover_candidate(&self) -> Option<WidgetId> {
        let mut holders = self.captures.iter().filter_map(Capture::pressed_on);
        let Some(holder) = holders.next() else {
            return self.targets.hover;
        };
        holders.all(|other| other == holder).then_some(holder)
    }

    fn is_over(&self, id: WidgetId, cascade: &Cascade) -> bool {
        self.targets
            .hover
            .is_some_and(|hover| hover == id || cascade.is_within(hover, id))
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
