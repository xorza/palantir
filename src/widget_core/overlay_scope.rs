//! [`OverlayScope`] — a dismissible overlay's claim on its layer.

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::SizeSpec;
use crate::scene::layer::Layer;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widget_core::overlay_response::{OverlayClose, OverlayResponse};
use crate::widget_core::widget::Widget;

/// What stands between an overlay's body and the layers below it, and what a press on it and
/// Escape do. Pointer and keys are one decision: an overlay takes both or neither, and one that
/// takes them says what a press outside does.
#[derive(Clone, Copy, Debug)]
pub enum Barrier {
    /// Nothing. The layer is for paint order and flip-to-fit placement; the host underneath
    /// stays live, and a press outside or Escape reaches it.
    None,
    /// The overlay's own root, recorded by the caller (a modal dims the surface here).
    Root(ClickOutside),
    /// A barrier over the whole surface that [`OverlayScope::record`] lays down under this id
    /// ahead of the body, as Flutter's `ModalBarrier`; a *placed* overlay cannot nest its body in
    /// its barrier, as placement flips it to fit.
    Surface(WidgetId, ClickOutside),
}

impl Barrier {
    /// What a barrier senses: every pointer interaction, so pan, scroll and pinch cannot leak to
    /// the host, but no drag, so a press on it never latches one and is a click however far it
    /// slips, while it lifts over the barrier too.
    pub(crate) const SENSE: Sense = Sense::ABSORB_POINTER.difference(Sense::DRAG);

    /// What a press on the barrier and Escape do; `None` with no barrier to press.
    const fn click_outside(self) -> Option<ClickOutside> {
        match self {
            Self::None => None,
            Self::Root(click_outside) | Self::Surface(_, click_outside) => Some(click_outside),
        }
    }
}

/// Where an overlay records, what stands under it and what a press there does: everything
/// [`OverlayScope::claim`] takes past the root.
#[derive(Clone, Copy, Debug)]
pub struct OverlaySpec {
    /// Where the body records; held by the scope so scope and body cannot land on different
    /// layers.
    pub layer: Layer,
    /// `None` takes the layer's default: the surface origin, whole surface available.
    pub anchor: Option<Anchor>,
    /// What stands between the body and the layers below it, and what a press on it does.
    pub barrier: Barrier,
}

/// One overlay's turn on a layer, from stamping its root until it closes, shared by
/// [`Popup`](crate::Popup), [`Modal`](crate::Modal) and [`Tooltip`](crate::Tooltip). A claim
/// silences the layers strictly *below* its own, never its own body, so a `TextEdit` in a popup
/// keeps the keyboard.
///
/// A custom overlay follows the same order: [`Self::claim`] with the root before recording,
/// then [`Self::record`] the body, which withdraws the scope on the frame it closes.
#[derive(Debug)]
pub struct OverlayScope {
    owner: WidgetId,
    spec: OverlaySpec,
    /// The overlay shows now and did not in the last pass, not recorded or in a hidden owner.
    opened: bool,
    /// A modal that opened after this light-dismiss overlay closes it this pass (`OverlayStack`).
    cancelled: bool,
}

impl OverlayScope {
    /// Claim `spec.layer` for `root`, stamping it as the node taking its layer's key scope when
    /// there is a barrier, which cuts every plane below off the keyboard and the pointer
    /// streams; the owner is the root's resolved id. Every class but [`KeyFilter::FOCUS`] is
    /// taken, so a popup under a modal does not dismiss on the same Escape; `FOCUS` stays out so
    /// Tab walks the overlay's own stops.
    ///
    /// A light-dismiss overlay a modal cancels this pass records collapsed, with no barrier and
    /// no claim, and reports [`OverlayClose::Dismissed`].
    ///
    /// # Panics
    ///
    /// For a `spec.layer` of [`Layer::Main`], which is no overlay ([`Recorder::layer`]).
    #[track_caller]
    pub fn claim(ui: &mut Recorder, spec: OverlaySpec, root: &mut Widget) -> Self {
        assert!(spec.layer != Layer::Main, "{}", Layer::MAIN_IS_NO_OVERLAY);
        let owner = root.resolve(ui);
        let shown = Self::was_shown(ui, owner);
        let seen = !ui.recording_inherited().invisible && root.authored().visibility().is_visible();
        let opened = seen && !shown;
        let dismissible = matches!(spec.barrier, Barrier::Surface(_, ClickOutside::Dismiss));
        let cancelled = dismissible && Self::cancelled(ui, owner);
        if dismissible && seen && shown && !cancelled {
            ui.overlays().note_recorded(owner);
        }
        if cancelled {
            root.configure().collapsed();
        } else if spec.barrier.click_outside().is_some() {
            root.configure()
                .input_scope(KeyFilter::ALL.difference(KeyFilter::FOCUS))
                .blocks_below();
        }
        Self {
            owner,
            spec,
            opened,
            cancelled,
        }
    }

