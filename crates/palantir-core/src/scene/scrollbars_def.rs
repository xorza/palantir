//! A bar overlay's definition, and the thumb arithmetic shared by the layout driver and the
//! widget's pointer mapping.

use std::hash::{Hash, Hasher};

use glam::Vec2;

use crate::common::hash::word::Word;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::{self, FloatHash};
use crate::primitives::math::num::F32Px;

/// What a scrollbars overlay places its bars from. The viewport's content extent exists only after
/// measure, so the overlay names the viewport and layout reads the extent then; a widget reads
/// [`Self::thumb`] to map drags and clicks.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarsDef {
    /// The [`Widget::scroll`](crate::widget::Widget::scroll) viewport whose content the bars show,
    /// recorded earlier in the frame.
    pub content: WidgetId,
    pub offset: Vec2,
    pub zoom: f32,
    pub axes: ScrollAxes,
    /// Gutter the bars take out of the overlay's box, per side; independent of overflow, or a `Hug`
    /// ancestor jumps.
    pub reserve: Spacing,
    pub padding: Spacing,
    pub bar_thickness: f32,
    pub min_thumb: f32,
}

/// One bar along its axis, in logical pixels. Thumb size and offset are whole pixels, so paint and
/// pointer mapping cannot disagree by a rounding.
#[doc(hidden)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BarGeometry {
    /// The viewport's extent on this axis, which the thumb is the share of.
    pub view: f32,
    /// Where the track starts in the overlay: the viewport's leading edge.
    pub start: f32,
    /// The track's length: [`Self::view`], less what the other axis's bar covers of it.
    pub length: f32,
    pub thumb_size: f32,
    /// The thumb's start, from the track's.
    pub thumb_offset: f32,
    /// How far the thumb can slide: the track floored to whole pixels, less the thumb. Carried
    /// because the reader has only the unfloored [`Self::length`], which put a drag up to a pixel
    /// off the thumb's real travel.
    pub travel: f32,
    /// The largest offset the bar shows, where the content's far edge meets the view's; the thumb
    /// covers `0.0..=max_offset`. A wheel can go past into a
    /// `Scroll::content_margin` band the thumb does not show.
    pub max_offset: f32,
}

/// Content past its view by no more than this fits: a `Hug` viewport comes back through its padding,
/// and a zoom to fit through its division, a rounding step short, and an `f32` steps by 0.0078 at
/// 100,000 px, while a person scrolls whole pixels. Refused: the crate's 1e-4, which a rounding step
/// passes at 8192 px.
const FIT_TOLERANCE: f32 = 1.0 / 64.0;

/// How far content that measured `content` before `zoom` reaches past a `view`, zero where it fits.
fn overflow_past(content: f32, zoom: f32, view: f32) -> f32 {
    let past = content * zoom - view;
    if past > FIT_TOLERANCE { past } else { 0.0 }
}

/// How far past its content a scroll lets its offset go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanBand {
    /// The overflow, zero for content that fits, widened by the content margin: the band a settled
    /// offset is clamped into.
    Natural,
    /// The raw endpoints a zoomable scroll pans between, keeping the underflow a pivot zoom leaves
    /// on content smaller than the viewport.
    ZoomRubberBand,
}

/// The least and the greatest offset, each axis on its own.
#[derive(Clone, Copy, Debug)]
pub struct OffsetBounds {
    pub lo: Vec2,
    pub hi: Vec2,
}

/// The box an offset is solved in: content, viewport, and how far past either edge the offset may
/// roam.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ScrollBounds {
    pub content: Size,
    pub viewport: Size,
    pub content_margin: Spacing,
}

impl ScrollBounds {
    /// The offsets a scroll pans between at `zoom` in `band`.
    ///
    /// The natural overflow is zero for content that fits, before the margin, so the margin only
    /// widens the range: on the raw overflow it would put the far end before the near one, shoving
    /// the content sideways. A pivot zoom may leave undersized content anywhere between the two raw
    /// ends, so the rubber band takes them as they are, in whichever order they fall.
    pub fn offsets(self, zoom: f32, band: PanBand) -> OffsetBounds {
        let [left, top, right, bottom] = self.content_margin.to_array();
        let leading = Vec2::new(-left, -top) * zoom;
        let trailing = Vec2::new(right, bottom) * zoom;
        let Self {
            content, viewport, ..
        } = self;
        match band {
            PanBand::Natural => OffsetBounds {
                lo: leading,
                hi: trailing
                    + Vec2::new(
                        overflow_past(content.w, zoom, viewport.w),
                        overflow_past(content.h, zoom, viewport.h),
                    ),
            },
            PanBand::ZoomRubberBand => {
                let far = Vec2::from(content) * zoom - Vec2::from(viewport) + trailing;
                OffsetBounds {
                    lo: leading.min(far),
                    hi: leading.max(far),
                }
            }
        }
    }

