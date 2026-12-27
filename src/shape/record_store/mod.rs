//! Per-window store for retained record payloads, owned by [`Forest`]. Cleared at record-pass
//! start and retained across `PaintOnly` frames.
//!
//! One store rather than a copy chain: shape records, paint payloads and `MeshDraw` entries all
//! carry spans into it. A draw becomes its record in [`RecordStore::record`] and a node's chrome
//! lowers in [`RecordStore::lower_chrome`], sharing one gradient pool.
//!
//! [`Forest`]: crate::scene::forest::Forest

pub(crate) mod recorded_gradient;
pub(crate) mod recorded_gradients;
mod text_store;

use std::hash::{Hash as _, Hasher as _};

use glam::Vec2;

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::effect::effect_registry::EffectRegistry;
use crate::image_registry::image_handle::ImageHandle;
use crate::primitives::brush::Brush;
use crate::primitives::brush::fill_kind::FillKind;
use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::effect::effect_kind::{BackdropRead, ColorRead, ErasedRead};
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::mesh::{Mesh, MeshVertex};
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::packed::fill_axis::FillAxis;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::stroke::Stroke;
use crate::primitives::reduction::Reductions;
use crate::shape::curve::CurveShape;
use crate::shape::draw::{ClosedPaintRef, Draw};
use crate::shape::effect_paint::ErasedEffectPaint;
use crate::shape::geometry::arc_geometry::ArcGeometry;
use crate::shape::geometry::bezier_geometry::BezierGeometry;
use crate::shape::geometry::box_geometry::{BoxGeometry, BoxOutline};
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::stroke_geometry::{
    PolylineColorSpan, PolylineGeometry, StrokeGeometry,
};
use crate::shape::icon_paint::IconPaint;
use crate::shape::image_paint::ImagePaint;
use crate::shape::mesh::MeshShape;
use crate::shape::paint::capture_params::{CaptureParams, CaptureReach};
use crate::shape::paint::chrome_row::ChromeRow;
use crate::shape::paint::closed_paint::{ClosedPaint, RecordedRead};
use crate::shape::paint::curve_ramp::CurveRamp;
use crate::shape::paint::image_source::ImageSource;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_material::{LoweredMaterial, MaterialRead, WornMaterial};
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::paint::lowered_shadow::LoweredShadow;
use crate::shape::paint::lowered_stroke::LoweredStroke;
use crate::shape::polyline::{PolylineColors, PolylineShape};
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::recorded_gradient::RecordedGradient;
use crate::shape::record_store::recorded_gradients::RecordedGradients;
use crate::shape::record_store::text_store::TextStore;
use crate::shape::text::TextShape;
use crate::text::family_keys::FamilyKeys;
use crate::text::shaping_font::ShapingFont;

/// The payload columns and the only API that appends to them.
#[derive(Default, Debug)]
pub(crate) struct RecordStore {
    /// Vertex storage for `ShapeRecord::Mesh`, indexed by the record's `vertices`. Not an
    /// authoring `Mesh`, whose running hash and bounds the arena would leave stale.
    pub(crate) mesh_vertices: Vec<MeshVertex>,
    pub(crate) mesh_idxs: Vec<u32>,
    pub(crate) polyline_points: Vec<Vec2>,
    /// Color storage for a polyline's `PolylineGeometry`: `points.len()` or `points.len() - 1`
    /// entries, packed once at lowering as `RgbaF16` (the `CurveInstance` lane form).
    pub(crate) polyline_colors: Vec<RgbaF16>,
    /// Interned gradient payloads, indexed by `LoweredBrush::Gradient`. Cross-tree, so chrome and
    /// shape lowering share one pool and the encoder needs only this store.
    pub(crate) gradients: RecordedGradients,
    pub(crate) text: TextStore,
    /// The families of the shaper that shapes what this store records. `Default` gives a table
    /// of its own, for a store no shaper reads.
    families: FamilyKeys,
    /// Parameter words for `ClosedPaint::Effect`: each instance's `EffectParams` bytes, as the
    /// backend's storage buffer holds them.
    pub(crate) effect_params: Vec<u32>,
    /// Bound images for `ClosedPaint::Effect`, each instance's in slot order.
    pub(crate) effect_images: Vec<TextureId>,
}

