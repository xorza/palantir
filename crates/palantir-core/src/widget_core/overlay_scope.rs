//! [`OverlayScope`] — a dismissible overlay's claim on its layer.

use glam::Vec2;

use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::claim::Claim;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::visibility::Visibility;
use crate::scene::layer::Layer;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::{Recorder, Recording};
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::on::On;
use crate::ui::routing::widget_input::WidgetInput;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widget_core::widget_layout::Leaf;

/// What stands between an overlay's body and the layers below it, and what a press on it and
/// Escape do. Pointer and keys are one decision: an overlay takes both or neither, and one that
/// takes them says what a press outside does.
#[derive(Clone, Copy, Debug)]
pub enum Barrier {
    /// Nothing. The layer is for paint order and flip-to-fit placement; the host underneath
    /// stays live, and a press outside or Escape reaches it.
    None,
    /// The overlay's own root, recorded by the caller (a modal dims the surface here). It takes the
    /// focus too, as it becomes the topmost overlay that does.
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
    const SENSE: Sense = Sense::ABSORB_POINTER.difference(Sense::DRAG);

    /// What the overlay's root claims for it.
    const fn claim(self) -> Claim {
        match self {
            Self::None => Claim::None,
            Self::Root(_) => Claim::KeysAndFocus,
            Self::Surface(..) => Claim::Keys,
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
/// `Popup`, `Modal` and `Tooltip`. A claim
/// silences the layers strictly *below* its own, never its own body, so a `TextEdit` in a popup
/// keeps the keyboard.
///
/// A custom overlay follows the same order: [`Self::claim`] with the root before recording,
/// then [`Self::record`] the body.
#[derive(Debug)]
pub struct OverlayScope {
    owner: WidgetId,
    spec: OverlaySpec,
    /// The overlay shows now and did not in the last pass, not recorded or in a hidden owner.
    opened: bool,
    /// A modal that opened after this light-dismiss overlay closes it this pass (`OverlayStack`).
    cancelled: bool,
    /// The root's, which a barrier of its own takes too.
    visibility: Visibility,
}

impl OverlayScope {
    /// Claim `spec.layer` for `root`, stamping it as the node taking its layer's key scope when
    /// there is a barrier, which cuts every plane below off the keyboard and the pointer
    /// streams; the owner is the root's resolved id. Every class but [`KeyFilter::FOCUS`] is
    /// taken, so a popup under a modal does not dismiss on the same Escape; `FOCUS` stays out so
    /// Tab walks the overlay's own stops.
    ///
    /// A [`Barrier::Root`] root senses as a barrier, on top of what it senses, and as it opens it
    /// closes the light-dismiss overlays open before it. One of those records collapsed, with no
    /// barrier and no claim, and closes as [`OverlayClose::Dismissed`].
    ///
    /// An overlay asked for [at a point](Anchor::at_point) sits there on its first frame, then where
    /// that frame landed it: the window shifts an anchored body to fit each frame, so a body that
    /// grows or shrinks would move under the pointer. Held there, it moves only when it stops fitting
    /// or is asked elsewhere. Win32's `TrackPopupMenu` places a menu at a point once
    /// (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-trackpopupmenu>). A rect
    /// anchor (a list under its button) is placed each frame, flipping to the other side if the body
    /// outgrows one.
    ///
    /// # Panics
    ///
    /// For a `spec.layer` of [`Layer::Main`], which is no overlay ([`Recorder::layer`]).
    #[track_caller]
    pub fn claim(ui: &mut Recorder, mut spec: OverlaySpec, root: &mut Widget) -> Self {
        assert!(spec.layer != Layer::Main, "{}", Layer::MAIN_IS_NO_OVERLAY);
        let owner = root.resolve(ui);
        let shown = Self::was_shown(ui, owner);
        let seen = !ui.recording_inherited().invisible && root.authored().visibility().is_visible();
        let opened = seen && !shown;
        let dismissible = matches!(spec.barrier, Barrier::Surface(_, ClickOutside::Dismiss));
        let cancelled = dismissible && Self::is_cancelled(ui, owner);
        if dismissible && seen && shown && !cancelled {
            ui.parts.overlays.note_recorded(owner);
        }
        if cancelled {
            root.configure().visibility(Visibility::Collapsed);
        } else if let claim = spec.barrier.claim()
            && claim.blocks_below()
        {
            root.configure()
                .input_scope(KeyFilter::ALL.difference(KeyFilter::FOCUS));
            root.node.flags.set_claim(claim);
        }
        if let Barrier::Root(_) = spec.barrier {
            let sense = root.authored().sense().union(Barrier::SENSE);
            root.configure().sense(sense);
            if opened {
                ui.parts.overlays.arm_cancel(owner);
            }
        }
        if let Some(asked) = spec.anchor {
            let margin = root.authored().margin().unwrap_or(Spacing::ZERO);
            spec.anchor = Some(Landing::settle(ui, owner, asked, margin));
        }
        Self {
            owner,
            spec,
            opened,
            cancelled,
            visibility: root.authored().visibility(),
        }
    }

    /// Whether the last pass showed the overlay `owner`: it recorded, and its root is visible.
    fn was_shown(ui: &Recorder, owner: WidgetId) -> bool {
        ui.parts
            .window
            .parts
            .input
            .arranged
            .cascade
            .root_of(owner)
            .is_some()
    }

    /// Whether a modal's cancel closes the light-dismiss overlay `owner` now: it was open before
    /// this frame, and the modal did not open inside it. For what is drawn as open beside it, as the
    /// title of a menu.
    pub fn is_cancelled(ui: &Recorder, owner: WidgetId) -> bool {
        Self::was_shown(ui, owner) && ui.parts.overlays.cancels(owner)
    }

    /// Whether the overlay opens this frame: it shows now, and did not in the last. For what it does
    /// once, as the focus it takes.
    pub const fn is_opening(&self) -> bool {
        self.opened
    }

    /// Lay the barrier down and record `body` into the claimed layer. The response's
    /// [`on_close`](crate::Response::on_close) says how the overlay closes: from a widget of the body that
    /// [closes it](crate::Response::closes_overlay), a press on the barrier or Escape under
    /// [`ClickOutside::Dismiss`], or a `Modal` that opened after a light-dismiss
    /// overlay and not inside it (`OverlayStack`). It is told ahead of the record, so whoever keeps
    /// the overlay open leaves it out of the same frame.
    ///
    /// Escape is the overlay's own scope's, so the one that opened it, with no scope to be granted to
    /// yet, does not close it, nor any while its owner is hidden. The barrier goes down first so it
    /// paints *under* the body (hit-testing runs in reverse, so the body still wins).
    pub fn record<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> Response<OverlayClose, R> {
        let OverlaySpec {
            layer,
            anchor,
            barrier,
        } = self.spec;
        if let Barrier::Surface(id, _) = barrier
            && !self.cancelled
        {
            ui.layer(layer).show(|ui| {
                Widget::new()
                    .id(id)
                    .size(Sizing::FILL)
                    .sense(Barrier::SENSE)
                    .visibility(self.visibility)
                    .record(ui, None, Leaf, |_| {});
            });
        }
        ui.recorder().parts.overlays.enter(self.owner, self.opened);
        let scope = ui.layer(layer);
        let scope = match anchor {
            Some(anchor) => scope.anchor(anchor),
            None => scope,
        };
        let inner = scope.show(body);
        let ui = ui.recorder();
        ui.parts.overlays.leave();
        if self.cancelled {
            ui.parts.overlays.note_cancelled(self.owner);
        } else {
            match barrier {
                Barrier::Root(ClickOutside::Dismiss) => ui.dismiss_by(self.owner, self.owner),
                Barrier::Surface(id, ClickOutside::Dismiss) => ui.dismiss_by(id, self.owner),
                _ => {}
            }
        }
        let owner = ui.response_for(self.owner).making();
        owner
            .handle(ui, On::Input(self.owner), (), hand_over_close)
            .with_inner(inner)
    }
}

/// Where an open overlay asked to sit, and where its first frame landed it.
#[derive(Clone, Copy, Debug)]
struct Landing {
    asked: Anchor,
    landed: Option<Vec2>,
}

impl Landing {
    /// The anchor the overlay `id` records at. One at a point is held where it landed
    /// ([`Anchor::held_at`]); it places the body's `margin` box, so that point is the corner of the
    /// body's rect grown by it.
    fn settle(ui: &mut Recorder, id: WidgetId, asked: Anchor, margin: Spacing) -> Anchor {
        if !asked.is_point() {
            return asked;
        }
        let held = ui
            .state::<Self>(id)
            .copied()
            .filter(|landing| landing.asked == asked);
        let landed = match held {
            Some(Self {
                landed: Some(point),
                ..
            }) => Some(point),
            // The overlay recorded at `asked` last frame, so its rect is where it landed.
            Some(Self { landed: None, .. }) => ui.rect(id).map(|rect| rect.inflated_by(margin).min),
            None => None,
        };
        ui.set_state(id, Self { asked, landed });
        landed.map_or(asked, |point| asked.held_at(point))
    }
}

/// Hands the app how its overlay closes.
fn hand_over_close(
    (): &mut (),
    (): &mut (),
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, OverlayClose>,
) {
    if let WidgetInput::Close(how) = input {
        ctx.events.push(how);
    }
}