    /// Whether unzoomed content moves at all: one that fits its view rests at one offset, so no other
    /// view it fits changes what it shows.
    pub(crate) fn pans(self) -> bool {
        let OffsetBounds { lo, hi } = self.offsets(1.0, PanBand::Natural);
        lo != hi
    }

    /// Where a scroll at `offset` rests: in the natural band, clamped into it. One that zooms keeps
    /// its offset wherever some of the content shows, as a zoom about the pointer leaves it past
    /// the band, and comes back into the band along an axis where none does.
    pub fn settled(self, offset: Vec2, zoom: f32, band: PanBand) -> Vec2 {
        let OffsetBounds { lo, hi } = self.offsets(zoom, band);
        let along = |axis: Axis| {
            let at = axis.main_v(offset);
            let rests = match band {
                PanBand::Natural => false,
                PanBand::ZoomRubberBand => !self.strands(axis, at, zoom),
            };
            if rests {
                at
            } else {
                at.clamp(axis.main_v(lo), axis.main_v(hi))
            }
        };
        Vec2::new(along(Axis::X), along(Axis::Y))
    }

    /// Whether `offset` along `axis` leaves content that has a size wholly out of a view that has
    /// one.
    fn strands(self, axis: Axis, offset: f32, zoom: f32) -> bool {
        let (content, view) = (axis.main(self.content) * zoom, axis.main(self.viewport));
        content > 0.0 && view > 0.0 && (offset >= content || offset + view <= 0.0)
    }
}

impl ScrollbarsDef {
    /// The box an offset is solved in, of a scroll arranged at `outer`; `None` where there is none
    /// to hold it, as while the scroll has no size on a panned axis.
    pub fn bounds(
        &self,
        outer: Size,
        content: Size,
        content_margin: Spacing,
    ) -> Option<ScrollBounds> {
        let flat = |axis: Axis| self.axes.pans(axis) && axis.main(outer) <= 0.0;
        if flat(Axis::X) || flat(Axis::Y) {
            return None;
        }
        Some(ScrollBounds {
            content,
            viewport: self.viewport(outer),
            content_margin,
        })
    }

    /// The strip the content occupies in an overlay of size `outer`: less gutter and padding.
    pub fn viewport(&self, outer: Size) -> Size {
        let (reserve, padding) = (self.reserve.sums(), self.padding.sums());
        Size::new(
            (outer.w - reserve.w - padding.w).max(0.0),
            (outer.h - reserve.h - padding.h).max(0.0),
        )
    }

    /// Where the viewport starts in the overlay: past the leading gutter and padding.
    pub fn content_origin(&self) -> Vec2 {
        let leading = |spacing: Spacing| {
            let [left, top, _, _] = spacing.to_array();
            Vec2::new(left, top)
        };
        leading(self.padding) + leading(self.reserve)
    }

    /// Whether `axis` has a bar over a `viewport` of content that measured `content` before zoom:
    /// it pans, the viewport is not empty, and the content overflows it.
    fn shows(&self, axis: Axis, viewport: Size, content: Size) -> bool {
        let view = axis.main(viewport);
        self.axes.pans(axis)
            && view > 0.0
            && overflow_past(axis.main(content), self.zoom, view) > 0.0
    }