/// Where [`RecordStore::stage_mesh`] put one mesh's geometry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MeshSpans {
    pub(crate) vertices: Span,
    pub(crate) idxs: Span,
}

/// Where [`RecordStore::stage_polyline`] put one polyline's geometry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PolylineSpans {
    pub(crate) points: Span,
    pub(crate) colors: PolylineColorSpan,
}

/// Where a draw's effect names resolve, what is reduced, and the theme's material fallback.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Resolve<'a> {
    pub(crate) effects: &'a EffectRegistry,
    pub(crate) reductions: Reductions,
    /// What a material or backdrop effect with no fallback paints while transparency is reduced
    /// ([`Theme::material_fallback`](crate::Theme::material_fallback)).
    pub(crate) material_fallback: RgbaF32,
}

impl RecordStore {
    pub(crate) fn new(families: FamilyKeys) -> Self {
        Self {
            families,
            ..Self::default()
        }
    }

    /// The record of `draw`, its payloads copied into this store; `None` where it paints
    /// nothing. The record is a fixed-size row of indexes, so the payloads land here first.
    ///
    /// # Panics
    ///
    /// When the draw names an effect nothing loaded, or one of other types.
    #[track_caller]
    pub(crate) fn record(&mut self, draw: Draw<'_>, resolve: Resolve<'_>) -> Option<ShapeRecord> {
        match draw {
            Draw::Closed { geometry, paint } => self.record_closed(geometry, paint, resolve),
            Draw::Curve { shape, stroke } => self.record_curve(shape, stroke),
            Draw::Arc { geometry, stroke } => self.record_arc(geometry, stroke),
            Draw::Polyline { shape, stroke } => self.record_polyline(shape, stroke),
            Draw::Text { shape, color } => self.record_text(shape, color),
            Draw::Mesh { shape, tint } => self.record_mesh(shape, tint),
        }
    }

    #[track_caller]
    fn record_closed(
        &mut self,
        geometry: ClosedGeometry,
        paint: ClosedPaintRef<'_>,
        resolve: Resolve<'_>,
    ) -> Option<ShapeRecord> {
        let paint = match paint {
            ClosedPaintRef::Fill { paint, material } => {
                self.record_fill(geometry, paint, material, resolve)
            }
            ClosedPaintRef::Image(paint) => self.record_image(geometry, paint),
            ClosedPaintRef::Icon(paint) => self.record_icon(geometry, paint),
            ClosedPaintRef::Effect(paint) => self.record_effect(geometry, paint, resolve),
        }?;
        Some(ShapeRecord::Closed { geometry, paint })
    }

    /// The fill of a box or triangle; `None` where it paints nothing.
    ///
    /// A triangle's corners keep their placement, resolved where it is drawn
    /// ([`TriangleGeometry::place`](crate::shape::geometry::triangle_geometry::TriangleGeometry::place)),
    /// so a triangle of no area drops here, as no fit gives it one. A rect of no size is kept:
    /// `Natural` only moves the corners, and a scaling fit collapses it where it is placed.
    #[track_caller]
    fn record_fill(
        &mut self,
        geometry: ClosedGeometry,
        paint: &Paint,
        material: Option<&Material>,
        resolve: Resolve<'_>,
    ) -> Option<ClosedPaint> {
        let worn = material.and_then(|material| {
            MaterialRead::resolve(material, resolve).map(|read| WornMaterial { material, read })
        });
        // A material reading its fallback paints it in place of the fill, as a plain box.
        let fill_noop = match worn {
            Some(WornMaterial {
                material,
                read: MaterialRead::Fallback { theme },
            }) => material.fallback.is_noop(theme),
            _ => paint.fill.is_noop(),
        };
        let captures = matches!(
            worn,
            Some(WornMaterial {
                read: MaterialRead::Capture(_),
                ..
            })
        );
        if (geometry.is_paint_empty() && !geometry.casts(&paint.shadow))
            || (fill_noop && !captures && paint.border.is_noop() && paint.shadow.is_noop())
        {
            return None;
        }
        Some(ClosedPaint::Fill(self.lower_paint(paint, worn)))
    }

