//! The editor's viewport: where the text block is scrolled to, and when the caret
//! blinks.

use crate::animation::motion_role::MotionRole;
use crate::animation::paint_curve::PaintCurve;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::scene::scrollbars_def::ScrollBounds;
use crate::shape::paint_animation::PaintAnimation;
use crate::shape::paint_animation::PaintRepeat;
use crate::text::text_pos::TextPos;
use crate::widgets::scroll::scroll_state::{PanBand, ScrollState, WheelPan};
use crate::widgets::text_edit::text_geometry::TextGeometry;
use glam::Vec2;
use std::num::NonZeroU32;
use std::time::Duration;

const BLINK_HALF: Duration = Duration::from_millis(500);
const BLINK_STOP_AFTER_IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Default, Debug)]
pub(super) struct ViewState {
    /// Written only by [`Self::roll_session`], which also reads the edges out of it, and by
    /// [`Self::forget_session`]. The frame makes a gap read as no session, for a field its caller
    /// stops recording without saying so.
    last_pass: SessionPass,
    /// The [`ScrollState`] a [`Scroll`](crate::Scroll) viewport keeps: a field is a scrolling
    /// viewport over its own text.
    pub(super) scroll: ScrollState,
    pub(super) block_offset: Vec2,
    pub(super) last_caret_change: Duration,
    /// The caret the view last scrolled to, its side too, as one byte can sit on two rows.
    /// Compared against the current one, not the pass's `caret_moved`, which misses a caller
    /// shortening the bound `String`.
    last_followed_caret: TextPos,
}

impl ViewState {
    /// Whether the field's pass on the record frame before `frame` ended in a session; one that
    /// did not record then was in none. The input pass needs it before this frame's session is
    /// final.
    pub(super) const fn was_in_session(&self, frame: u64) -> bool {
        let SessionPass { held, frame: at } = self.last_pass;
        // A second pass of one frame reads the first's.
        held && (at == frame || at + 1 == frame)
    }

    /// Roll onto a session `held` or not as of record frame `frame` and report the edges crossed.
    pub(super) const fn roll_session(&mut self, held: bool, frame: u64) -> SessionEdges {
        let was = self.was_in_session(frame);
        self.last_pass = SessionPass { held, frame };
        SessionEdges {
            gained: held && !was,
            lost: was && !held,
        }
    }

    pub(super) const fn forget_session(&mut self) {
        self.last_pass = SessionPass {
            held: false,
            frame: 0,
        };
    }

    /// Fold this frame's wheel delta into the offset, then keep the caret visible. The field pans
    /// exactly one axis; the other is pinned by handing the solver no content on it. The caret
    /// pulls the view only when it moved, the buffer changed, or a session just began: following
    /// it every frame would undo a wheel scroll.
    ///
    /// Returns the wheel axes the scroll can pan; the container behind gets the rest.
    fn update_scroll(&mut self, input: ViewUpdateInput) -> Sense {
        let layout = input.geometry.layout;
        let axes = if layout.multiline {
            ScrollAxes::VERTICAL
        } else {
            ScrollAxes::HORIZONTAL
        };
        let Some(viewport) = layout.inner.map(|rect| rect.size) else {
            self.scroll = ScrollState::default();
            // No box yet, so no overflow to read: claim the axis the field pans.
            return if layout.multiline {
                Sense::SCROLL_Y
            } else {
                Sense::SCROLL_X
            };
        };
        let caret = input.geometry.caret_pos;
        let follow_caret =
            input.caret != self.last_followed_caret || input.changed || input.session_gained;
        self.last_followed_caret = input.caret;
        let bounds = ScrollBounds {
            // A single line reserves room for the caret past its last glyph.
            content: if layout.multiline {
                Size::new(0.0, input.geometry.content_size.h)
            } else {
                Size::new(input.geometry.content_size.w + layout.caret_reserve(), 0.0)
            },
            viewport,
            content_margin: Spacing::ZERO,
        };
        // A plain vertical wheel over a single-line field arrives on x already (routing).
        self.scroll.apply_wheel_pan(WheelPan {
            bounds,
            axes,
            delta: input.wheel,
            band: PanBand::Natural,
        });
        if follow_caret {
            if layout.multiline {
                // A caret's vertical extent is its line height; the caret-room reserve is
                // slack on this axis.
                let span = caret.y_top..caret.y_top + caret.line_height;
                self.scroll.reveal(Axis::Y, span, viewport.h);
            } else {
                let span = caret.x..caret.x + layout.caret_room;
                let extent = (viewport.w - layout.caret_room).max(0.0);
                self.scroll.reveal(Axis::X, span, extent);
            }
        }
        self.scroll.clamp_to_natural(bounds);
        self.scroll.wheel_sense(bounds, axes)
    }

