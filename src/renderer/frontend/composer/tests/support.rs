//! The composer a test drives, the payloads it is fed, and how it is read back.

#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]

use crate::cascade::blur_plan::BlurPlan;
use crate::cascade::plane_backdrop::PlaneBackdrop;
use crate::common::span::Span;
use crate::display::Display;
use crate::image_registry::texture_limit::TextureLimit;
use crate::internals::compose_rig::ComposeRig;
use crate::internals::paint_capture::PaintCapture;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::fit::FitMap;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::urect::URect;
use crate::primitives::identity::backdrop_key::BackdropKey;
use crate::primitives::identity::effect_id::EffectId;
use crate::primitives::identity::icon_ref::IconRef;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::paint::line_style::{LineCap, LineJoin};
use crate::renderer::backdrop_captures::{BackdropTicket, TicketResult};
use crate::renderer::frontend::composer::tests::curve_builder::CurveBuilder;
use crate::renderer::frontend::composer::tests::quad_builder::QuadBuilder;
use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
use crate::renderer::frontend::payload::brush_source::BrushSource;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::{
    ClosedEffect, EffectCaptureDraw, EffectRead,
};
use crate::renderer::frontend::payload::draw_closed_payload::closed_image::{
    ClosedImage, GpuViewDraw,
};
use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
use crate::renderer::frontend::payload::draw_stroke_payload::{
    DrawStrokePayload, PolylinePath, StrokePath,
};
use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::backdrop_row::BackdropCapture;
use crate::renderer::render_buffer::draw_run::Lane;
use crate::renderer::render_buffer::gpu_fill::GpuFill;
use crate::renderer::render_buffer::image_flags::ImageFlags;
use crate::shape::geometry::box_geometry::PlacedBox;
use crate::shape::geometry::closed_geometry::PlacedClosed;
use crate::shape::paint::capture_params::CaptureReach;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_material::LoweredMaterial;
use crate::shape::polyline::PolylineColors;
use crate::shape::record_store::RecordStore;
use crate::text::key::TextShapeKey;
use crate::text::shaped_ref::ShapedTextRef;
use glam::{UVec2, Vec2};
use std::num::NonZeroU32;

pub(super) fn clip(buf: &mut PaintCapture, r: Rect) {
    buf.push_clip(PushClipPayload::rect(r));
}

pub(super) fn clip_rounded(buf: &mut PaintCapture, r: Rect, corners: Corners) {
    buf.push_clip(PushClipPayload { rect: r, corners });
}

pub(super) fn draw(buf: &mut PaintCapture, r: Rect) {
    QuadBuilder::new(r).draw(buf);
}

/// [`draw`] with a fill unique to the quad's capture position (n-th call: red `n / 255`), so a
/// test can name which quads survived a prune.
pub(super) fn draw_marked(buf: &mut PaintCapture, r: Rect) {
    let nth = buf.calls.len() as f32;
    QuadBuilder::new(r)
        .solid(RgbaF32::new(nth / 255.0, 1.0, 1.0, 1.0))
        .draw(buf);
}

pub(super) fn rows_of(buf: &RenderBuffer, lane: Lane) -> Vec<Span> {
    buf.runs
        .iter()
        .filter(|run| run.lane == lane)
        .map(|run| run.rows)
        .collect()
}

/// Each quad run's rows and scissor, in paint order.
pub(super) fn quad_runs(buf: &RenderBuffer) -> Vec<(Span, Option<URect>)> {
    buf.runs
        .iter()
        .filter(|run| run.lane == Lane::Quad)
        .map(|run| (run.rows, run.scissor))
        .collect()
}

/// Each text run's rows and bounds; a scissor, where a run has one, equals its bounds.
pub(super) fn text_runs(buf: &RenderBuffer) -> Vec<(Span, URect)> {
    buf.runs
        .iter()
        .filter(|run| run.lane == Lane::Text)
        .map(|run| {
            if let Some(scissor) = run.scissor {
                assert_eq!(scissor, run.bounds, "a text run's scissor is its bounds");
            }
            (run.rows, run.bounds)
        })
        .collect()
}

