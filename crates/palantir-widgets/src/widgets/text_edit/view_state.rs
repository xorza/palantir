//! The editor's viewport: where the text block is scrolled to, and when the caret
//! blinks.

use std::mem;
use std::num::NonZeroU32;
use std::time::Duration;

use glam::Vec2;

use crate::widgets::scroll::pan_axes::PanAxes;
use crate::widgets::scroll::scroll_state::{ScrollState, WheelPan};
use crate::widgets::scroll::scrollbars_def::{PanBand, ScrollBounds};
use crate::widgets::text_edit::text_geometry::TextGeometry;
use palantir_core::{
    Axis, MotionRole, PaintAnimation, PaintCurve, PaintRepeat, Sense, Size, Spacing, TextPos,
};

const BLINK_HALF: Duration = Duration::from_millis(500);
const BLINK_STOP_AFTER_IDLE: Duration = Duration::from_secs(30);

#[derive(Clone, Default, Debug)]
pub(super) struct ViewState {
    /// The [`ScrollState`] a [`Scroll`](crate::Scroll) viewport keeps: a field is a scrolling
    /// viewport over its own text.
    pub(super) scroll: ScrollState,
    /// What the wheel turned over the field and no record moved the view by yet: its range is known
    /// once the text is shaped. In logical px, its sign the offset's.
    pub(super) wheel: Vec2,
    pub(super) last_caret_change: Duration,
    followed: Option<Followed>,
    seen: Option<SeenEdit>,
}

/// The edit as a record saw it: another one restarts the caret's blink.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SeenEdit {
    pub(super) caret: TextPos,
    pub(super) selection: Option<usize>,
    pub(super) revision: u64,
    pub(super) in_session: bool,
}

/// Where the view last brought the caret into sight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Followed {
    /// Its side too, as one byte can sit on two rows.
    caret: TextPos,
    viewport: Size,
    /// The offset it left, after the clamp: another one now is the wheel's, which stands.
    offset: Vec2,
}

impl ViewState {
    /// Move the offset by what the wheel turned, then keep the caret visible. The field pans
    /// exactly one axis; the other is pinned by handing the solver no content on it. The caret
    /// pulls the view only when it moved, the buffer changed, a session just began, or the box
    /// changed under a view that still stands where the caret pulled it: following it every frame
    /// would undo a wheel scroll.
    ///
    /// Returns the wheel axes the scroll can pan; the container behind gets the rest.
    fn update_scroll(&mut self, input: ViewUpdateInput) -> Sense {
        let layout = input.geometry.layout;
        let axes = if layout.multiline {
            PanAxes::Vertical
        } else {
            PanAxes::Horizontal
        };
        let Some(viewport) = input.viewport else {
            // No box yet, so no overflow to read: claim the axis the field pans. The offset stands,
            // as an icon that comes or goes gives the text another box under the same view.
            return if layout.multiline {
                Sense::SCROLL_Y
            } else {
                Sense::SCROLL_X
            };
        };
        let caret = input.geometry.caret_pos;
        let bounds = ScrollBounds {
            content: input.geometry.scroll_content(),
            viewport,
            content_margin: Spacing::ZERO,
        };
        // A plain vertical wheel over a single-line field arrives on x already (routing).
        self.scroll.apply_wheel_pan(WheelPan {
            bounds,
            axes,
            delta: mem::take(&mut self.wheel),
            band: PanBand::Natural,
        });
        let offset = self.scroll.offset();
        let begun = input.edit.in_session && self.seen.is_none_or(|seen| !seen.in_session);
        let follow_caret = begun
            || self
                .seen
                .is_some_and(|seen| seen.revision != input.edit.revision)
            || self.followed.is_none_or(|last| {
                last.caret != input.caret || (last.viewport != viewport && last.offset == offset)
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
        self.scroll.settle(bounds, PanBand::Natural);
        if follow_caret {
            self.followed = Some(Followed {
                caret: input.caret,
                viewport,
                offset: self.scroll.offset(),
            });
        }
        self.scroll.wheel_sense(bounds, axes, PanBand::Natural)
    }

    pub(super) fn update(&mut self, input: ViewUpdateInput) -> ViewUpdate {
        let wheel_axes = self.update_scroll(input);
        if input.edit.in_session && self.seen != Some(input.edit) {
            self.last_caret_change = input.now;
        }
        self.seen = Some(input.edit);
        // The idle cutoff is the anim's to apply: blink wakes paint without recording, so this
        // line would stop running long before it.
        let caret_animation = input.edit.in_session.then_some(
            PaintAnimation::alpha(0.0, 1.0)
                .with_period(BLINK_HALF * 2)
                .with_steps(NonZeroU32::new(2).unwrap())
                .with_repeat(PaintRepeat::Settle {
                    started_at: self.last_caret_change,
                    after: BLINK_STOP_AFTER_IDLE,
                })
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
    /// This pass's measured geometry, carried whole so no caller can pair a caret from one
    /// measurement with a content size from another.
    pub(super) geometry: TextGeometry,
    /// The view over the text, `None` before the field is arranged.
    pub(super) viewport: Option<Size>,
    /// The caret as shown, inside a composition while there is one.
    pub(super) caret: TextPos,
    pub(super) edit: SeenEdit,
    pub(super) now: Duration,
}
