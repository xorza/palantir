//! [`Viewports`]: the scrolls a frame recorded, by which one scroll finds those nested in it.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::Ui;
use crate::widgets::scroll::ScrollFrame;
use crate::widgets::scroll::scroll_state::{PanBand, ScrollState, WheelPan};
use glam::Vec2;
use std::mem;

/// The scrolls the last frame recorded and those this one has so far, each noted before its body,
/// so an outer one stands before the ones inside it.
#[derive(Debug, Default)]
pub(super) struct Viewports {
    frame: u64,
    cur: Vec<Viewport>,
    last: Vec<Viewport>,
}

/// One noted scroll. It holds what the scroll authored, never what it measured: a geometry noted
/// last frame came from the layout of the frame before, and from the offset before that frame's
/// pan.
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    pub(super) id: WidgetId,
    pub(super) frame: ScrollFrame,
    pub(super) band: PanBand,
}

impl Viewports {
    /// Note a scroll before its body. The first note of a new `render_frame` makes the noted rows
    /// the last frame's; a second pass over a frame notes its scrolls again, each dropping the rows
    /// from its own on.
    pub(super) fn note(&mut self, render_frame: u64, viewport: Viewport) {
        if self.frame != render_frame {
            mem::swap(&mut self.cur, &mut self.last);
            self.cur.clear();
            self.frame = render_frame;
        }
        if let Some(at) = self.cur.iter().position(|row| row.id == viewport.id) {
            self.cur.truncate(at);
        }
        self.cur.push(viewport);
    }

    /// The innermost scroll that holds focus, itself or within it, which alone takes the scroll
    /// keys, as a browser scrolls the innermost scroller around focus.
    pub(super) fn innermost(&self, ui: &Ui) -> Option<WidgetId> {
        self.last
            .iter()
            .rev()
            .map(|row| row.id)
            .find(|&id| ui.is_focus_within(id))
    }

    /// Pan each scroll that stands between `scroll` and `child`, innermost first, to show `child`,
    /// and return where it then sits in the layout space of `scroll`'s content, as CSSOM View
    /// [scrolls a target into view](https://drafts.csswg.org/cssom-view/#scroll-a-target-into-view)
    /// through each scrolling box around it. `None` before `child` has a rect.
    pub(super) fn reveal_between(
        &self,
        ui: &mut Ui,
        scroll: WidgetId,
        child: WidgetId,
    ) -> Option<Rect> {
        let mut rect = ui.response_for(child).layout_rect?;
        for row in self.last.iter().rev() {
            let Viewport { id, frame, band } = *row;
            let between = id != child
                && id != scroll
                && ui.cascade().is_within(child, id)
                && ui.cascade().is_within(id, scroll);
            if !between {
                continue;
            }
            let geometry = frame.measure(ui, id, ui.response_for(id).layout_rect);
            let Some(bounds) = geometry.bounds() else {
                continue;
            };
            let delta = geometry.reveal_pan(rect);
            let offset = if delta == Vec2::ZERO {
                geometry.bars.offset
            } else {
                ui.with_state::<ScrollState, _>(id, |_, state| {
                    state.apply_wheel_pan(WheelPan {
                        bounds,
                        axes: geometry.bars.axes,
                        delta,
                        band,
                    });
                    state.offset()
                })
            };
            rect = geometry.shown_at(rect, offset);
        }
        Some(rect)
    }
}