pub(super) fn listed(buf: &RenderBuffer) -> Vec<(Lane, Span)> {
    buf.runs.iter().map(|run| (run.lane, run.rows)).collect()
}

pub(super) fn lanes(buf: &RenderBuffer) -> Vec<Lane> {
    buf.runs.iter().map(|run| run.lane).collect()
}

pub(super) fn survivors(buf: &RenderBuffer) -> Vec<Rect> {
    buf.quads.instance().iter().map(|q| q.header.rect).collect()
}

/// Surviving capture positions, read off the fill [`draw_marked`] gave.
pub(super) fn survivor_calls(buf: &RenderBuffer) -> Vec<u32> {
    buf.quads
        .instance()
        .iter()
        .map(|q| (RgbaF32::from(q.fill).r * 255.0).round() as u32)
        .collect()
}

pub(super) fn text(buf: &mut PaintCapture, r: Rect) {
    inked_text(buf, r, Spacing::ZERO);
}

/// A [`text`] run whose glyphs' ink reaches `ink` past `r`.
pub(super) fn inked_text(buf: &mut PaintCapture, r: Rect, ink: Spacing) {
    buf.draw(text_payload(r, ink), DrawAnimation::STILL);
}

pub(super) fn text_payload(rect: Rect, ink: Spacing) -> DrawTextPayload {
    DrawTextPayload {
        rect,
        ink,
        color: RgbaF32::WHITE.to_f16(),
        text: ShapedTextRef {
            key: TextShapeKey::fixture(),
            span: Span::default(),
        },
    }
}

/// The display production composes under: pixel snap on.
pub(super) fn params(scale: f32, physical: UVec2) -> Display {
    Display::from_physical(physical, scale)
}

/// [`params`] with pixel snap off, for fractional physical geometry the snap would round away.
pub(super) fn params_unsnapped(scale: f32, physical: UVec2) -> Display {
    Display {
        pixel_snap: false,
        ..params(scale, physical)
    }
}

pub(super) fn run(
    build: impl FnOnce(&mut PaintCapture, &mut RecordStore),
    display: &Display,
) -> RenderBuffer {
    run_in(ComposeRig::new(*display), build)
}

pub(super) fn run_with_texture_cap(
    build: impl FnOnce(&mut PaintCapture, &mut RecordStore),
    display: &Display,
    max_texture_dimension: u32,
) -> RenderBuffer {
    let limit = TextureLimit::from_device(NonZeroU32::new(max_texture_dimension).unwrap());
    run_in(ComposeRig::with_texture_limit(*display, limit), build)
}

/// One frame of `rig`, recorded by `build` into a fresh capture and the rig's store. Every lane's
/// runs number their batches 0, 1, 2… in paint order, taking the lane's rows in order, none twice.
fn run_in(
    mut rig: ComposeRig,
    build: impl FnOnce(&mut PaintCapture, &mut RecordStore),
) -> RenderBuffer {
    let mut recorded = PaintCapture::default();
    build(&mut recorded, &mut rig.store);
    rig.compose(&recorded);
    let mut next = [(0, 0); Lane::COUNT];
    for run in &rig.out.runs {
        let (batch, row) = &mut next[run.lane.idx()];
        assert_eq!(run.batch, *batch, "{run:?}: its lane's next batch");
        assert!(run.rows.start >= *row, "{run:?}: rows in order");
        *batch += 1;
        *row = run.rows.start + run.rows.len;
    }
    rig.out
}

/// The payload the encoder builds for a `GpuView`: full arranged rect, untinted, full UV, default
/// sampling, its view owned by one widget at epoch 0.
pub(super) fn gpu_view_payload(rect: Rect, handle: TextureId) -> DrawClosedPayload<ClosedImage> {
    DrawClosedPayload {
        geometry: PlacedClosed::Box(PlacedBox {
            rect,
            corners: Corners::ZERO,
        }),
        paint: ClosedImage {
            rect,
            uv_min: Vec2::ZERO,
            uv_size: Vec2::ONE,
            tint: RgbaF32::WHITE.to_f16(),
            handle,
            flags: ImageFlags::NONE,
            view: Some(GpuViewDraw {
                owner: WidgetId::from_hash("view"),
                epoch: 0,
            }),
        },
    }
}

