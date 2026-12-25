//! [`Viewports`]: the scrolls a pass recorded, by which one scroll finds those nested in it.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::scene::scrollbars_def::PanBand;
use crate::ui::Ui;
use crate::ui::app::RecordPass;
use crate::widgets::scroll::ScrollFrame;
use crate::widgets::scroll::scroll_state::{ScrollState, WheelPan};
use glam::Vec2;
use std::mem;

/// The scrolls of the pass whose layout is read and those this pass has so far, each noted before
/// its body, so an outer one stands before the ones inside it.
#[derive(Debug, Default)]
pub(super) struct Viewports {
    stamp: PassStamp,
    cur: Vec<Viewport>,
    last: Vec<Viewport>,
}

/// One record pass, told from every other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PassStamp {
    render_frame: u64,
    pass: RecordPass,
}

impl PassStamp {
    pub(super) const fn now(ui: &Ui) -> Self {
        Self {
            render_frame: ui.render_frame_idx(),
            pass: ui.record_pass(),
        }
    }
}

/// One noted scroll. It holds what the scroll authored, never what it measured: a geometry noted
/// in the last pass came from the layout of the pass before, and from the offset before that
/// pass's pan.
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    pub(super) id: WidgetId,
    pub(super) frame: ScrollFrame,
    pub(super) band: PanBand,
}

impl Viewport {
    /// Whether the scroll, as last arranged, has a range to move in along `axis`.
    fn moves_along(self, ui: &Ui, axis: Axis) -> bool {
        let Self { id, frame, band } = self;
        let geometry = frame.measure(ui, id, ui.response_for(id).layout_rect);
        let state = ui.state::<ScrollState>(id).copied().unwrap_or_default();
        geometry.bounds().is_some_and(|bounds| {
            state
                .wheel_sense(bounds, geometry.bars.axes, band)
                .contains(ScrollState::sense_along(axis))
        })
    }
}

impl Viewports {
    /// Note a scroll before its body, in the pass `stamp`. The first note of a new pass makes the
    /// noted rows the last one's.
    pub(super) fn note(&mut self, stamp: PassStamp, viewport: Viewport) {
        if self.stamp != stamp {
            mem::swap(&mut self.cur, &mut self.last);
            self.cur.clear();
            self.stamp = stamp;
        }
        self.cur.push(viewport);
    }

    /// The innermost scroll around focus that can move along `axis`, as the wheel would reach it,
    /// which alone takes that axis's keys: a browser scrolls the innermost scroller around focus
    /// that has somewhere to go.
    pub(super) fn key_owner(&self, ui: &Ui, axis: Axis) -> Option<WidgetId> {
        self.last
            .iter()
            .rev()
            .find(|row| ui.is_focus_within(row.id) && row.moves_along(ui, axis))
            .map(|row| row.id)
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
