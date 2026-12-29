//! Widget-owned scroll interaction state. Layout measurements enter each input step as ephemeral
//! [`ScrollBounds`], not retained state.

use std::ops::{Range, RangeInclusive};

use glam::Vec2;

use crate::widgets::axis;
use crate::widgets::domain;
use crate::widgets::scroll::pan_axes::PanAxes;
use crate::widgets::scroll::scrollbars_def::{BarGeometry, PanBand, ScrollBounds};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use palantir_core::{
    Axis, Display, Drag, DragPhase, ScrollDelta, Sense, Size, TranslateScale, WheelDelta, WidgetId,
    ZoomFactor,
};

/// The farthest an offset no box clamps is held, px: past any content, and finite at any zoom and
/// display scale, so neither a pan to the end asked every frame nor a jump there overflows.
const HELD_MAX: f32 = 1e18;

/// The zooms a scroll holds between frames: wide of any [`ZoomConfig`] in use, and near enough to
/// each other that an offset at [`HELD_MAX`] stays finite as it is restated from one to another.
const HELD_ZOOM: RangeInclusive<f32> = 1e-9..=1e9;

/// One page along a viewport `view` long, as far as a wheel turns it.
pub(super) const fn page_step(view: f32) -> f32 {
    let page = ScrollDelta {
        wheel: WheelDelta {
            pages: Vec2::X,
            ..WheelDelta::ZERO
        },
        ..ScrollDelta::NONE
    };
    page.pan(0.0, Size::new(view, 0.0)).x
}

/// Where a viewport is scrolled to, and the interaction state that moves it.
///
/// Every viewport stores its offset here, `Scroll` and `TextEdit`'s text viewport alike: the
/// offset, the band `Self::settle` holds it in, and the content transform are one
/// implementation.
#[derive(Clone, Copy, Debug)]
pub struct ScrollState {
    offset: Vec2,
    zoom: f32,
    drag_anchor: Option<DragAnchor>,
    /// The descendant that held focus last frame, so focus that moves to another one reveals it
    /// once and a scroll away from it stays.
    pub(super) focus_seen: Option<WidgetId>,
    /// [`Scroll::reveal_first`](crate::Scroll) did its one reveal.
    pub(super) first_revealed: bool,
    /// What the app asked since the last record, which the next one carries out.
    pub(super) asked: Asked,
}

/// The moves an app asked of a scroll by its id. They wait for its record, which alone knows the
/// [`ZoomConfig`] and the axes they go through.
#[derive(Clone, Copy, Debug)]
pub(super) struct Asked {
    pub(super) pan: Vec2,
    pub(super) zoom: ZoomFactor,
    pub(super) reveal: Option<AskedReveal>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct AskedReveal {
    pub(super) child: WidgetId,
    /// A record found no rect of the child and took another pass, which has the one of a child
    /// that came with the ask.
    pub(super) waited: bool,
}

impl Default for Asked {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: ZoomFactor::ONE,
            reveal: None,
        }
    }
}

/// Where a live thumb drag started, so cumulative drag deltas compose against a stable snapshot
/// rather than the moving offset.
#[derive(Clone, Copy, Debug)]
struct DragAnchor {
    axis: Axis,
    /// The origin in the bar's domain (`[0, max_off]`), not the offset's.
    start: f32,
    /// The drag's travel along the axis that `start` was read at.
    from: f32,
    /// The arranged scale `from` was read in.
    scale: Option<f32>,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.0,
            drag_anchor: None,
            focus_seen: None,
            first_revealed: false,
            asked: Asked::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WheelPan {
    pub(crate) bounds: ScrollBounds,
    pub(crate) axes: PanAxes,
    pub(crate) delta: Vec2,
    pub(crate) band: PanBand,
}

/// The offset range a scrollbar can express: `[0, max_off]`.
///
/// Narrower than the wheel's range: `content_margin` opens a band below zero that a thumb does
/// not show ([`Scroll::content_margin`](crate::Scroll::content_margin)). Each interaction path
/// naming the ends itself is how a drag anchored in the wheel's domain and clamped in the bar's
/// goes unnoticed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BarDomain {
    max_off: f32,
}

impl BarDomain {
    #[inline]
    pub(super) const fn new(max_off: f32) -> Self {
        Self { max_off }
    }