pub(super) fn image_payload(rect: Rect, handle: TextureId) -> DrawClosedPayload<ClosedImage> {
    let mut image = gpu_view_payload(rect, handle);
    image.paint.view = None;
    image
}

pub(super) fn gpu_view(buf: &mut PaintCapture, rect: Rect, handle: TextureId) {
    buf.draw(gpu_view_payload(rect, handle), DrawAnimation::STILL);
}

/// The payload the encoder builds for an icon: fit-resolved logical rect, identity, tint.
pub(super) fn icon_payload(rect: Rect) -> DrawIconPayload {
    DrawIconPayload {
        rect,
        icon: IconRef::fixture(0, 0),
        tint: RgbaF32::WHITE.to_f16(),
        desaturate: false,
    }
}

pub(super) fn icon(buf: &mut PaintCapture, r: Rect, icon: IconRef) {
    buf.draw(
        DrawIconPayload {
            icon,
            ..icon_payload(r)
        },
        DrawAnimation::STILL,
    );
}

pub(super) fn mesh(buf: &mut PaintCapture, bbox: Rect) {
    buf.draw(mesh_payload(bbox), DrawAnimation::STILL);
}

/// 3 verts / 3 indices and an opaque tint clear `DrawMeshPayload::is_noop`.
pub(super) fn mesh_payload(bbox: Rect) -> DrawMeshPayload {
    DrawMeshPayload {
        bbox,
        origin: Vec2::ZERO,
        fit: FitMap::IDENTITY,
        tint: RgbaF32::WHITE.to_f16(),
        vertices: Span::new(0, 3),
        idxs: Span::new(0, 3),
    }
}

pub(super) fn push_distinct_rounded_clips(buffer: &mut PaintCapture, depth: u32) {
    // Half-pixel steps keep every radius distinct and under the 200 px a 400 px box fits.
    for level in 1..=depth {
        clip_rounded(
            buffer,
            Rect::new(0.0, 0.0, 400.0, 400.0),
            Corners::all(level as f32 * 0.5),
        );
    }
}

/// A polyline command a composer test records: white, of no colors of its own, butt-capped,
/// mitred and bounded by its points unless set.
#[derive(Clone, Copy, Debug)]
pub(super) struct TestPolyline<'a> {
    points: &'a [Vec2],
    width: f32,
    colors: PolylineColors<'a>,
    color: RgbaF32,
    cap: LineCap,
    join: LineJoin,
    spin: Option<Spin>,
    origin: Vec2,
}

impl<'a> TestPolyline<'a> {
    pub(super) const fn new(points: &'a [Vec2], width: f32) -> Self {
        Self {
            points,
            width,
            colors: PolylineColors::Single,
            color: RgbaF32::WHITE,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            spin: None,
            origin: Vec2::ZERO,
        }
    }

    pub(super) const fn colors(self, colors: PolylineColors<'a>) -> Self {
        Self { colors, ..self }
    }

    /// The stroke's color, which each of `colors` multiplies.
    pub(super) const fn color(self, color: RgbaF32) -> Self {
        Self { color, ..self }
    }

    pub(super) const fn cap(self, cap: LineCap) -> Self {
        Self { cap, ..self }
    }

    pub(super) const fn join(self, join: LineJoin) -> Self {
        Self { join, ..self }
    }

    /// Its points relative to `origin`, as the encoder hands them from the owner's position.
    pub(super) const fn origin(self, origin: Vec2) -> Self {
        Self { origin, ..self }
    }

    /// Turned by `spin`, its pivot in the logical frame, as the encoder turns a stroke.
    pub(super) const fn turned(self, spin: Spin) -> Self {
        Self {
            spin: Some(spin),
            ..self
        }
    }

