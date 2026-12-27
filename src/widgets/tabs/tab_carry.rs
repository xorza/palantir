//! [`TabCarry`]: the tab a pointer drag carries, from the chip's drag start to its release.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::keyboard::key::Key;
use crate::ui::recorder::Recorder;

/// The tab a drag carries, by `K`, the key its owner finds it by: a strip's reorder and a dock's
/// move keep one each, so the lifecycle is written once. A carry ends at its release, and with no
/// drop at Escape, where its drag was cut off, or where its chip has none left
/// ([`Self::follow`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TabCarry<K>(Option<K>);

impl<K: Copy + PartialEq> TabCarry<K> {
    /// `carried`, kept from last frame.
    pub(crate) const fn new(carried: Option<K>) -> Self {
        Self(carried)
    }

    pub(crate) const fn carried(self) -> Option<K> {
        self.0
    }

    /// Carry `started`, a chip whose drag started, when nothing is carried; whether it began.
    pub(crate) const fn begin(&mut self, started: Option<K>) -> bool {
        if self.0.is_some() {
            return false;
        }
        self.0 = started;
        started.is_some()
    }

    /// Escape gives the carry up. It is read as the scope of `strip`, whose chip is carried and
    /// which takes Escape meanwhile, so a dialog around it stays open; and as the record position's,
    /// for an app that moved the focus out of the strip mid-drag. `None` for a chip no strip holds.
    pub(crate) fn cancel(&mut self, ui: &mut Recorder, strip: Option<WidgetId>) {
        if self.0.is_none() {
            return;
        }
        let own = strip.is_some_and(|strip| ui.shortcut_pressed_as(strip, Key::Escape));
        if own || ui.shortcut_pressed(Key::Escape) {
            self.0 = None;
        }
    }

    /// Follow the drag of the chip carried, which `drag` reads by its tab: [`DragState::None`] where the
    /// chip is gone, disabled or no longer dragged, as no chip is then left to report the release,
    /// ends the carry. Returns the tab released.
    pub(crate) fn follow(&mut self, drag: impl FnOnce(K) -> DragState) -> Option<K> {
        let tab = self.0?;
        match drag(tab) {
            DragState::Started { .. } | DragState::Active { .. } => None,
            DragState::Cut | DragState::None => {
                self.0 = None;
                None
            }
            DragState::Stopped => {
                self.0 = None;
                Some(tab)
            }
        }
    }
}

impl<K> Default for TabCarry<K> {
    fn default() -> Self {
        Self(None)
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::input::interaction::drag_state::DragState;
    use crate::widgets::tabs::tab_carry::TabCarry;
    use glam::Vec2;

    /// A carry begins only from none, lasts while its chip's drag is live, ends without a release
    /// where the chip has no drag or its drag was cut off, and releases once where the drag stopped.
    #[test]
    fn a_carry_begins_from_none_and_follows_its_drag() {
        let delta = Vec2::new(5.0, 0.0);
        let mut carry = TabCarry::new(None);
        assert!(!carry.begin(None), "no drag started");
        assert_eq!(carry.follow(|_: i32| panic!("nothing to follow")), None);
        for (drag, released, carried) in [
            (DragState::Started { delta }, None, Some(1)),
            (DragState::Active { delta }, None, Some(1)),
            (DragState::Stopped, Some(1), None),
            (DragState::Cut, None, None),
            (DragState::None, None, None),
        ] {
            carry.begin(Some(1));
            assert_eq!(carry.carried(), Some(1));
            assert!(!carry.begin(Some(2)), "one tab at a time");
            let read = |tab| {
                assert_eq!(tab, 1, "the carried tab's drag");
                drag
            };
            assert_eq!(carry.follow(read), released, "{drag:?}");
            assert_eq!(carry.carried(), carried, "{drag:?}");
        }
    }
}
