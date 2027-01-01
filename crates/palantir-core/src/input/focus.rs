//! Keyboard focus: who holds it, whether the keyboard put it there, and where it returns as an
//! overlay closes.

use std::mem;

use crate::cascade::{Cascade, TabDomain};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::tab_end::TabEnd;

/// What moved focus, which decides whether the focus ring shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FocusCause {
    /// Tab, an arrow group, or an arrow into a menu: the ring shows, as CSS `:focus-visible` does.
    Keyboard,
    /// A press: the ring hides.
    Pointer,
    /// The app or a widget: the ring keeps its state.
    #[default]
    Program,
}

/// The focus holder and everything that decides where focus goes next. Moves land through
/// [`Self::move_to`] at once; [`Self::reconcile`] settles them against the frame's cascade.
#[derive(Debug, Default)]
pub(super) struct Focus {
    focused: Option<WidgetId>,
    /// Whether a holder shows its ring. It outlasts the holder, so the focus an overlay gives back
    /// comes with it.
    visible: bool,
    /// What [`Self::shown`] was as the last record pass opened, which its widgets read.
    read: Option<(WidgetId, bool)>,
    /// The holder the frame's keys were routed by.
    routed: Option<WidgetId>,
    /// Where the last [`Self::reconcile`] left focus: what an entry into an overlay this frame
    /// returns to, whichever path moved it there.
    settled: Option<WidgetId>,
    returns: Vec<FocusReturn>,
    /// [`Cascade::focus_root`] of the last cascade, to notice a new one.
    focus_root: Option<WidgetId>,
    /// The subtree whose Tab stop at one end takes focus at the next reconcile.
    entry: Option<FocusEntry>,
}

/// A subtree focus enters at one end of its Tab stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FocusEntry {
    pub(super) within: WidgetId,
    pub(super) end: TabEnd,
    /// Applied as focus lands, so the ring does not show on the old holder before.
    pub(super) cause: FocusCause,
}

#[derive(Clone, Copy, Debug)]
struct FocusReturn {
    overlay: WidgetId,
    to: WidgetId,
}

impl Focus {
    #[inline]
    pub(super) const fn focused(&self) -> Option<WidgetId> {
        self.focused
    }

    /// Whether the holder shows its ring.
    #[inline]
    pub(super) const fn visible(&self) -> bool {
        self.visible && self.focused.is_some()
    }

    /// Whether focus is within `id` now and was as the frame's keys were routed: only then are they
    /// `id`'s own. Refused: the focus now alone, which hands a widget the key
    /// that moved focus to it.
    pub(super) fn holds_keys(&self, id: WidgetId, cascade: &Cascade) -> bool {
        let within =
            |holder: Option<WidgetId>| holder.is_some_and(|holder| cascade.is_within(holder, id));
        within(self.focused) && (self.routed == self.focused || within(self.routed))
    }

    /// Whether an overlay that closes gives focus back into `ancestor`'s subtree, if nothing holds it
    /// by then: not to a holder that can no longer take it, as [`Self::reconcile`] does not.
    pub(super) fn returns_into(&self, ancestor: WidgetId, cascade: &Cascade) -> bool {
        self.returns
            .iter()
            .any(|row| cascade.is_focusable(row.to) && cascade.is_within(row.to, ancestor))
    }

    /// What a frame shows of the focus: the holder, and whether its ring is up.
    fn shown(&self) -> Option<(WidgetId, bool)> {
        self.focused.map(|id| (id, self.visible))
    }

    /// The frame's keys go by the focus as it stands.
    pub(super) const fn route_keys(&mut self) {
        self.routed = self.focused;
    }

    pub(super) fn begin_pass(&mut self) {
        self.read = self.shown();
    }

    /// Whether the last record pass read another holder than the one now.
    pub(super) fn moved_since_read(&self) -> bool {
        self.read.map(|(id, _)| id) != self.focused
    }

    pub(super) const fn move_to(&mut self, next: Option<WidgetId>, cause: FocusCause) {
        self.focused = next;
        match cause {
            FocusCause::Keyboard => self.visible = true,
            FocusCause::Pointer => self.visible = false,
            FocusCause::Program => {}
        }
    }