    /// The bar on `axis` over content that measured `content` before zoom
    /// ([`Window::scroll_content`](crate::Window::scroll_content)); `None` when the axis does not pan, the
    /// viewport is empty, or the content fits.
    ///
    /// The track runs along the viewport, short of the strip the other axis's bar takes at the
    /// overlay's far edge, so two bars never cross. The thumb is the viewport's share of the
    /// content in it, and slides along its length floored to whole logical pixels.
    pub fn thumb(&self, axis: Axis, outer: Size, content: Size) -> Option<BarGeometry> {
        let viewport = self.viewport(outer);
        if !self.shows(axis, viewport, content) {
            return None;
        }
        let view = axis.main(viewport);
        let content_main = axis.main(content) * self.zoom;
        let covered = if self.shows(axis.other(), viewport, content) {
            let trailing = |spacing: Spacing| {
                let [_, _, right, bottom] = spacing.to_array();
                axis.main_v(Vec2::new(right, bottom))
            };
            (self.bar_thickness - trailing(self.reserve) - trailing(self.padding)).max(0.0)
        } else {
            0.0
        };
        let length = (view - covered).max(0.0);
        // Quantized here, not at paint, so the grabbed bar is the drawn bar. Whole logical pixels
        // because physical snapping rounds a rect's min and max independently
        // (`Rect::scaled_by`), so a thumb on fractional coordinates would change length as it
        // travels. `travel` comes off the same floored length the thumb clamps into: flooring
        // them separately lets a sub-pixel track take the 1 px minimum thumb and place it at -1.
        let floored = length.floor().max(1.0);
        let thumb_size = (view / content_main * length)
            .max(self.min_thumb)
            .fast_round()
            .clamp(1.0, floored);
        let travel = floored - thumb_size;
        let max_offset = overflow_past(axis.main(content), self.zoom, view);
        let fraction = domain::share_of(axis.main_v(self.offset), max_offset).clamp(0.0, 1.0);
        Some(BarGeometry {
            view,
            start: axis.main_v(self.content_origin()),
            length,
            thumb_size,
            thumb_offset: (fraction * travel).fast_round(),
            travel,
            max_offset,
        })
    }