    /// Whether the last pass showed the overlay `owner`: it recorded, and its root is visible.
    fn was_shown(ui: &Recorder, owner: WidgetId) -> bool {
        ui.cascade().root_of(owner).is_some()
    }

    /// Whether a modal's cancel closes the light-dismiss overlay `owner` now: it was open before
    /// this frame, and the modal did not open inside it.
    pub(crate) fn cancelled(ui: &mut Recorder, owner: WidgetId) -> bool {
        Self::was_shown(ui, owner) && ui.overlays().cancels(owner)
    }

    /// Whether the overlay opens this frame.
    pub(crate) const fn opened(&self) -> bool {
        self.opened
    }

    /// Lay the barrier down, record `body` into the claimed layer, and report whether the
    /// overlay opened and how it closed. A [`Recorder::close_overlay`] in the body closes it as
    /// [`OverlayClose::Requested`], which wins; else a press on the barrier or Escape under
    /// [`ClickOutside::Dismiss`] closes it as [`OverlayClose::Dismissed`], and so does a
    /// [`Modal`](crate::Modal) that opened after a light-dismiss overlay and not inside it
    /// (`OverlayStack`).
    ///
    /// Escape is read as the overlay's own scope, so the one that opened it, with no scope to be
    /// granted to yet, does not close it, nor any while its owner is hidden. Only a
    /// [`ClickOutside::Dismiss`] turn asks, as a read that closes nothing would re-arm a wake
    /// every frame. The barrier goes down first so it paints *under* the body (hit-testing runs
    /// in reverse, so the body still wins).
    ///
    /// An overlay that closed gives its scope back here. **The current pass is unaffected**:
    /// scope paths resolve against a cascade a frame old, so merely ceasing to record would keep
    /// owning input one more frame and swallow the click where it was. Takes `self`, so the
    /// claim is spent. Refused: a separate `finish` call, which a caller could forget.
    pub fn record<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> OverlayResponse<R> {
        let OverlaySpec {
            layer,
            anchor,
            barrier,
        } = self.spec;
        if let Barrier::Surface(id, _) = barrier
            && !self.cancelled
        {
            ui.layer(layer).show(|ui| {
                Widget::leaf()
                    .id(id)
                    .size(SizeSpec::FILL)
                    .sense(Barrier::SENSE)
                    .record(ui, None, |_| {});
            });
        }
        let dismisses = barrier.click_outside() == Some(ClickOutside::Dismiss);
        ui.recorder().overlays().enter(self.owner, self.opened);
        let scope = ui.layer(layer);
        let scope = match anchor {
            Some(anchor) => scope.anchor(anchor),
            None => scope,
        };
        let inner = scope.show(body);
        let escape_pressed =
            dismisses && ui.recorder().shortcut_granted_to(self.owner, Key::Escape);
        let requested = ui.recorder().overlays().leave();
        let dismissed = self.cancelled
            || (dismisses && (escape_pressed || self.barrier_clicked(ui.recorder())));
        let close = OverlayClose::of(requested, dismissed);
        if close.is_some() && barrier.click_outside().is_some() {
            ui.recorder().withdraw_input_scope(self.owner);
        }
        OverlayResponse {
            id: self.owner,
            opened: self.opened,
            close,
            inner,
        }
    }

    /// Whether a press of any button landed on the barrier and lifted there, a disabled overlay's
    /// too, as Escape does.
    fn barrier_clicked(&self, ui: &Recorder) -> bool {
        let id = match self.spec.barrier {
            Barrier::None => return false,
            Barrier::Root(_) => self.owner,
            Barrier::Surface(id, _) => id,
        };
        ui.barrier_response(id).any_clicked()
    }
}

#[cfg(test)]
mod tests {
    use crate::host::harness::Harness;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::sense::Sense;
    use crate::primitives::layout::sizing::SizeSpec;
    use crate::scene::layer::Layer;
    use crate::ui::internals::Ui;
    use crate::widget_core::click_outside::ClickOutside;
    use crate::widget_core::configure::Configure;
    use crate::widget_core::overlay_response::{OverlayClose, OverlayResponse};
    use crate::widget_core::overlay_scope::{Barrier, OverlayScope, OverlaySpec};
    use crate::widget_core::widget::Widget;
    use crate::widgets::modal::Modal;
    use crate::widgets::panel::Panel;
    use crate::widgets::popup::Popup;
    use glam::{UVec2, Vec2};

    fn overlay(ui: &mut Ui, click_outside: ClickOutside, close: bool) -> OverlayResponse<()> {
        let mut root = Widget::zstack()
            .id(WidgetId::from_hash("test.overlay"))
            .size(SizeSpec::FILL);
        let spec = OverlaySpec {
            layer: Layer::Modal,
            anchor: None,
            barrier: Barrier::Root(click_outside),
        };
        let scope = OverlayScope::claim(ui, spec, &mut root);
        scope.record(ui, |ui| {
            root.record(ui, None, |_| {});
            if close {
                ui.close_overlay();
            }
        })
    }