    /// A key acted on the focused widget: its ring shows, though focus did not move
    /// (`src/input/AGENTS.md`).
    pub(super) const fn show_ring(&mut self) {
        self.visible = true;
    }

    /// A press that moves no focus, of any button but the left: the ring hides, as the person took to
    /// the pointer, so what the press opens leaves the focus where it is. Returns whether a frame
    /// shows it.
    pub(super) fn hide_ring(&mut self) -> bool {
        mem::take(&mut self.visible) && self.focused.is_some()
    }

    /// Move focus as a left press on `pressed` does, to `next`. A press on an overlay that focuses
    /// nothing notes the holder it takes focus from, which gets it back as the overlay closes.
    /// Returns whether a frame shows it: the focus moved, or its ring went. Refused: keeping the
    /// focus on such a press, which loses the commit a field makes as it blurs.
    pub(super) fn press(
        &mut self,
        next: Option<WidgetId>,
        pressed: Option<WidgetId>,
        cascade: &Cascade,
    ) -> bool {
        let before = self.shown();
        if next.is_none()
            && let Some(overlay) = pressed.and_then(|id| cascade.overlay_root_of(id))
        {
            self.enter(overlay, self.focused, cascade);
        }
        self.move_to(next, FocusCause::Pointer);
        self.shown() != before
    }

    pub(super) const fn enter_within(&mut self, entry: FocusEntry) {
        self.entry = Some(entry);
    }

    /// Settle focus against the frame's final cascade: drop a holder that can no longer take
    /// focus, give focus back from closed overlays, move it into a new dialog or a requested
    /// subtree, and note where an overlay entry returns. Returns whether the next frame shows
    /// another holder or ring than the last pass read, whether the pass itself moved it or this
    /// call.
    pub(super) fn reconcile(&mut self, cascade: &Cascade) -> bool {
        // A holder that left the tree, or was disabled or hidden, drops focus, as HTML's focus
        // fixup and WPF's `IsEnabled` do; otherwise keystrokes route to a widget that answers none.
        if self.focused.is_some_and(|id| !cascade.is_focusable(id)) {
            self.focused = None;
        }
        self.return_from_closed_overlays(cascade);
        // A dialog takes focus as it becomes the topmost, like `<dialog>.showModal()`, unless focus
        // is inside it already: a dialog a nested one closed over got its focus back above.
        let focus_root = cascade.focus_root();
        if let Some(root) = focus_root
            && focus_root != self.focus_root
            && !self.focused.is_some_and(|id| cascade.is_within(id, root))
        {
            self.entry = Some(FocusEntry {
                within: root,
                end: TabEnd::First,
                cause: FocusCause::Program,
            });
        }
        self.focus_root = focus_root;
        if let Some(FocusEntry { within, end, cause }) = self.entry.take()
            && let Some(stop) = cascade.tab_stop_at(TabDomain::Within(within), end)
        {
            self.enter(within, self.focused, cascade);
            self.move_to(Some(stop), cause);
        }
        // Tab, a press or the app moved focus into an overlay this frame: it returns to where the
        // frame found it, as WAI-ARIA asks of a dialog or menu.
        if let Some(now) = self.focused
            && let Some(overlay) = cascade.overlay_root_of(now)
            && !self
                .returns
                .iter()
                .any(|row| cascade.is_within(now, row.overlay))
        {
            self.enter(overlay, self.settled, cascade);
        }
        self.settled = self.focused;
        self.shown() != self.read
    }

    fn enter(&mut self, overlay: WidgetId, from: Option<WidgetId>, cascade: &Cascade) {
        let Some(from) = from else {
            return;
        };
        let inside = cascade.is_within(from, overlay)
            || self.returns.iter().any(|row| row.overlay == overlay);
        if !inside {
            self.returns.push(FocusReturn { overlay, to: from });
        }
    }

    /// Give focus back, newest first, for every overlay that left the cascade or is hidden, if
    /// focus is now nowhere and the holder remains.
    fn return_from_closed_overlays(&mut self, cascade: &Cascade) {
        while let Some(idx) = self
            .returns
            .iter()
            .rposition(|row| cascade.root_of(row.overlay).is_none())
        {
            let row = self.returns.remove(idx);
            if self.focused.is_none() && cascade.is_focusable(row.to) {
                self.focused = Some(row.to);
            }
        }
    }
}
