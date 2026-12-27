//! The lowered form of one paint primitive, and the only shape vocabulary the encoder reads.

use std::hash;
use std::hash::{Hash, Hasher as _};
use std::mem;

use glam::Vec2;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::common::span::Span;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::layout::align::Align;
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::image::image_filter::{ImageDownsample, ImageFilter};
use crate::primitives::paint::image::image_placement::ImagePlacement;
use crate::primitives::text::recorded_text::RecordedText;
use crate::shape::geometry::box_geometry::{BoxGeometry, BoxOutline};
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::point_placement::PointPlacement;
use crate::shape::geometry::stroke_geometry::StrokeGeometry;
use crate::shape::paint::capture_params::CaptureParams;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::image_source::ImageSource;
use crate::shape::paint::lowered_stroke::LoweredStroke;
use crate::text::shaping_font::ShapingFont;
use crate::text::wrap::TextWrap;

/// One draw as the frame recorded it: a geometry and the paint its family draws, as Skia Graphite
/// records a draw as its geometry and its `PaintParams`
/// ([`Renderer.h`](https://skia.googlesource.com/skia/+/main/src/gpu/graphite/Renderer.h)). The
/// record keeps the authored pair, and the encoder picks the renderer family from it. Refused: the
/// paint owning its shape, as Impeller's `Contents::GetGeometry` does; a record per renderer
/// family, which puts the renderer's split in the authoring model.
///
/// `#[repr(u8)]` pins the discriminant to one byte (`hot_struct_sizes`). Variants reorder freely:
/// hashes use `mem::discriminant` and are only compared within a process run.
#[repr(u8)]
#[derive(Clone, Debug)]
pub(crate) enum ShapeRecord {
    Closed {
        geometry: ClosedGeometry,
        paint: ClosedPaint,
    },
    /// A stroke along a cubic, an arc or a polyline, all on the one curve pipeline. A cubic and an
    /// arc place against their owner where they are drawn, and a polyline fits its points there.
    Stroke {
        geometry: StrokeGeometry,
        stroke: LoweredStroke,
    },
    /// Shaped text run, authoring inputs only: measured size and the shaped-buffer key are layout
    /// outputs in `Layout.text_shapes`. `align` positions the glyph bbox (`Auto`/`Stretch`
    /// collapse to top-left).
    ///
    /// `local_origin` `None` paints into the owner's rect deflated by `padding`; `Some(origin)`
    /// paints at `owner.min + origin` with the shaped measurement as the bbox.
    Text {
        local_origin: Option<Vec2>,
        /// Lowered text storage and its content hash, normalized into the active record store
        /// first so span and hash can't come from different passes.
        text: RecordedText,
        color: RgbaF16,
        /// The face and metrics to shape in, with the family keyed by the store's shaper;
        /// [`TextShapeKey`](crate::text::key::TextShapeKey) is minted from it.
        ///
        /// `line_height` is a resolved px leading fed to `Metrics::new`; carrying px keeps widget
        /// conventions out of the shaper and gives different leading distinct buffers.
        font: ShapingFont,
        wrap: TextWrap,
        align: Align,
    },
    /// User-supplied colored triangle mesh. Spans index the `RecordStore`'s `mesh_vertices` and
    /// `mesh_idxs`; `content_hash` covers their bytes.
    Mesh {
        placement: PointPlacement,
        tint: RgbaF16,
        vertices: Span,
        idxs: Span,
        /// AABB of the vertex positions as authored, the extent `placement` fits.
        bbox: Rect,
        content_hash: ContentHash,
    },
}

/// Where a [`ShapeRecord::Text`] puts its run in the owner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextAnchor {
    pub(crate) local_origin: Option<Vec2>,
    pub(crate) align: Align,
}

