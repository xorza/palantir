//! [`Viewports`]: the scrolls a pass recorded, by which one scroll finds those nested in it.

use std::collections::VecDeque;

use glam::Vec2;

use crate::domain;
use crate::widgets::scroll::PanZoom;
use crate::widgets::scroll::ScrollFrame;
use crate::widgets::scroll::ScrollGeometry;
use crate::widgets::scroll::scroll_state::{ScrollState, WheelPan};
use crate::widgets::scroll::scrollbars_def::PanBand;
use crate::widgets::scroll::zoom_config::ZoomConfig;
use crate::widgets::scroll::zoom_config::ZoomPivot;
use palantir_core::widget::Recorder;
use palantir_core::{Axis, Recording, Rect, WidgetId, Window};

/// Each scroll of the window once, as it was last noted: first those of the last pass that this one
/// has not reached, then those of this one. A scroll is noted before its body, so an outer one
/// stands before the ones inside it.
#[derive(Debug, Default)]
pub(super) struct Viewports {
    rows: VecDeque<Noted>,
}

/// A scroll's last note, and the frame that made it, by which a scroll that is gone drops out.
#[derive(Clone, Copy, Debug)]
struct Noted {
    frame: u64,
    viewport: Viewport,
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

    /// Where the offset `state` holds comes to rest in the box `window` gives the scroll: where it
    /// is, unless the box or the content is another than it was settled in.
    pub(super) fn rests_at(&(viewport, state): &(Self, ScrollState), window: &Window) -> Vec2 {
        let geometry = viewport.frame.measure(window, viewport.id, &state);
        let offset = state.offset();
        geometry.bounds().map_or(offset, |bounds| {
            bounds.settled(offset, state.zoom(), viewport.band())
        })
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
    /// Note a scroll before its body, in `frame`, in place of its last note.
    pub(super) fn note(&mut self, frame: u64, viewport: Viewport) {
        while self.rows.front().is_some_and(|row| row.frame + 1 < frame) {
            self.rows.pop_front();
        }
        // A frame that records as the last did finds each scroll at the front.
        if let Some(at) = self
            .rows
            .iter()
            .position(|row| row.viewport.id == viewport.id)
        {
            self.rows.remove(at);
        }
        self.rows.push_back(Noted { frame, viewport });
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
        self.rows
            .iter()
            .rev()
            .map(|row| row.viewport)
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
        for row in self.rows.iter().rev().map(|row| row.viewport) {
            let Viewport { id, frame, .. } = row;
            let between =
                id != child && id != scroll && ui.is_within(child, id) && ui.is_within(id, scroll);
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

#[cfg(test)]
mod tests {
    use crate::widgets::scroll::ScrollFrame;
    use crate::widgets::scroll::pan_axes::PanAxes;
    use crate::widgets::scroll::viewports::{Viewport, Viewports};
    use palantir_core::{Spacing, WidgetId};

    fn viewport(name: &str) -> Viewport {
        Viewport {
            id: WidgetId::from_hash(name),
            frame: ScrollFrame {
                axes: PanAxes::Vertical,
                reserve: Spacing::ZERO,
                padding: Spacing::ZERO,
                inset: Spacing::ZERO,
                content_margin: Spacing::ZERO,
                bar_thickness: 0.0,
                min_thumb: 0.0,
            },
            zoom: None,
        }
    }

    /// A scroll stands once, behind those the pass has not reached yet, in each pass of a frame;
    /// one that a whole frame did not note is gone at the next.
    #[test]
    fn a_scroll_stands_once_in_the_order_of_its_last_note() {
        let mut viewports = Viewports::default();
        for (frame, name, expected) in [
            (1, "a", &["a"][..]),
            (1, "b", &["a", "b"]),
            (1, "c", &["a", "b", "c"]),
            // A second pass of the frame, with a new one between.
            (1, "a", &["b", "c", "a"]),
            (1, "d", &["b", "c", "a", "d"]),
            (1, "b", &["c", "a", "d", "b"]),
            (1, "c", &["a", "d", "b", "c"]),
            // The next frame loses `d` and `c`.
            (2, "a", &["d", "b", "c", "a"]),
            (2, "b", &["d", "c", "a", "b"]),
            (3, "a", &["b", "a"]),
        ] {
            viewports.note(frame, viewport(name));
            let ids: Vec<_> = viewports.rows.iter().map(|row| row.viewport.id).collect();
            let expected: Vec<_> = expected.iter().map(WidgetId::from_hash).collect();
            assert_eq!(ids, expected, "{name} noted in frame {frame}");
        }
    }
}
