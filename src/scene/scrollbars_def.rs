//! A bar overlay's definition, and the thumb arithmetic shared by the layout driver and the
//! widget's pointer mapping.

use crate::common::hash::word::Word;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::{self, FloatHash};
use crate::primitives::math::num::F32Px;
use glam::Vec2;
use std::hash::{Hash, Hasher};

/// What a scrollbars overlay places its bars from. The viewport's content extent exists only after
/// measure, so the overlay names the viewport and layout reads the extent then; a widget reads
/// [`Self::thumb`] to map drags and clicks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollbarsDef {
    /// The [`Widget::scroll`](crate::widget::Widget::scroll) viewport whose content the bars show,
    /// recorded earlier in the frame.
    pub(crate) content: WidgetId,
    pub(crate) offset: Vec2,
    pub(crate) zoom: f32,
    pub(crate) axes: ScrollAxes,
    /// Gutter the bars take out of the overlay's box, per side; independent of overflow, or a `Hug`
    /// ancestor jumps.
    pub(crate) reserve: Spacing,
    pub(crate) padding: Spacing,
    pub(crate) bar_thickness: f32,
    pub(crate) min_thumb: f32,
}

/// One bar along its axis, in logical pixels. Thumb size and offset are whole pixels, so paint and
/// pointer mapping cannot disagree by a rounding.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct BarGeometry {
    /// The viewport's extent on this axis, which the thumb is the share of.
    pub(crate) view: f32,
    /// Where the track starts in the overlay: the viewport's leading edge.
    pub(crate) start: f32,
    /// The track's length: [`Self::view`], less what the other axis's bar covers of it.
    pub(crate) length: f32,
    pub(crate) thumb_size: f32,
    /// The thumb's start, from the track's.
    pub(crate) thumb_offset: f32,
    /// How far the thumb can slide: the track floored to whole pixels, less the thumb. Carried
    /// because the reader has only the unfloored [`Self::length`], which put a drag up to a pixel
    /// off the thumb's real travel.
    pub(crate) travel: f32,
    /// The largest offset the bar shows, where the content's far edge meets the view's; the thumb
    /// covers `0.0..=max_offset`. A wheel can go past into a
    /// [`Scroll::content_margin`](crate::Scroll::content_margin) band the thumb does not show.
    pub(crate) max_offset: f32,
}

/// How far past its content a scroll lets its offset go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanBand {
    /// The overflow floored at zero, widened by the content margin: the band a settled offset is
    /// clamped into.
    Natural,
    /// The raw endpoints a zoomable scroll pans between, keeping the underflow a pivot zoom leaves
    /// on content smaller than the viewport.
    ZoomRubberBand,
}

/// The least and the greatest offset, each axis on its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OffsetBounds {
    pub(crate) lo: Vec2,
    pub(crate) hi: Vec2,
}

/// The box an offset is solved in: content, viewport, and how far past either edge the offset may
/// roam.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollBounds {
    pub(crate) content: Size,
    pub(crate) viewport: Size,
    pub(crate) content_margin: Spacing,
}

impl ScrollBounds {
    /// How far the content reaches past the viewport at `zoom`, per axis, before any
    /// fits-in-viewport policy.
    pub(crate) fn overflow(self, zoom: f32) -> Vec2 {
        let content = self.content.scaled_by(zoom);
        Vec2::new(content.w - self.viewport.w, content.h - self.viewport.h)
    }

    /// The offsets a scroll pans between at `zoom` in `band`.
    ///
    /// The natural overflow is floored at zero before the margin, so the margin only widens the
    /// range: on the raw overflow it would put the far end before the near one once the content
    /// fits, shoving it sideways. A pivot zoom may leave undersized content anywhere between the
    /// two raw ends, so the rubber band takes them unfloored, in whichever order they fall.
    pub(crate) fn offsets(self, zoom: f32, band: PanBand) -> OffsetBounds {
        let [left, top, right, bottom] = self.content_margin.to_array();
        let leading = Vec2::new(-left, -top) * zoom;
        let trailing = Vec2::new(right, bottom) * zoom;
        let overflow = self.overflow(zoom);
        match band {
            PanBand::Natural => OffsetBounds {
                lo: leading,
                hi: overflow.max(Vec2::ZERO) + trailing,
            },
            PanBand::ZoomRubberBand => OffsetBounds {
                lo: leading.min(overflow + trailing),
                hi: leading.max(overflow + trailing),
            },
        }
    }

    /// Where a scroll at `offset` rests: in the natural band, clamped into it. One that zooms keeps
    /// its offset wherever some of the content shows, as a zoom about the pointer leaves it past
    /// the band, and comes back into the band along an axis where none does.
    pub(crate) fn settled(self, offset: Vec2, zoom: f32, band: PanBand) -> Vec2 {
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
    pub(crate) fn bounds(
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
    pub(crate) fn viewport(&self, outer: Size) -> Size {
        let (reserve, padding) = (self.reserve.sums(), self.padding.sums());
        Size::new(
            (outer.w - reserve.w - padding.w).max(0.0),
            (outer.h - reserve.h - padding.h).max(0.0),
        )
    }

    /// Where the viewport starts in the overlay: past the leading gutter and padding.
    pub(crate) fn content_origin(&self) -> Vec2 {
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
        self.axes.pans(axis) && view > 0.0 && axis.main(content) * self.zoom > view
    }

    /// The bar on `axis` over content that measured `content` before zoom
    /// ([`Ui::scroll_content`](crate::Ui::scroll_content)); `None` when the axis does not pan, the
    /// viewport is empty, or the content fits.
    ///
    /// The track runs along the viewport, short of the strip the other axis's bar takes at the
    /// overlay's far edge, so two bars never cross. The thumb is the viewport's share of the
    /// content in it, and slides along its length floored to whole logical pixels.
    pub(crate) fn thumb(&self, axis: Axis, outer: Size, content: Size) -> Option<BarGeometry> {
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
        let max_offset = content_main - view;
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
                .u32(float_hash::canon_bits(self.zoom))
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