    /// Visual hash for the authoring rollup; fit flags stay out (they size the viewport).
    pub(crate) fn hash_visual<H: Hasher>(&self, h: &mut H) {
        self.content.hash(h);
        self.offset.hash_visual(h);
        h.write_u64(
            Word::new()
                .u32(float_hash::eq_bits(self.zoom))
                .u16(self.axes.pan_bits())
                .get(),
        );
        self.reserve.hash(h);
        self.padding.hash(h);
        h.write_u64(
            Word::new()
                .u32(float_hash::canon_bits(self.bar_thickness))
                .u32(float_hash::canon_bits(self.min_thumb))
                .get(),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::common::hash::Hasher;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::{SizeSpec, Sizing};
    use crate::scene::scrollbars_def::{PanBand, ScrollBounds, ScrollbarsDef};
    use glam::Vec2;
    use std::hash::Hasher as _;

    /// Each field the bars are drawn from moves the visual hash; the axes' fit flags, which size
    /// the viewport, do not.
    #[test]
    fn hash_visual_moves_with_each_drawn_field() {
        let hash = |def: ScrollbarsDef| {
            let mut h = Hasher::new();
            def.hash_visual(&mut h);
            h.finish()
        };
        let base = ScrollbarsDef {
            content: WidgetId::from_hash("view"),
            offset: Vec2::new(0.0, 120.0),
            zoom: 1.0,
            axes: ScrollAxes::VERTICAL,
            reserve: Spacing::new(0.0, 0.0, 8.0, 0.0),
            padding: Spacing::ZERO,
            bar_thickness: 8.0,
            min_thumb: 20.0,
        };
        for (label, other) in [
            (
                "content",
                ScrollbarsDef {
                    content: WidgetId::from_hash("other"),
                    ..base
                },
            ),
            (
                "offset",
                ScrollbarsDef {
                    offset: Vec2::new(0.0, 121.0),
                    ..base
                },
            ),
            ("zoom", ScrollbarsDef { zoom: 2.0, ..base }),
            (
                "pan axes",
                ScrollbarsDef {
                    axes: ScrollAxes::BOTH,
                    ..base
                },
            ),
            (
                "reserve",
                ScrollbarsDef {
                    reserve: Spacing::new(0.0, 0.0, 9.0, 0.0),
                    ..base
                },
            ),
            (
                "padding",
                ScrollbarsDef {
                    padding: Spacing::new(1.0, 1.0, 1.0, 1.0),
                    ..base
                },
            ),
            (
                "bar_thickness",
                ScrollbarsDef {
                    bar_thickness: 9.0,
                    ..base
                },
            ),
            (
                "min_thumb",
                ScrollbarsDef {
                    min_thumb: 21.0,
                    ..base
                },
            ),
        ] {
            assert_ne!(hash(base), hash(other), "{label}");
        }
        let zoomed = |zoom| hash(ScrollbarsDef { zoom, ..base });
        assert_ne!(zoomed(5e-5), zoomed(8e-5), "a zoom is exact");
        let fitted = ScrollbarsDef {
            axes: ScrollAxes::VERTICAL.fit_content(SizeSpec::new(Sizing::HUG, Sizing::HUG)),
            ..base
        };
        assert_ne!(
            fitted.axes.to_bits(),
            base.axes.to_bits(),
            "the fit flag is set"
        );
        assert_eq!(hash(base), hash(fitted), "the fit flags stay out");
    }

    /// Content past its view by up to 1/64 px has nowhere to go, as one that fits, and past that by
    /// all of it: over a view of 200, 1/64 past is 0 and 1/32 past is 1/32. A zoom to fit 3000
    /// comes to 200.00002, and at 0.067 it is 201. The rubber band takes the raw ends.
    #[test]
    fn content_past_its_view_by_a_rounding_step_fits() {
        let far = |content: f32, zoom: f32, band| {
            let bounds = ScrollBounds {
                content: Size::new(content, 100.0),
                viewport: Size::new(200.0, 200.0),
                content_margin: Spacing::ZERO,
            };
            bounds.offsets(zoom, band).hi.x
        };
        let fit = 200.0 / 3000.0;
        for (content, zoom, want) in [
            (199.0, 1.0, 0.0),
            (200.0, 1.0, 0.0),
            (200.0 + 1.0 / 64.0, 1.0, 0.0),
            (200.0 + 1.0 / 32.0, 1.0, 1.0 / 32.0),
            (3000.0, fit, 0.0),
            (3000.0, 0.067, 3000.0 * 0.067 - 200.0),
        ] {
            assert_eq!(
                far(content, zoom, PanBand::Natural),
                want,
                "{content} at {zoom}"
            );
        }
        assert!(3000.0 * fit > 200.0, "premise: the division rounds up");
        assert_eq!(
            far(200.0 + 1.0 / 64.0, 1.0, PanBand::ZoomRubberBand),
            1.0 / 64.0,
            "the raw end"
        );
    }

    /// Content of 100 x 400 in a view of 200 x 200. The natural band is 0 across and 0..=200 down.
    /// The rubber band is -100..=0 across, and a scroll that zooms leaves it freely until the
    /// content's last pixel goes, at 100 past the start and at 200 short of it; then that axis
    /// alone comes back. At zoom 2 content of 200 x 800 ends at 200 across, and its overflow down
    /// is 600. Margins of 300 let content rest out of view; with no size there is nothing to show.
    #[test]
    fn a_scroll_rests_where_its_band_lets_it() {
        let bounds = |w: f32, h: f32, margin: f32| ScrollBounds {
            content: Size::new(w, h),
            viewport: Size::new(200.0, 200.0),
            content_margin: Spacing::all(margin),
        };
        let small = bounds(100.0, 400.0, 0.0);
        let (natural, rubber) = (PanBand::Natural, PanBand::ZoomRubberBand);
        for (bounds, zoom, band, offset, want) in [
            (small, 1.0, natural, (50.0, 300.0), (0.0, 200.0)),
            (small, 1.0, natural, (-50.0, 150.0), (0.0, 150.0)),
            (small, 1.0, rubber, (99.0, 399.0), (99.0, 399.0)),
            (small, 1.0, rubber, (100.0, 399.0), (0.0, 399.0)),
            (small, 1.0, rubber, (99.0, 400.0), (99.0, 200.0)),
            (small, 1.0, rubber, (-199.0, -199.0), (-199.0, -199.0)),
            (small, 1.0, rubber, (-200.0, -200.0), (-100.0, 0.0)),
            (small, 2.0, rubber, (199.0, 800.0), (199.0, 600.0)),
            (small, 2.0, rubber, (200.0, 799.0), (0.0, 799.0)),
            (
                bounds(100.0, 400.0, 300.0),
                1.0,
                rubber,
                (150.0, -250.0),
                (150.0, -250.0),
            ),
            (
                bounds(0.0, 0.0, 0.0),
                1.0,
                rubber,
                (70.0, 70.0),
                (70.0, 70.0),
            ),
        ] {
            let got = bounds.settled(Vec2::from(offset), zoom, band);
            assert_eq!(
                got,
                Vec2::from(want),
                "{bounds:?} at {zoom}, {band:?}, {offset:?}"
            );
        }
    }
}
