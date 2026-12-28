//! [`Viewports`]: the scrolls a pass recorded, by which one scroll finds those nested in it.

use std::mem;

use glam::Vec2;

use crate::animation::pass_stamp::PassStamp;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::scene::scrollbars_def::PanBand;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widgets::scroll::PanZoom;
use crate::widgets::scroll::ScrollFrame;
use crate::widgets::scroll::ScrollGeometry;
use crate::widgets::scroll::domain;
use crate::widgets::scroll::scroll_state::{ScrollState, WheelPan};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use crate::widgets::scroll::zoom_config::ZoomPivot;

/// The scrolls of the pass whose layout is read and those this pass has so far, each noted before
/// its body, so an outer one stands before the ones inside it.
#[derive(Debug, Default)]
pub(super) struct Viewports {
    stamp: PassStamp,
    cur: Vec<Viewport>,
    last: Vec<Viewport>,
}

/// One noted scroll. It holds what the scroll authored, never what it measured: a geometry noted
/// in the last pass came from the layout of the pass before, and from the offset before that
/// pass's pan.
#[derive(Clone, Copy, Debug)]
pub(super) struct Viewport {
    pub(super) id: WidgetId,
    pub(super) frame: ScrollFrame,
    pub(super) zoom: Option<ZoomConfig>,
}

impl Viewport {
    /// The band this scroll's input pans in.
    pub(super) const fn band(&self) -> PanBand {
        if self.zoom.is_some() {
            PanBand::ZoomRubberBand
        } else {
            PanBand::Natural
        }
    }

    /// Fold `asked` into the offset and the zoom `state` holds. Order matters: they are brought
    /// inside what the scroll authors first, then the pivot-anchored zoom moves the offset, so it
    /// runs before the pan. With no box to settle in, the offset is held as it is.
    pub(super) fn apply(self, state: &mut ScrollState, asked: PanZoom, geometry: ScrollGeometry) {
        let axes = self.frame.axes;
        state.coerce_axes(axes);
        state.coerce_zoom(self.zoom);
        let factor = asked.zoom.get();
        if let Some(config) = self.zoom.filter(|_| !domain::is_approx_zero(factor - 1.0))
            && let Some(center) = geometry.viewport_center()
        {
            let pivot = match config.pivot() {
                ZoomPivot::Pointer => asked
                    .pointer
                    .filter(|&pointer| geometry.holds(pointer))
                    .unwrap_or(center),
                ZoomPivot::Center => center,
            };
            state.apply_zoom(config, pivot - geometry.bars.content_origin(), factor);
        }
        let Some(bounds) = geometry.bounds() else {
            state.pan_boxless(axes, asked.pan);
            return;
        };
        state.apply_wheel_pan(WheelPan {
            bounds,
            axes,
            delta: asked.pan,
            band: self.band(),
        });
        state.settle(bounds, self.band());
    }

    /// Whether the scroll, as last arranged and with the offset and zoom of `state`, has a range to
    /// move in along `axis`.
    fn moves_along(self, window: &Window, state: &ScrollState, axis: Axis) -> bool {
        let geometry = self.frame.measure(window, self.id, state);
        geometry.bounds().is_some_and(|bounds| {
            state
                .wheel_sense(bounds, geometry.bars.axes, self.band())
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
    /// that has somewhere to go. Asked between records by the scroll `own`, whose `state` is lent
    /// to it.
    pub(super) fn key_owner(
        &self,
        window: &Window,
        axis: Axis,
        own: WidgetId,
        state: &ScrollState,
    ) -> Option<WidgetId> {
        self.cur
            .iter()
            .rev()
            .find(|row| {
                let unmoved = ScrollState::default();
                let state = if row.id == own {
                    state
                } else {
                    window.state(row.id).unwrap_or(&unmoved)
                };
                window.is_focus_within(row.id) && row.moves_along(window, state, axis)
            })
            .map(|row| row.id)
    }

    /// Pan each scroll that stands between `scroll` and `child`, innermost first, to show `child`,
    /// and return where it then sits in the layout space of `scroll`'s content, as CSSOM View
    /// [scrolls a target into view](https://drafts.csswg.org/cssom-view/#scroll-a-target-into-view)
    /// through each scrolling box around it. `None` before `child` has a rect.
    pub(super) fn reveal_between(
        &self,
        ui: &mut Recorder,
        scroll: WidgetId,
        child: WidgetId,
    ) -> Option<Rect> {
        let mut rect = ui.response_for(child).layout_rect?;
        for row in self.last.iter().rev() {
            let Viewport { id, frame, .. } = *row;
            let between = id != child
                && id != scroll
                && ui.cascade().is_within(child, id)
                && ui.cascade().is_within(id, scroll);
            if !between {
                continue;
            }
            let state = ui.state::<ScrollState>(id).copied().unwrap_or_default();
            let geometry = frame.measure(ui, id, &state);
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
                        band: row.band(),
                    });
                    state.offset()
                })
            };
            rect = geometry.shown_at(rect, offset);
        }
        Some(rect)
    }
}