    /// Lowers the points and colors into `store` and records the draw onto `b`.
    pub(super) fn record(self, b: &mut PaintCapture, store: &mut RecordStore) {
        let Self {
            points,
            width,
            colors,
            color,
            cap,
            join,
            spin,
            origin,
        } = self;
        let staged = store.stage_polyline(points, colors);
        let mut lo = points[0];
        let mut hi = points[0];
        for &p in points {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        b.draw(
            DrawStrokePayload {
                path: StrokePath::Polyline(PolylinePath {
                    bbox: Rect::from_min_max(lo, hi),
                    fit: FitMap::IDENTITY,
                    points: staged.points,
                    colors: staged.colors,
                    join,
                }),
                origin,
                fill: GpuFill {
                    color: color.to_f16(),
                    ..GpuFill::default()
                },
                width,
                cap,
                dash: None,
            },
            DrawAnimation { alpha: 1.0, spin },
        );
    }
}

/// A cubic from `bbox`'s top-left to its bottom-right, sagging to its bottom edge.
pub(super) fn curve(b: &mut PaintCapture, bbox: Rect) {
    CurveBuilder::cubic(
        bbox,
        [
            bbox.min,
            Vec2::new(bbox.min.x + bbox.size.w * 0.3, bbox.max().y),
            Vec2::new(bbox.min.x + bbox.size.w * 0.7, bbox.max().y),
            bbox.max(),
        ],
    )
    .draw(b);
}

/// An effect over `r` with sharp corners, the first effect's id and two words of parameters.
pub(super) fn effect(b: &mut PaintCapture, r: Rect) {
    b.draw(effect_payload(r), DrawAnimation::STILL);
}

pub(super) fn effect_payload(rect: Rect) -> DrawClosedPayload<ClosedEffect> {
    DrawClosedPayload {
        geometry: PlacedClosed::Box(PlacedBox {
            rect,
            corners: Corners::ZERO,
        }),
        paint: ClosedEffect {
            effect: EffectId(0),
            params: Span::new(0, 2),
            images: Span::new(0, 0),
            read: EffectRead::Color { outside: None },
            opacity: 1.0,
            time: 0.0,
        },
    }
}

pub(super) fn image(b: &mut PaintCapture, r: Rect) {
    b.draw(image_payload(r, TextureId(1)), DrawAnimation::STILL);
}

/// The ticket of backdrop `i` at `rect` and σ `sigma`, at scale 1, as the ledger writes it: its
/// footprint the rect grown by the plan's reach and a pixel.
pub(super) fn ticket(i: u32, rect: Rect, sigma: f32, result: TicketResult) -> BackdropTicket {
    let plan = BlurPlan::new(sigma);
    let footprint = URect::covering(rect.inflated(PlaneBackdrop::reach(plan, 0)));
    BackdropTicket {
        capture: BackdropCapture {
            key: BackdropKey {
                owner: WidgetId::from_hash("backdrop"),
                shape: i,
            },
            footprint,
            plan,
            region: plan
                .region(footprint, footprint.max())
                .expect("a test backdrop paints"),
        },
        result,
    }
}

/// A material of σ 4 over `geometry` reading `read`, under a white fill at α 0.25 and `border`.
pub(super) fn material(
    geometry: PlacedClosed,
    read: EffectCaptureDraw,
    border: LoweredBorder,
) -> DrawClosedPayload<ClosedEffect> {
    DrawClosedPayload {
        geometry,
        paint: ClosedEffect::material(
            LoweredMaterial::fixture(4.0),
            read,
            BrushSource::Solid(RgbaF32::new(1.0, 1.0, 1.0, 0.25).to_f16()),
            border,
        ),
    }
}

pub(super) const fn sharp(rect: Rect) -> PlacedClosed {
    PlacedClosed::Box(PlacedBox {
        rect,
        corners: Corners::ZERO,
    })
}

/// A backdrop at `rect` under `ticket`, faded by `alpha`; the ticket holds its plan.
pub(super) fn ticketed(buf: &mut PaintCapture, rect: Rect, ticket: BackdropTicket, alpha: f32) {
    let read = EffectCaptureDraw {
        ticket,
        reach: CaptureReach::Px(0.0),
    };
    buf.draw(
        material(sharp(rect), read, LoweredBorder::NONE),
        DrawAnimation { alpha, spin: None },
    );
}