impl TextAnchor {
    /// Tight owner-local paint bbox of a run that measured `measured`, in an owner of `owner_size`
    /// padded by `padding`. The encoder uses the same [`Align::place_in`] formula in screen space,
    /// so damage and draw rects can't drift.
    ///
    /// Damage inflation lives in cascade: the ladder-snap overshoot is `measured * STEP/2` in
    /// absolute screen pixels, so it applies after the cascade lifts the rect to screen.
    ///
    /// - `local_origin: Some(origin)`: rect is `origin + measured`.
    /// - `local_origin: None`: placed by [`Align::place_in`] in the owner's padded inner rect.
    pub(crate) fn bbox_local(self, owner_size: Size, padding: Spacing, measured: Size) -> Rect {
        if let Some(origin) = self.local_origin {
            Rect {
                min: origin,
                size: measured,
            }
        } else {
            let owner_local = Rect {
                min: Vec2::ZERO,
                size: owner_size,
            };
            self.align
                .place_in(owner_local.deflated_by(padding), measured)
        }
    }
}

impl ShapeRecord {
    /// The record of a [`GpuView`](crate::GpuView)'s target `id` at redraw `epoch`; no lowering
    /// makes it, as the view's paint lives in the `Ui`'s `GpuViews`. Its placement is neutral: the
    /// owner's rect, untinted, a `Fill` fit.
    pub(crate) const fn gpu_view(id: TextureId, epoch: u64) -> Self {
        Self::Closed {
            geometry: ClosedGeometry::Box(BoxGeometry {
                local_rect: None,
                outline: BoxOutline::Rect(Corners::ZERO),
            }),
            paint: ClosedPaint::Image {
                tint: RgbaF16::WHITE,
                source: ImageSource::GpuView { id, epoch },
                placement: ImagePlacement::FILL,
                min_filter: ImageFilter::Linear,
                mag_filter: ImageFilter::Linear,
                // The target is allocated to the rect it composites into, so it is never
                // minified.
                downsample: ImageDownsample::Single,
            },
        }
    }

    /// What the record reads as a backdrop over the pixels before it; `None` for a record that
    /// captures nothing.
    pub(crate) const fn backdrop_capture(&self) -> Option<CaptureParams> {
        match self {
            Self::Closed { paint, .. } => paint.backdrop_capture(),
            _ => None,
        }
    }

    pub(crate) const fn reads_backdrop(&self) -> bool {
        self.backdrop_capture().is_some()
    }

    /// Whether the record reads a paint animation's time: an effect does, and the plain fill of a
    /// material or a backdrop effect recorded while transparency is reduced does not.
    pub(crate) const fn reads_time(&self) -> bool {
        matches!(
            self,
            Self::Closed {
                paint: ClosedPaint::Effect { .. },
                ..
            }
        )
    }

    /// The record's canonical content hash, filled into `Shapes::hashes` at `Shapes::push`;
    /// production code never rehashes a record.
    ///
    /// The schedule is `discriminant → per-variant fields` at every nesting level. A polyline's
    /// geometry and `Mesh` hand over a `content_hash` their lowering computed, as their payload
    /// bytes live in the `RecordStore`.
    pub(crate) fn content_hash(&self) -> ContentHash {
        let mut h = Hasher::new();
        mem::discriminant(self).hash(&mut h);
        match self {
            Self::Closed { geometry, paint } => {
                geometry.hash_into(&mut h);
                hash_closed_paint(paint, &mut h);
            }
            Self::Stroke { geometry, stroke } => {
                geometry.hash_into(&mut h);
                stroke.hash_into(&mut h);
            }
            // The shaping inputs are layout's as well as paint's; one method feeds both hashes.
            Self::Text {
                local_origin,
                color,
                text: _,
                font: _,
                wrap: _,
                align: _,
            } => {
                local_origin.hash_visual(&mut h);
                color.hash(&mut h);
                self.hash_layout_inputs(&mut h);
            }
            Self::Mesh {
                placement,
                tint,
                content_hash,
                vertices: _,
                idxs: _,
                bbox: _,
            } => {
                placement.hash_into(&mut h);
                tint.hash(&mut h);
                content_hash.hash(&mut h);
            }
        }
        ContentHash::finish(&h)
    }

    /// Feeds what layout reads from this record into `h`, answering whether there was anything.
    /// Only text, face, wrap and alignment are read; color and origin are paint, so a recolored
    /// label still hits the measure cache.
    pub(crate) fn hash_layout_inputs(&self, h: &mut impl hash::Hasher) -> bool {
        let Self::Text {
            text,
            font,
            wrap,
            align,
            local_origin: _,
            color: _,
        } = self
        else {
            return false;
        };
        text.hash(h);
        font.font_size.hash_visual(h);
        font.line_height.hash_visual(h);
        h.write_u64(
            Word::new()
                .u8(*wrap as u8)
                .u8(align.raw())
                .u8(font.slant as u8)
                .u16(font.weight.get())
                .u16(font.family.get())
                .get(),
        );
        true
    }
}

