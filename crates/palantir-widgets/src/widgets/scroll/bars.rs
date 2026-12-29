//! The scrollbar overlay: what it reserves from the viewport, the per-axis
//! track/thumb pair.

use crate::widgets::axis;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::pan_axes::PanAxes;
use crate::widgets::scroll::scroll_moves::ScrollMoves;
use crate::widgets::scroll::scrollbars_def::ScrollbarsDef;
use crate::widgets::scroll::viewports::Viewport;
use palantir_core::widget::{PlacedChildren, Recorder, Widget};
use palantir_core::{
    Axis, Chrome, Configure, Corners, Rect, Response, ScrollbarTheme, Sense, SizeSpec, Spacing,
    WidgetId,
};

/// One scrollbar axis: the two overlay leaves and last frame's interaction on the thumb.
#[derive(Copy, Clone, Debug)]
struct BarAxis {
    track_id: WidgetId,
    thumb_id: WidgetId,
    thumb: Response,
}

impl BarAxis {
    /// Emit this axis's track leaf (`Sense::CLICK`) and thumb leaf (`Sense::DRAG`, on top).
    /// Neither carries size or position: [`place_bars`] gives both.
    ///
    /// Both are recorded in every frame, one axis unused among them, so each keeps its id and its
    /// place among the children as the overflow comes and goes. The track stays a leaf even at zero
    /// alpha so the click-to-page surface remains, as in OS scrollbars.
    fn record(&self, ui: &mut Recorder, theme: &ScrollbarTheme) {
        let radius = Corners::all(theme.thickness * 0.5);
        let track = Widget::leaf().id(self.track_id).sense(Sense::CLICK);
        let track_chrome = (!theme.track.is_noop()).then(|| Chrome::rounded(theme.track, radius));
        track.record(ui, track_chrome.as_ref(), |_| {});

        let fill = if self.thumb.left.travel().is_some() || self.thumb.is_pressed() {
            theme.thumb_active
        } else if self.thumb.is_hovered() {
            theme.thumb_hovered
        } else {
            theme.thumb
        };
        let thumb = Widget::leaf().id(self.thumb_id).sense(Sense::DRAG);
        let chrome = Chrome::rounded(fill, radius);
        thumb.record(ui, Some(&chrome), |_| {});
    }
}

/// Both scrollbars: ids, last frame's interaction, and the paint theme.
#[derive(Debug)]
pub(super) struct Bars {
    theme: ScrollbarTheme,
    v: BarAxis,
    h: BarAxis,
}

impl Bars {
    /// Last frame's responses of the bars of the scroll `scroll` answers for, with the scroll's
    /// own `disabled` folded in: the cascade reaches the bars with it a frame later.
    pub(super) fn read(ui: &mut Recorder, scroll: &Response, theme: ScrollbarTheme) -> Self {
        let scroll_id = Scroll::viewport_id(scroll.id);
        let disabled = scroll.disabled;
        let mut axis = |track: &str, thumb: &str| {
            let (track_id, thumb_id) = (scroll_id.with(track), scroll_id.with(thumb));
            BarAxis {
                track_id,
                thumb_id,
                thumb: Widget::leaf().id(thumb_id).disabled(disabled).response(ui),
            }
        };
        Self {
            theme,
            v: axis("vtrack", "vthumb"),
            h: axis("htrack", "hthumb"),
        }
    }

    /// The axes in the order their leaves record, as [`place_bars`] reads them: vertical track and
    /// thumb, then horizontal.
    const fn axes(&self) -> [(Axis, &BarAxis); 2] {
        [(Axis::Y, &self.v), (Axis::X, &self.h)]
    }

    /// Have the bar of each axis `scroll`, whose viewport is `viewport`, pans move it.
    pub(super) fn take_input(&self, ui: &mut Recorder, scroll: Response, viewport: Viewport) {
        for (axis, bar) in self.axes() {
            if viewport.frame.axes.pans(axis) {
                ScrollMoves::take_bar(ui, scroll, viewport, axis, bar.track_id, bar.thumb_id);
            }
        }
    }

    /// Record the bars over `viewport`, the scroll's, as a sibling after it: painted after it by
    /// record order, hit-tested above it by cascade order.
    pub(super) fn record(&self, ui: &mut Recorder, viewport: WidgetId, def: ScrollbarsDef) {
        let mut overlay = Widget::placed()
            .id(viewport.with("bars"))
            .size(SizeSpec::FILL);
        overlay.place_by(ui, Some(viewport), def, place_bars);
        overlay.record(ui, None, |ui| {
            for (_, bar) in self.axes() {
                bar.record(ui, &self.theme);
            }
        });
    }
}

/// The bars where the content overflows its view, in the order of [`Bars::axes`]: a thumb's extent is
/// a share of the content, unknown while the scroll records. Each stands in the strip at the far edge
/// that [`BarMode::gutter`] set aside.
fn place_bars(def: &ScrollbarsDef, children: &mut PlacedChildren<'_>) {
    let size = children.size;
    let content = children.content.expect("the bars name their viewport");
    let [v_track, v_thumb, h_track, h_thumb] = &mut *children.rects else {
        unreachable!("a track and a thumb for each axis");
    };
    for (axis, track, thumb) in [(Axis::Y, v_track, v_thumb), (Axis::X, h_track, h_thumb)] {
        let Some(bar) = def.thumb(axis, size, content) else {
            continue;
        };
        let cross = axis::cross(axis, size) - def.bar_thickness;
        let along = |start: f32, length: f32| {
            let min = axis::compose_point(axis, start, cross);
            let size = axis::compose_point(axis, length, def.bar_thickness);
            Rect::new(min.x, min.y, size.x, size.y)
        };
        *track = along(bar.start, bar.length);
        *thumb = along(bar.start + bar.thumb_offset, bar.thumb_size);
    }
}

/// How the scrollbars relate to the content area on the pan axes.
///
/// - [`Self::Reserved`] (default): the gutter always takes a strip of the cross
///   axis (`theme.scrollbar.thickness + gap`), with the bar drawn inside only on
///   overflow, so a Hug ancestor doesn't shift when overflow toggles.
/// - [`Self::Overlay`]: no gutter; the bar paints **over** the content's
///   far-edge strip on overflow (macOS-style).
/// - [`Self::Hidden`]: no bar, no gutter; wheel, touchpad and keys still pan, for
///   canvas-style scopes.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum BarMode {
    /// A gutter always reserved, with the bar drawn in it on overflow. The default.
    #[default]
    Reserved,
    /// No gutter. The bar paints over the content on overflow.
    Overlay,
    /// No bar and no gutter. Input still pans.
    Hidden,
}

impl BarMode {
    /// The gutter the bars take out of the widget's box: a strip of bar thickness plus gap along
    /// the far edge across each panned axis. Only [`Self::Reserved`] reserves. It doesn't depend
    /// on overflow; the thumb shows only on overflow, decided by the overlay's layout after
    /// measure.
    pub(super) fn gutter(self, axes: PanAxes, theme: &ScrollbarTheme) -> Spacing {
        if self != Self::Reserved {
            return Spacing::ZERO;
        }
        let strip = |axis| {
            if axes.pans(axis) {
                theme.thickness + theme.gap
            } else {
                0.0
            }
        };
        Spacing::new(0.0, 0.0, strip(Axis::Y), strip(Axis::X))
    }
}