    pub(super) fn update(&mut self, input: ViewUpdateInput) -> ViewUpdate {
        let wheel_axes = self.update_scroll(input);
        if input.in_session && (input.caret_moved || input.changed || input.session_gained) {
            self.last_caret_change = input.now;
        }
        self.block_offset = input.geometry.block_offset;
        // The idle cutoff is the anim's to apply: blink wakes paint without recording, so this
        // line would stop running long before it.
        let caret_animation = input.in_session.then_some(
            PaintAnimation::alpha(0.0, 1.0)
                .with_started_at(self.last_caret_change)
                .with_period(BLINK_HALF * 2)
                .with_steps(NonZeroU32::new(2).unwrap())
                .with_repeat(PaintRepeat::Settle(BLINK_STOP_AFTER_IDLE))
                .with_curve(PaintCurve::SQUARE)
                .with_motion(MotionRole::Essential),
        );
        ViewUpdate {
            caret_animation,
            wheel_axes,
        }
    }
}

/// What a frame's view update leaves for the field to record.
#[derive(Clone, Copy, Debug)]
pub(super) struct ViewUpdate {
    pub(super) caret_animation: Option<PaintAnimation>,
    /// The wheel axes the field can pan; a wheel on the others reaches the container behind.
    pub(super) wheel_axes: Sense,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ViewUpdateInput {
    /// This pass's measured geometry, carried whole so the view reserves caret room through the
    /// same [`caret_reserve`] the content size uses, and no caller can pair a caret from one
    /// measurement with a content size from another.
    ///
    /// [`caret_reserve`]:
    /// crate::widgets::text_edit::text_layout::TextLayout::caret_reserve
    pub(super) geometry: TextGeometry,
    /// This frame's wheel delta in logical px; sign matches the offset.
    pub(super) wheel: Vec2,
    pub(super) caret: TextPos,
    pub(super) in_session: bool,
    pub(super) caret_moved: bool,
    /// The buffer changed from any source (keys, paste, context menu); wider than the input
    /// pass's `edited`.
    pub(super) changed: bool,
    pub(super) session_gained: bool,
    pub(super) now: Duration,
}

#[derive(Clone, Copy, Debug, Default)]
struct SessionPass {
    held: bool,
    frame: u64,
}

/// Whether an edit session began or ended this pass; see [`ViewState::roll_session`].
#[derive(Clone, Copy, Debug)]
pub(super) struct SessionEdges {
    pub(super) gained: bool,
    pub(super) lost: bool,
}

#[cfg(test)]
mod tests {
    use crate::widgets::text_edit::view_state::ViewState;

    /// A session carries to the next record frame and to a second pass of the same one, and a frame
    /// the field did not record reads as none: a field that resumes after a gap begins a session
    /// again, and one that resumes in none sees no blur. A forgotten session is over at once.
    #[test]
    fn a_frame_the_field_skipped_reads_as_no_session() {
        let mut view = ViewState::default();
        let gained = view.roll_session(true, 5);
        assert!(gained.gained && !gained.lost, "frame 5 gains");
        assert!(view.was_in_session(5), "a second pass of frame 5");
        assert!(view.was_in_session(6), "the next frame");
        assert!(!view.was_in_session(7), "after a skipped frame");

        let resumed = view.roll_session(true, 7);
        assert!(
            resumed.gained && !resumed.lost,
            "a session after a gap is gained"
        );
        view.forget_session();
        assert!(!view.was_in_session(7), "forgotten in its own frame");
        assert!(view.roll_session(true, 8).gained, "the next is its own");
        let mut view = ViewState::default();
        view.roll_session(true, 5);
        let unseen = view.roll_session(false, 9);
        assert!(!unseen.gained && !unseen.lost, "no blur after a gap");
        let kept = view.roll_session(false, 10);
        assert!(!kept.lost, "still none");
    }
}