    #[inline]
    pub(super) const fn clamp(self, offset: f32) -> f32 {
        offset.clamp(0.0, self.max_off)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ThumbTravel {
    pub(super) factor: f32,
    pub(super) domain: BarDomain,
}

impl ThumbTravel {
    /// The drag mapping for the bar `thumb`. The denominator is the travel of the geometry that
    /// placed the thumb, not the raw track, which differs by the track's floor.
    pub(super) const fn of(thumb: BarGeometry) -> Self {
        Self {
            factor: domain::share_of(thumb.max_offset, thumb.travel),
            domain: BarDomain::new(thumb.max_offset),
        }
    }
}

/// The pan that brings `span` into a view `extent` long at `offset`, as CSSOM's
/// `scrollIntoView` aligns at `nearest`
/// (<https://drafts.csswg.org/cssom-view/#element-scrolling-members>): none while it is in view
/// or covers the view; else the edge it crosses aligns with the view's, unless the span is
/// longer than the view, which aligns its other edge.
pub(crate) fn reveal_pan(span: Range<f32>, offset: f32, extent: f32) -> f32 {
    let start_out = span.start < offset;
    let end_out = span.end > offset + extent;
    let fits = span.end - span.start <= extent;
    let align_start = span.start - offset;
    let align_end = span.end - (offset + extent);
    match (start_out, end_out) {
        (true, true) | (false, false) => 0.0,
        (true, false) if fits => align_start,
        (true, false) => align_end,
        (false, true) if fits => align_end,
        (false, true) => align_start,
    }
}

impl ScrollState {
    pub(crate) const fn offset(&self) -> Vec2 {
        self.offset
    }

    pub(crate) const fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Pan to `offset`, read as `Self::offset` reads it. Clamped to `HELD_MAX` alone: a
    /// settled viewport clamps it on its next input step.
    pub fn set_offset(&mut self, offset: Vec2) {
        self.offset = offset.clamp(Vec2::splat(-HELD_MAX), Vec2::splat(HELD_MAX));
    }

    /// Bring the stored zoom inside what `config` allows, `1` without one, holding the content
    /// point at the viewport's corner still. A zoom outlives the config it was set under.
    pub(super) fn coerce_zoom(&mut self, config: Option<ZoomConfig>) {
        self.set_zoom(config.map_or(1.0, |config| config.clamp(self.zoom)));
    }

    /// Drop the offset along an axis `axes` does not pan. An offset outlives the axes it was set
    /// under, as the zoom its config.
    pub(super) fn coerce_axes(&mut self, axes: PanAxes) {
        for (axis, offset) in [(Axis::X, &mut self.offset.x), (Axis::Y, &mut self.offset.y)] {
            if !axes.pans(axis) {
                *offset = 0.0;
            }
        }
    }

    /// Zoom to `zoom`, clamped into [`HELD_ZOOM`], holding the content point at the viewport's corner
    /// still.
    pub(crate) fn set_zoom(&mut self, zoom: f32) {
        debug_assert!(zoom > 0.0, "a zoom is positive: {zoom}");
        let zoom = zoom.clamp(*HELD_ZOOM.start(), *HELD_ZOOM.end());
        if zoom != self.zoom {
            self.set_offset(self.offset * (zoom / self.zoom));
            self.zoom = zoom;
        }
    }

    /// Scale by `zoom_delta`, clamped into `config`'s range, holding the content point under
    /// `pivot` (measured from the content origin) still. The stored zoom is already inside that
    /// range ([`Self::coerce_zoom`]), so positive.
    pub(super) fn apply_zoom(&mut self, config: ZoomConfig, pivot: Vec2, zoom_delta: f32) {
        let new_zoom = config.clamp(self.zoom * zoom_delta);
        let zoom_ratio = new_zoom / self.zoom;
        if !domain::is_approx_zero(zoom_ratio - 1.0) {
            self.offset = (self.offset + pivot) * zoom_ratio - pivot;
            self.zoom = new_zoom;
        }
    }

    /// The wheel sense of `axis` alone.
    pub(super) const fn sense_along(axis: Axis) -> Sense {
        match axis {
            Axis::X => Sense::SCROLL_X,
            Axis::Y => Sense::SCROLL_Y,
        }
    }

    /// The wheel axes a viewport panning `axes` in `band` can move along inside `bounds`: where
    /// content overflows at this zoom, or a content margin widens the range. An axis it cannot pan
    /// lets the wheel reach the container behind. One that zooms takes every axis it pans, as the
    /// wheel zooms it whatever fits.
    pub(crate) fn wheel_sense(&self, bounds: ScrollBounds, axes: PanAxes, band: PanBand) -> Sense {
        let range = bounds.offsets(self.zoom, PanBand::Natural);
        let mut sense = Sense::NONE;
        for axis in [Axis::X, Axis::Y] {
            let moves = match band {
                PanBand::ZoomRubberBand => true,
                PanBand::Natural => axis::main_v(axis, range.hi) > axis::main_v(axis, range.lo),
            };
            sense.set(Self::sense_along(axis), axes.pans(axis) && moves);
        }
        sense
    }

    /// Move by `pan.delta` on each panned axis, clamped into `pan.band`. An offset already outside
    /// the band is not pulled in, only kept from going further out.
    pub(crate) fn apply_wheel_pan(&mut self, pan: WheelPan) {
        let bounds = pan.bounds.offsets(self.zoom, pan.band);
        if pan.axes.pans(Axis::X) && pan.delta.x != 0.0 {
            let lo = self.offset.x.min(bounds.lo.x);
            let hi = self.offset.x.max(bounds.hi.x);
            self.offset.x = (self.offset.x + pan.delta.x).clamp(lo, hi);
        }
        if pan.axes.pans(Axis::Y) && pan.delta.y != 0.0 {
            let lo = self.offset.y.min(bounds.lo.y);
            let hi = self.offset.y.max(bounds.hi.y);
            self.offset.y = (self.offset.y + pan.delta.y).clamp(lo, hi);
        }
    }

    /// Move by `delta` on each axis `axes` pans, with no box to clamp in.
    pub(super) fn pan_boxless(&mut self, axes: PanAxes, delta: Vec2) {
        let along = |axis: Axis| {
            if axes.pans(axis) {
                axis::main_v(axis, delta)
            } else {
                0.0
            }
        };
        self.set_offset(self.offset + Vec2::new(along(Axis::X), along(Axis::Y)));
    }

    /// Pan along `axis` by [`reveal_pan`] of `span` in the `extent` the viewport shows.
    pub(crate) fn reveal(&mut self, axis: Axis, span: Range<f32>, extent: f32) {
        let offset = match axis {
            Axis::X => &mut self.offset.x,
            Axis::Y => &mut self.offset.y,
        };
        *offset += reveal_pan(span, *offset, extent);
    }

    /// Hold the offset where `bounds` lets one rest in `band` ([`ScrollBounds::settled`]).
    pub(crate) fn settle(&mut self, bounds: ScrollBounds, band: PanBand) {
        self.offset = bounds.settled(self.offset, self.zoom, band);
    }

    /// The transform a viewport applies to its content: the offset negated, at the current zoom,
    /// scaled about `content_origin`, not the node's `layout_rect.min` where cascade anchors
    /// scale, which would grow the padding with zoom and move offset 0 off the content's start.
    ///
    /// The translation lands as `display` lands one ([`Display::land_translation`]), so unzoomed
    /// content stays on its pixels at any offset.
    pub(crate) fn transform(&self, content_origin: Vec2, display: Display) -> TranslateScale {
        let translation = content_origin * (1.0 - self.zoom) - self.offset;
        TranslateScale::new(display.land_translation(translation), self.zoom)
    }

    /// Move the offset with `drag` of the thumb on `axis`, whose bar maps it by `travel`. `scale` is
    /// the arranged one, in whose px the drag's travel is stated: at another than the anchor's the
    /// anchor starts again from where the offset stands, as the bar maps the px it is restated in
    /// by another factor.
    pub(super) fn apply_thumb_drag(
        &mut self,
        axis: Axis,
        drag: Drag,
        travel: Option<ThumbTravel>,
        scale: Option<f32>,
    ) {
        if drag.phase == DragPhase::Started {
            // Projected into the bar domain: the thumb expresses only `[0, max_off]`, so a raw
            // offset below zero (in a `content_margin` band) would spend the gesture's start
            // climbing back to 0.
            let start = axis::main_v(axis, self.offset);
            self.drag_anchor = Some(DragAnchor {
                axis,
                start: travel.map_or(start, |t| t.domain.clamp(start)),
                from: 0.0,
                scale,
            });
        }
        let Some(mut anchor) = self.drag_anchor.filter(|a| a.axis == axis) else {
            return;
        };
        if drag.is_ended() {
            self.drag_anchor = None;
        }
        let Some(travel) = travel else {
            // The bar lost its geometry mid-drag. A drag's delta is cumulative from the press, so
            // a resumed anchor would apply all the travel at once; drop it: the bar moves again on
            // the next press.
            self.drag_anchor = None;
            return;
        };
        let delta = axis::main_v(axis, drag.travel);
        if anchor.scale != scale {
            anchor = DragAnchor {
                axis,
                start: travel.domain.clamp(axis::main_v(axis, self.offset)),
                from: delta,
                scale,
            };
            if !drag.is_ended() {
                self.drag_anchor = Some(anchor);
            }
        }
        let target = anchor.start + (delta - anchor.from) * travel.factor;
        let clamped = travel.domain.clamp(target);
        match axis {
            Axis::X => self.offset.x = clamped,
            Axis::Y => self.offset.y = clamped,
        }
    }

    /// A click at `click_main` along the track of the bar `thumb` pages toward it as Page Up and
    /// Down do; a click on the thumb does nothing.
    pub(super) fn apply_track_page(&mut self, axis: Axis, thumb: BarGeometry, click_main: f32) {
        let cur = axis::main_v(axis, self.offset);
        // Both directions clamp through the bar domain so the thumb can follow.
        let domain = BarDomain::new(thumb.max_offset);
        let page = page_step(thumb.view);
        let next = if click_main < thumb.thumb_offset {
            domain.clamp(cur - page)
        } else if click_main > thumb.thumb_offset + thumb.thumb_size {
            domain.clamp(cur + page)
        } else {
            cur
        };
        match axis {
            Axis::X => self.offset.x = next,
            Axis::Y => self.offset.y = next,
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::widgets::scroll::scroll_state::ScrollState;

    impl ScrollState {
        pub(crate) fn drag_anchor_is_none(&self) -> bool {
            self.drag_anchor.is_none()
        }
    }
}
