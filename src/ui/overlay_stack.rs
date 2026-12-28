//! The overlays recording now, and the cancel a modal asks of the light-dismiss overlays outside it.

use std::mem;

use crate::primitives::identity::widget_id::WidgetId;

/// The owner of each overlay body recording now, innermost last: what a
/// [`MenuItem`](crate::MenuItem) in it closes, so a row takes no handle.
///
/// A modal that opens cancels every light-dismiss overlay open before it, as Windows sends
/// `WM_CANCELMODE` to end a menu's mode when a dialog activates, and macOS ends menu tracking
/// before it shows a modal. A press outside closes such an overlay, but a modal can open with no
/// press (a close the window manager asks for, a file the system hands over), and left open the
/// overlay would sit above the modal's scrim and its barrier would take the dialog's first press.
/// The overlays the modal opened inside are kept, as is every overlay that opened in its pass.
///
/// The cancel applies at once to the overlays that record after the modal. One that already
/// recorded in the pass cannot be taken back, so it alone asks for the next pass
/// ([`Self::needs_pass`]). Who keeps a cancelled overlay open hears of it once the frame is
/// recorded ([`Self::next_cancelled`]).
///
/// Capacity is retained, so no pass allocates after the deepest nesting.
#[derive(Debug, Default)]
pub(crate) struct OverlayStack {
    entered: Vec<WidgetId>,
    /// Boxed, as `Ui` keeps this stack inline and every pass walks `Ui`
    /// (`internals::hot_struct_sizes`), while a cancel is rare.
    cancel: Box<Cancel>,
}

/// The cancel a modal that opened asks for, from the pass it arms to the pass it applies.
#[derive(Debug, Default)]
struct Cancel {
    /// The overlays that opened this pass.
    opened: Vec<WidgetId>,
    /// The light-dismiss overlays open before this pass that recorded in it uncancelled.
    recorded: Vec<WidgetId>,
    /// The overlays a cancel armed this pass keeps: the modal and those it opened inside. It
    /// applies at once, and to the next pass too when [`OverlayStack::needs_pass`].
    armed: Option<Vec<WidgetId>>,
    active: Option<Vec<WidgetId>>,
    /// The overlays the cancel closed this pass.
    closed: Vec<WidgetId>,
    /// The buffer neither cancel holds, kept for its capacity.
    spare: Vec<WidgetId>,
}

impl OverlayStack {
    /// A record pass opens: the cancel armed last pass applies to this one if an overlay it
    /// closes had already recorded there, and the one it applied ends.
    pub(crate) fn begin_pass(&mut self) {
        debug_assert!(
            self.entered.is_empty(),
            "every overlay left the pass before"
        );
        let stale = self.needs_pass();
        let cancel = &mut *self.cancel;
        if let Some(mut ended) = cancel.active.take() {
            ended.clear();
            cancel.spare = ended;
        }
        if let Some(mut keep) = cancel.armed.take() {
            if stale {
                keep.extend_from_slice(&cancel.opened);
                cancel.active = Some(keep);
            } else {
                keep.clear();
                cancel.spare = keep;
            }
        }
        cancel.opened.clear();
        cancel.recorded.clear();
        cancel.closed.clear();
    }

    pub(crate) fn enter(&mut self, owner: WidgetId, opened: bool) {
        if opened {
            self.cancel.opened.push(owner);
        }
        self.entered.push(owner);
    }

    pub(crate) fn note_recorded(&mut self, owner: WidgetId) {
        self.cancel.recorded.push(owner);
    }

    pub(crate) fn note_cancelled(&mut self, owner: WidgetId) {
        self.cancel.closed.push(owner);
    }

    /// An overlay the last pass recorded cancelled, each once.
    pub(crate) fn next_cancelled(&mut self) -> Option<WidgetId> {
        self.cancel.closed.pop()
    }

    pub(crate) fn leave(&mut self) {
        self.entered
            .pop()
            .expect("an overlay leaves only after it entered");
    }

    /// The innermost overlay recording now, `None` outside every one.
    pub(crate) fn innermost(&self) -> Option<WidgetId> {
        self.entered.last().copied()
    }

    /// The modal `owner` opened: arm the cancel, keeping `owner` and every overlay recording
    /// around it. A second modal in the pass keeps its own too.
    pub(crate) fn arm_cancel(&mut self, owner: WidgetId) {
        let cancel = &mut *self.cancel;
        let keep = cancel
            .armed
            .get_or_insert_with(|| mem::take(&mut cancel.spare));
        keep.push(owner);
        keep.extend_from_slice(&self.entered);
    }

    /// Whether a cancel armed this pass closes an overlay that already recorded in it.
    pub(crate) fn needs_pass(&self) -> bool {
        let Cancel {
            recorded, armed, ..
        } = &*self.cancel;
        armed
            .as_ref()
            .is_some_and(|keep| recorded.iter().any(|owner| !keep.contains(owner)))
    }

    /// Whether a cancel closes the light-dismiss overlay `owner`, open before it, when it records
    /// now: every one but those the opening modal kept.
    pub(crate) fn cancels(&self, owner: WidgetId) -> bool {
        let Cancel { armed, active, .. } = &*self.cancel;
        [armed, active]
            .into_iter()
            .flatten()
            .any(|keep| !keep.contains(&owner))
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::ui::overlay_stack::OverlayStack;

    #[test]
    fn the_innermost_is_the_last_entered() {
        let [outer, inner] = [1, 2].map(WidgetId::from_hash);
        let mut stack = OverlayStack::default();
        assert_eq!(stack.innermost(), None);
        stack.enter(outer, false);
        stack.enter(inner, false);
        assert_eq!(stack.innermost(), Some(inner));
        stack.leave();
        assert_eq!(stack.innermost(), Some(outer));
        stack.leave();
        assert_eq!(stack.innermost(), None);
    }

    /// A cancel applies at once to what records after the modal, keeping the modal and the
    /// overlays around it. An overlay recorded before it asks for the next pass, which closes it,
    /// keeps those that opened in the modal's pass, and is the last pass the cancel holds.
    #[test]
    fn a_cancel_applies_at_once_and_reaches_the_next_pass_only_for_a_stale_overlay() {
        let [container, modal, before, beside, after] = [1, 2, 3, 4, 5].map(WidgetId::from_hash);

        let mut stack = OverlayStack::default();
        stack.begin_pass();
        stack.note_recorded(container);
        stack.enter(container, false);
        stack.arm_cancel(modal);
        stack.leave();
        assert!(stack.cancels(after), "at once, for what records after");
        assert!(!stack.cancels(modal), "the modal stays");
        assert!(!stack.cancels(container), "its container stays");
        assert!(!stack.needs_pass(), "a kept container is not stale");
        stack.begin_pass();
        assert!(!stack.cancels(after), "nothing stale, so nothing carries");

        let mut stack = OverlayStack::default();
        stack.begin_pass();
        assert!(!stack.needs_pass(), "nothing armed");
        stack.note_recorded(before);
        assert!(!stack.cancels(before), "nothing armed");
        assert!(!stack.needs_pass(), "nothing armed");
        stack.arm_cancel(modal);
        stack.enter(beside, true);
        stack.leave();
        assert!(stack.needs_pass(), "the overlay already recorded");
        stack.begin_pass();
        assert!(stack.cancels(before), "the pass after");
        assert!(!stack.cancels(modal));
        assert!(!stack.cancels(beside), "one that opened beside it stays");
        assert!(!stack.needs_pass(), "only the pass that armed it asks");
        stack.begin_pass();
        assert!(!stack.cancels(before), "one pass only");
    }
}