/// Folds a closed shape's paint into the shape hash, its discriminant first.
fn hash_closed_paint(paint: &ClosedPaint, h: &mut Hasher) {
    mem::discriminant(paint).hash(h);
    match paint {
        ClosedPaint::Fill(paint) => paint.hash_into(h),
        // The source's kind and the placement's lead the first word, so a texture draw and a view
        // composite, or a fit and a tile, stay apart.
        ClosedPaint::Image {
            tint,
            source,
            placement,
            min_filter,
            mag_filter,
            downsample,
        } => {
            tint.hash(h);
            // The write count moves the hash when texels change under an unchanged id.
            let (gpu_view, generation, id, payload) = match source {
                ImageSource::Texture {
                    id,
                    size,
                    generation,
                } => (
                    false,
                    *generation,
                    id,
                    Word::new().u32(size.x).u32(size.y).get(),
                ),
                // `epoch` is the view's damage version: `Recorder::gpu_view` bumps it to the frame id on
                // `repaint(true)` and holds it on `repaint(false)`. The view's paint lives in
                // `Recorder::gpu_views`, which the hash cannot see; a new paint takes a new target `id`.
                ImageSource::GpuView { id, epoch } => (true, 0, id, *epoch),
            };
            let (kind, fit) = match placement {
                ImagePlacement::Fit(fit) => (0, *fit as u8),
                ImagePlacement::Tile { .. } => (1, 0),
                ImagePlacement::TileOf { .. } => (2, 0),
            };
            h.write_u64(
                Word::new()
                    .bit(gpu_view)
                    .u2(kind)
                    .u2(*min_filter as u8)
                    .u2(*mag_filter as u8)
                    .u2(*downsample as u8)
                    .u8(fit)
                    .u32(generation)
                    .get(),
            );
            h.write_u64(id.0);
            h.write_u64(payload);
            match placement {
                ImagePlacement::Fit(_) => {}
                ImagePlacement::Tile { offset, scale } => {
                    offset.hash_eq(h);
                    scale.hash_eq(h);
                }
                ImagePlacement::TileOf { size } => size.hash_visual(h),
            }
        }
        // The handle's `view_box` is constant per `(set, icon)`, and `IconSetId` carries a
        // generation, so a reused slot never names two artworks. The raster size is not hashed: it
        // follows from the resolved screen rect and needs a display scale the record lacks.
        ClosedPaint::Icon {
            handle,
            fit,
            tint,
            desaturate,
        } => {
            tint.hash(h);
            h.write_u64(
                Word::new()
                    .u32(handle.icon.set.bits())
                    .u16(handle.icon.icon.idx())
                    .u8(*fit as u8)
                    .bit(*desaturate)
                    .get(),
            );
        }
        // `content_hash` folds the effect and its parameter words; the spans are frame-local.
        ClosedPaint::Effect {
            content_hash,
            read: _,
            effect: _,
            params: _,
            images: _,
        } => content_hash.hash(h),
    }
}

/// The backstop behind the shape setters' checks: `Shapes::push` debug-asserts it on each lowered
/// record. An assertion, not a check: by here a gradient sits behind a `GradientId` and a
/// triangle's `radius` went through its clamp, so a clean record proves nothing. Bulk inputs
/// arrive as a `bbox` under the AABB NaN contract.
impl NanCheck for ShapeRecord {
    fn has_nan(&self) -> bool {
        match self {
            Self::Closed { geometry, paint } => geometry.has_nan() || paint.has_nan(),
            Self::Stroke { geometry, stroke } => geometry.has_nan() || stroke.has_nan(),
            Self::Text {
                local_origin,
                color,
                font,
                ..
            } => local_origin.has_nan() || color.has_nan() || font.has_nan(),
            Self::Mesh {
                placement,
                tint,
                bbox,
                ..
            } => placement.has_nan() || tint.has_nan() || bbox.has_nan(),
        }
    }
}

#[cfg(test)]
mod tests;