    /// The turn's close folds the body's request and the dismissal edges under the spec's policy:
    /// a request wins, Escape dismisses under `Dismiss` alone, and nothing closes a quiet turn.
    /// Only the first frame the overlay shows reads `opened`.
    #[test]
    fn a_turn_closes_by_request_then_by_dismissal_under_its_policy() {
        let cases = [
            (ClickOutside::Dismiss, false, false, None),
            (
                ClickOutside::Dismiss,
                true,
                false,
                Some(OverlayClose::Dismissed),
            ),
            (ClickOutside::Block, true, false, None),
            (
                ClickOutside::Block,
                false,
                true,
                Some(OverlayClose::Requested),
            ),
            (
                ClickOutside::Dismiss,
                true,
                true,
                Some(OverlayClose::Requested),
            ),
        ];
        for (click_outside, escape, close, want) in cases {
            let mut h = Harness::builder(UVec2::new(200, 100)).mono().build();
            let first = h.frame_value(|ui| overlay(ui, click_outside, false));
            assert!(first.opened, "{click_outside:?}: the first frame opens");
            h.frame(|ui| {
                overlay(ui, click_outside, false);
            });
            if escape {
                h.key(Key::Escape);
            }
            let got = h.frame_value(|ui| overlay(ui, click_outside, close));
            assert!(!got.opened, "{click_outside:?}: shown the frame before");
            assert_eq!(
                got.close, want,
                "{click_outside:?}, Escape {escape}, close {close}"
            );
        }
    }

    /// The Escape that opens an overlay does not close it, in whichever pass it lands: the overlay
    /// has no scope to be granted it yet. The next one does.
    #[test]
    fn the_escape_that_opens_an_overlay_does_not_close_it() {
        for popup in [false, true] {
            let id = WidgetId::from_hash("test.escaped");
            let mut open = false;
            let mut record = |ui: &mut Ui| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    if !open {
                        open = ui.shortcut_pressed(Key::Escape);
                    }
                    if open {
                        let close = if popup {
                            Popup::new().id(id).show(ui, |_| {}).close
                        } else {
                            Modal::new().id(id).show(ui, |_| {}).close
                        };
                        open = close.is_none();
                    }
                });
                open
            };
            let mut h = Harness::mono(UVec2::new(200, 100));
            h.prime(2, |ui| {
                record(ui);
            });
            for want in [true, false, true] {
                h.key(Key::Escape);
                let read = h.frame_value(&mut record);
                assert_eq!(read, want, "popup {popup}: open after Escape");
                assert_eq!(h.rect(id).is_some(), want, "popup {popup}: shown");
            }
        }
    }

    /// A disabled overlay still closes by Escape and by a press outside where its policy says so,
    /// for both kinds of barrier: the way out is not what disabling takes.
    #[test]
    fn a_disabled_overlay_keeps_its_way_out() {
        #[derive(Clone, Copy, Debug)]
        enum Way {
            Escape,
            Press,
        }
        let [root_id, barrier_id] = ["test.overlay", "test.barrier"].map(WidgetId::from_hash);
        for policy in [ClickOutside::Dismiss, ClickOutside::Block] {
            for barrier in [Barrier::Root(policy), Barrier::Surface(barrier_id, policy)] {
                for way in [Way::Escape, Way::Press] {
                    let record = |ui: &mut Ui| {
                        Panel::vstack()
                            .auto_id()
                            .disabled(true)
                            .show(ui, |ui| {
                                let root = Widget::zstack().id(root_id).sense(Sense::CLICK);
                                let mut root = match barrier {
                                    Barrier::Root(_) => root.size(SizeSpec::FILL),
                                    _ => root.size(10.0),
                                };
                                let spec = OverlaySpec {
                                    layer: Layer::Modal,
                                    anchor: None,
                                    barrier,
                                };
                                OverlayScope::claim(ui, spec, &mut root)
                                    .record(ui, |ui| root.record(ui, None, |_| {}))
                                    .close
                            })
                            .inner
                    };
                    let mut h = Harness::mono(UVec2::new(200, 100));
                    h.frame_value(record);
                    assert_eq!(h.frame_value(record), None, "{barrier:?}: at rest");
                    match way {
                        Way::Escape => h.key(Key::Escape),
                        Way::Press => h.click(Vec2::new(100.0, 50.0)),
                    };
                    let want = (policy == ClickOutside::Dismiss).then_some(OverlayClose::Dismissed);
                    assert_eq!(h.frame_value(record), want, "{barrier:?} by {way:?}");
                }
            }
        }
    }
}