    /// The points keep their placement ([`BezierGeometry::place`]): a curve of no length paints
    /// its cap, as a fit can move its point. A butt cap on no length has no extent, so it drops.
    fn record_curve(&mut self, shape: &CurveShape, stroke: &Stroke) -> Option<ShapeRecord> {
        let CurveShape { bezier, placement } = *shape;
        if stroke.is_noop() || (stroke.cap == LineCap::Butt && bezier.is_one_point()) {
            return None;
        }
        Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Bezier(BezierGeometry { bezier, placement }),
            stroke: self.lower_stroke(stroke),
        })
    }

    /// `None` for an invisible stroke, or no sweep under a butt cap, which has no extent. An arc
    /// in a rect of no size is kept and paints its cap as a dot ([`ArcGeometry::place`]).
    fn record_arc(&mut self, arc: ArcGeometry, stroke: &Stroke) -> Option<ShapeRecord> {
        if stroke.is_noop()
            || (stroke.cap == LineCap::Butt && is_invisible(arc.extent.sweep().abs()))
        {
            return None;
        }
        Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Arc(arc),
            stroke: self.lower_stroke(stroke),
        })
    }

    /// `None` for an invisible stroke, fewer than two points, or points that are all the same
    /// under a butt cap, which has no extent; under another cap they paint it as a dot, as a curve
    /// of no length does.
    fn record_polyline(
        &mut self,
        shape: &PolylineShape<'_>,
        stroke: &Stroke,
    ) -> Option<ShapeRecord> {
        let PolylineShape {
            points,
            colors,
            bbox,
            placement,
        } = *shape;
        let invisible = match colors {
            PolylineColors::Single => false,
            PolylineColors::PerPoint(colors) | PolylineColors::PerSegment(colors) => {
                colors.iter().all(|color| color.is_noop())
            }
        };
        let one_point = bbox.size == Size::ZERO;
        if stroke.is_noop()
            || points.len() < 2
            || invisible
            || (stroke.cap == LineCap::Butt && one_point)
        {
            return None;
        }
        // The shape's pair check refused both.
        debug_assert!(stroke.ramp.is_none(), "a polyline draws no ramp");
        debug_assert!(stroke.dash.is_none(), "a polyline draws no dash");
        debug_assert!(colors.matches(points.len()));
        let staged = self.stage_polyline(points, colors);

        let mut h = Hasher::new();
        h.write_usize(points.len());
        for &point in points {
            point.hash_eq(&mut h);
        }
        let (tag, span) = match staged.colors {
            PolylineColorSpan::Single => (0, Span::default()),
            PolylineColorSpan::PerPoint(span) => (1, span),
            PolylineColorSpan::PerSegment(span) => (2, span),
        };
        h.write_u8(tag);
        h.pod_slice(&self.polyline_colors[span.range()]);
        Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Polyline(PolylineGeometry {
                points: staged.points,
                colors: staged.colors,
                bbox,
                placement,
                content_hash: ContentHash::finish(&h),
            }),
            stroke: self.lower_stroke(stroke),
        })
    }

    fn lower_stroke(&mut self, stroke: &Stroke) -> LoweredStroke {
        let ramp = stroke
            .ramp
            .map_or(CurveRamp::None, |ramp| self.lower_ramp(&ramp));
        LoweredStroke::lower(*stroke, ramp)
    }

    /// `None` for empty text or an unusable face, as the two public text queries answer too. A
    /// transparent color keeps the run: layout reads text, so it still sizes its node, and the
    /// emit gate drops its ink.
    fn record_text(&mut self, shape: &TextShape<'_>, color: RgbaF32) -> Option<ShapeRecord> {
        let TextShape {
            local_origin,
            ref text,
            font,
            wrap,
            align,
        } = *shape;
        if text.is_empty() || !font.metrics_valid() {
            return None;
        }
        let text = self.text.intern_input(text);
        Some(ShapeRecord::Text {
            local_origin,
            text: self.text.record(text),
            color: color.to_f16(),
            font: ShapingFont::new(font, self.families()),
            wrap,
            align,
        })
    }

    fn record_mesh(&mut self, shape: &MeshShape<'_>, tint: RgbaF32) -> Option<ShapeRecord> {
        let MeshShape { mesh, placement } = *shape;
        if tint.is_noop() || mesh.is_noop() {
            return None;
        }
        let staged = self.stage_mesh(mesh);
        Some(ShapeRecord::Mesh {
            placement,
            tint: tint.to_f16(),
            vertices: staged.vertices,
            idxs: staged.idxs,
            bbox: mesh.bbox(),
            content_hash: mesh.content_hash(),
        })
    }

    fn record_image(&self, geometry: ClosedGeometry, paint: &ImagePaint) -> Option<ClosedPaint> {
        let ImagePaint {
            handle,
            placement,
            min_filter,
            mag_filter,
            downsample,
            tint,
        } = paint;
        let (placement, min_filter, mag_filter, downsample, tint) =
            (*placement, *min_filter, *mag_filter, *downsample, *tint);
        if geometry.is_paint_empty() || tint.is_noop() {
            return None;
        }
        Some(ClosedPaint::Image {
            tint: tint.to_f16(),
            source: ImageSource::Texture {
                id: handle.id(),
                size: handle.size(),
                generation: handle.generation(),
            },
            placement,
            min_filter,
            mag_filter,
            downsample,
        })
    }

    fn record_icon(&self, geometry: ClosedGeometry, paint: &IconPaint) -> Option<ClosedPaint> {
        let IconPaint {
            handle,
            fit,
            tint,
            desaturate,
        } = *paint;
        debug_assert!(
            matches!(
                geometry,
                ClosedGeometry::Box(BoxGeometry {
                    outline: BoxOutline::Rect(Corners::ZERO),
                    ..
                })
            ),
            "an icon's pair is a square-cornered rect: {geometry:?}"
        );
        if geometry.is_paint_empty() || tint.is_noop() {
            return None;
        }
        Some(ClosedPaint::Icon {
            handle,
            fit,
            tint: tint.to_f16(),
            desaturate,
        })
    }

    /// The record of `paint` over `geometry`, its name resolved in `resolve`, its parameters and
    /// images copied here; a backdrop effect's fallback alone over `geometry` while transparency
    /// is reduced; `None` where it paints nothing.
    ///
    /// # Panics
    ///
    /// When no effect is loaded under the name, or one of other types, or the paint binds another
    /// count of images than the effect declares.
    #[track_caller]
    fn record_effect(
        &mut self,
        geometry: ClosedGeometry,
        paint: ErasedEffectPaint<'_>,
        resolve: Resolve<'_>,
    ) -> Option<ClosedPaint> {
        let ErasedEffectPaint {
            name,
            params,
            read,
            images,
        } = paint;
        // Resolved and checked in every mode and before the empty test, so a logic error panics
        // whatever is reduced and wherever it lies.
        let resolved = resolve.effects.resolve(name, resolve.reductions);
        let bound = images.iter().flatten().count();
        assert!(
            bound == usize::from(resolved.image_slots),
            "`{}` paints an effect that binds {} images, and the paint binds {bound}",
            name.name.as_str(),
            resolved.image_slots,
        );
        if let ErasedRead::Backdrop(BackdropRead { fallback, .. }) = read
            && resolve.reductions.transparency.is_reduced()
        {
            if geometry.is_paint_empty() || fallback.is_noop(resolve.material_fallback) {
                return None;
            }
            return Some(ClosedPaint::Fill(self.lower_paint(
                &Paint::from(fallback.brush(resolve.material_fallback)),
                None,
            )));
        }
        let effect = resolved.paints?;
        if geometry.is_paint_empty() {
            return None;
        }
        // How far a backdrop effect reads is its source's, from these parameters, as a
        // material's is.
        let read = match read {
            ErasedRead::Color(ColorRead { outside }) => RecordedRead::Color { outside },
            ErasedRead::Backdrop(BackdropRead { blur, .. }) => RecordedRead::Backdrop {
                capture: CaptureParams {
                    sigma: *blur,
                    reach: CaptureReach::of(resolve.effects.reach_of(effect, params)),
                },
            },
        };
        let mut h = Hasher::new();
        h.write_u32(effect.0);
        h.pod_slice(params);
        // Each image by its id and generation, so an update repaints as an image's does.
        for image in images.iter().flatten() {
            h.write_u64(image.id().0);
            h.write_u32(image.generation());
        }
        match read {
            RecordedRead::Color { outside: None } => {}
            RecordedRead::Color {
                outside: Some(reach),
            } => h.write_u32(reach.to_bits()),
            RecordedRead::Backdrop { capture } => capture.hash_into(&mut h),
        }
        Some(ClosedPaint::Effect {
            read,
            effect,
            params: self.stage_effect_params(params),
            images: self.stage_effect_images(images.iter().flatten()),
            content_hash: ContentHash::finish(&h),
        })
    }

    /// Lower a `Brush`: `Solid` stays inline; a gradient interns here and lowers to a
    /// `LoweredBrush::Gradient` of its id and content hash.
    fn lower_brush(&mut self, b: &Brush) -> LoweredBrush {
        // A gradient's geometry vanishes behind a `GradientId`, so both callers decide no-op
        // before interning.
        debug_assert!(
            !b.has_nan(),
            "NaN gradient geometry reached lowering: {b:?}"
        );
        match b {
            Brush::Solid(color) => LoweredBrush::Solid(color.to_f16()),
            Brush::Gradient(gradient) => {
                let kind = gradient.fill_kind();
                let hash = gradient_hash(kind, |h| gradient.hash(h));
                let id = self.gradients.intern(
                    hash,
                    RecordedGradient {
                        axis: gradient.axis(),
                        kind,
                        ramp: gradient.ramp,
                    },
                );
                LoweredBrush::Gradient { id, hash }
            }
        }
    }

    /// Interns a curve's color ramp into the pool [`Self::lower_brush`] fills, as a row with no
    /// axis.
    fn lower_ramp(&mut self, ramp: &ColorRamp) -> CurveRamp {
        let hash = gradient_hash(FillKind::RAMP, |h| ramp.hash(h));
        let id = self.gradients.intern(
            hash,
            RecordedGradient {
                axis: FillAxis::ZERO,
                kind: FillKind::RAMP,
                ramp: *ramp,
            },
        );
        CurveRamp::Interned { id, hash }
    }

    /// Lowers `paint` over `worn`, the one lowering every box shares. A material reading its
    /// fallback leaves a plain box: the fallback in place of the fill, and no material.
    fn lower_paint(&mut self, paint: &Paint, worn: Option<WornMaterial<'_>>) -> LoweredPaint {
        debug_assert!(
            !paint.has_nan(),
            "a Paint reaches lowering validated, by `Widget::record` or `Recorder::add_shape`: {paint:?}",
        );
        let (fill, material) = match worn {
            Some(WornMaterial {
                material,
                read: MaterialRead::Capture(resolved),
            }) => {
                let params = self.stage_effect_params(material.effect.bytes());
                (
                    self.lower_brush(&paint.fill),
                    Some(LoweredMaterial::lower(material, resolved, params)),
                )
            }
            Some(WornMaterial {
                material,
                read: MaterialRead::Fallback { theme },
            }) => (self.lower_brush(&material.fallback.brush(theme)), None),
            None if paint.is_noop() => (self.lower_brush(&Brush::TRANSPARENT), None),
            None => (self.lower_brush(&paint.fill), None),
        };
        LoweredPaint {
            fill,
            border: LoweredBorder {
                width: paint.border_inset(),
                ..LoweredBorder::lower(paint.border)
            },
            shadow: LoweredShadow::lower(paint.shadow),
            material,
        }
    }

    /// Lower a node's `Chrome` to its `ChromeRow`, with the focus `ring` over it.
    pub(crate) fn lower_chrome(&mut self, chrome: &Chrome, ring: LoweredRing) -> ChromeRow {
        let paint = self.lower_paint(&chrome.paint, None);
        debug_assert!(paint.material.is_none(), "a chrome wears no material");
        let corners = chrome.corners;
        // Fed as whole words from registers: a struct packed for one `write` is stored field by
        // field and read back wider, a load the CPU can't forward.
        let mut h = Hasher::new();
        paint.hash_into(&mut h);
        h.write_u64(corners.as_u64());
        ring.hash_into(&mut h);
        let hash = ContentHash::finish(&h);
        let LoweredPaint {
            fill,
            border,
            shadow,
            material: _,
        } = paint;
        ChromeRow {
            fill,
            border,
            corners,
            shadow,
            hash,
            ring: !ring.is_noop(),
        }
    }

    /// Stages one effect instance's parameter bytes as words; a loaded effect's parameters span
    /// whole words, as its WGSL struct does.
    pub(crate) fn stage_effect_params(&mut self, bytes: &[u8]) -> Span {
        let (words, rest) = bytes.as_chunks::<4>();
        debug_assert!(rest.is_empty(), "effect parameters span whole words");
        let start = self.effect_params.len();
        self.effect_params
            .extend(words.iter().map(|word| u32::from_ne_bytes(*word)));
        Span::new(start as u32, (self.effect_params.len() - start) as u32)
    }

    fn stage_effect_images<'a>(
        &mut self,
        images: impl IntoIterator<Item = &'a ImageHandle>,
    ) -> Span {
        let start = self.effect_images.len();
        self.effect_images
            .extend(images.into_iter().map(ImageHandle::id));
        Span::new(start as u32, (self.effect_images.len() - start) as u32)
    }

    pub(crate) const fn families(&self) -> &FamilyKeys {
        &self.families
    }

    /// Drops every payload, keeping capacity. `PaintOnly` skips this so the retained tree and
    /// storage stay valid together.
    pub(crate) fn clear(&mut self) {
        let Self {
            mesh_vertices,
            mesh_idxs,
            polyline_points,
            polyline_colors,
            gradients,
            text,
            effect_params,
            effect_images,
            families: _,
        } = self;
        mesh_vertices.clear();
        mesh_idxs.clear();
        polyline_points.clear();
        polyline_colors.clear();
        effect_params.clear();
        effect_images.clear();
        gradients.clear();
        text.clear();
    }

    fn stage_mesh(&mut self, mesh: &Mesh) -> MeshSpans {
        let vertices = Span::new(
            self.mesh_vertices.len() as u32,
            mesh.vertices().len() as u32,
        );
        self.mesh_vertices.extend_from_slice(mesh.vertices());
        let idxs = Span::new(self.mesh_idxs.len() as u32, mesh.idxs().len() as u32);
        self.mesh_idxs.extend_from_slice(mesh.idxs());
        MeshSpans { vertices, idxs }
    }

    /// Copies one polyline's points and colors in, each color packed once.
    pub(crate) fn stage_polyline(
        &mut self,
        points: &[Vec2],
        colors: PolylineColors<'_>,
    ) -> PolylineSpans {
        let staged_points = Span::new(self.polyline_points.len() as u32, points.len() as u32);
        self.polyline_points.extend_from_slice(points);
        let mut stage = |colors: &[RgbaF32]| {
            let span = Span::new(self.polyline_colors.len() as u32, colors.len() as u32);
            self.polyline_colors
                .extend(colors.iter().map(|&color| color.to_f16()));
            span
        };
        let staged_colors = match colors {
            PolylineColors::Single => PolylineColorSpan::Single,
            PolylineColors::PerPoint(colors) => PolylineColorSpan::PerPoint(stage(colors)),
            PolylineColors::PerSegment(colors) => PolylineColorSpan::PerSegment(stage(colors)),
        };
        PolylineSpans {
            points: staged_points,
            colors: staged_colors,
        }
    }
}

/// Content hash of a gradient kind or curve ramp: the fill kind's word, then what `feed` writes.
/// Captured at lowering so downstream cache keys stay context-free.
#[inline]
fn gradient_hash(kind: FillKind, feed: impl FnOnce(&mut Hasher)) -> ContentHash {
    let mut h = Hasher::new();
    h.write_u32(kind.0);
    feed(&mut h);
    ContentHash::finish(&h)
}

#[cfg(test)]
mod tests;
