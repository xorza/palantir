//! [`DrawnSink`]: the sink that keeps a walk's draws as [`Drawn`].

use crate::renderer::frontend::drawn::{Drawn, DrawnFill, DrawnPaint, DrawnPath};
use crate::renderer::frontend::paint_sink::PaintSink;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::{
    ClosedEffect, EffectRead,
};
use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
use crate::renderer::frontend::payload::draw_closed_payload::closed_image::ClosedImage;
use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
use crate::renderer::frontend::payload::draw_shadow_payload::DrawShadowPayload;
use crate::renderer::frontend::payload::draw_stroke_payload::{DrawStrokePayload, StrokePath};
use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::gpu_fill::GpuFill;
use glam::Vec2;
use palantir_core::parts::{
    CurveBasis, FillKind, LoweredBorder, LoweredShadowGeometry, NodeId, PlacedClosed, RecordStore,
    StrokeJoints, StrokeReach, Tree, rect,
};
use palantir_core::{
    Border, CubicBezier, GlyphFont, Rect, RgbaF32, Shadow, ShadowKind, TranslateScale, WidgetId,
};

/// Keeps each draw that reaches a pixel, mapped to the window's logical points.
#[derive(Debug)]
pub(super) struct DrawnSink<'a> {
    store: &'a RecordStore,
    by: Option<WidgetId>,
    space: Space,
    /// The spaces around the one in force, innermost last.
    around: Vec<Space>,
    drawn: Vec<Drawn>,
}

/// The transform and the clip a draw falls under, the clip in the window's logical points.
#[derive(Clone, Copy, Debug)]
struct Space {
    transform: TranslateScale,
    clip: Rect,
}

/// A draw in the encoder's logical frame: where it lies, and what its paint covers.
#[derive(Clone, Copy, Debug)]
struct Place {
    rect: Rect,
    covered: Rect,
}

impl Place {
    /// A draw that covers what it lies in.
    const fn of(rect: Rect) -> Self {
        Self {
            rect,
            covered: rect,
        }
    }
}

impl<'a> DrawnSink<'a> {
    /// A sink for a frame recorded into `store`, in a window of `viewport`.
    pub(super) const fn new(store: &'a RecordStore, viewport: Rect) -> Self {
        Self {
            store,
            by: None,
            space: Space {
                transform: TranslateScale::IDENTITY,
                clip: viewport,
            },
            around: Vec::new(),
            drawn: Vec::new(),
        }
    }

    pub(super) fn into_drawn(self) -> Vec<Drawn> {
        self.drawn
    }

    const fn scale(&self) -> f32 {
        self.space.transform.scale()
    }

    fn keep(&mut self, place: Place, spin: Option<Spin>, paint: DrawnPaint) {
        let Space { transform, clip } = self.space;
        let covered = spin.map_or(place.covered, |Spin { pivot, angle }| {
            rect::turned_cover(place.covered, pivot, angle)
        });
        if transform
            .apply_rect(covered)
            .clamp_to(clip)
            .is_paint_empty()
        {
            return;
        }
        self.drawn.push(Drawn {
            by: self.by.expect("a walk names the painter of each draw"),
            rect: transform.apply_rect(place.rect),
            paint,
        });
    }

    fn closed(
        &mut self,
        geometry: PlacedClosed,
        paint: ClosedFill,
        has_material: bool,
        spin: Option<Spin>,
    ) {
        let scale = self.scale();
        let fill = drawn_fill(paint.fill);
        let border = drawn_border(paint.border, scale);
        let paint = match geometry {
            PlacedClosed::Box(placed) => DrawnPaint::Box {
                corners: placed.corners.scaled_by(scale),
                fill,
                border,
                has_material,
            },
            PlacedClosed::Triangle(_) => DrawnPaint::Triangle {
                fill,
                border,
                has_material,
            },
        };
        self.keep(Place::of(geometry.bounds()), spin, paint);
    }

    fn pop(&mut self) {
        self.space = self.around.pop().expect("a pop follows its push");
    }
}

impl PaintSink for DrawnSink<'_> {
    fn painter(&mut self, tree: &Tree, node: NodeId) {
        self.by = Some(tree.cur.nodes.widget_id()[node.idx()]);
    }

    fn push_clip(&mut self, payload: PushClipPayload) {
        self.around.push(self.space);
        let Space { transform, clip } = self.space;
        self.space.clip = transform.apply_rect(payload.rect).clamp_to(clip);
    }

    fn pop_clip(&mut self) {
        self.pop();
    }

    fn push_transform(&mut self, transform: TranslateScale) {
        self.around.push(self.space);
        self.space.transform = self.space.transform.compose(transform);
    }

    fn pop_transform(&mut self) {
        self.pop();
    }

    fn fill(&mut self, payload: DrawClosedPayload<ClosedFill>, spin: Option<Spin>) {
        self.closed(payload.geometry, payload.paint, false, spin);
    }

    fn shadow(&mut self, payload: DrawShadowPayload, spin: Option<Spin>) {
        let DrawShadowPayload { source, shadow } = payload;
        let scale = self.scale();
        let LoweredShadowGeometry {
            offset,
            blur,
            spread,
        } = shadow.geometry();
        let place = Place {
            rect: source.rect,
            covered: shadow.paint_rect(source.rect),
        };
        let shadow = Shadow {
            color: RgbaF32::from(shadow.color),
            offset: offset * scale,
            blur: blur * scale,
            spread: spread * scale,
            kind: if shadow.inset() {
                ShadowKind::Inset
            } else {
                ShadowKind::Drop
            },
        };
        self.keep(place, spin, DrawnPaint::Shadow { shadow });
    }

    fn text(&mut self, payload: DrawTextPayload, spin: Option<Spin>) {
        let DrawTextPayload {
            rect,
            ink,
            color,
            text,
        } = payload;
        let scale = self.scale();
        let font = text.key.font(self.store.families());
        let place = Place {
            rect,
            covered: rect.inflated_by(ink),
        };
        let paint = DrawnPaint::Text {
            text: self.store.text.interned().resolve(text.span).to_owned(),
            font: GlyphFont {
                font_size: font.font_size * scale,
                line_height: font.line_height * scale,
                ..font
            },
            color: RgbaF32::from(color),
        };
        self.keep(place, spin, paint);
    }

    fn mesh(&mut self, payload: DrawMeshPayload, spin: Option<Spin>) {
        let rect = moved(payload.bbox, payload.origin);
        self.keep(Place::of(rect), spin, DrawnPaint::Mesh {});
    }

    fn stroke(&mut self, payload: DrawStrokePayload, spin: Option<Spin>) {
        let DrawStrokePayload {
            path,
            origin,
            fill,
            width,
            cap,
            dash: _,
        } = payload;
        let transform = self.space.transform;
        let at = |p: Vec2| transform.apply_point(origin + p);
        let (bbox, joints, path) = match path {
            StrokePath::Curve(basis) => {
                let path = match basis {
                    CurveBasis::Cubic(CubicBezier { p0, p1, p2, p3 }) => {
                        DrawnPath::Cubic(CubicBezier {
                            p0: at(p0),
                            p1: at(p1),
                            p2: at(p2),
                            p3: at(p3),
                        })
                    }
                    CurveBasis::Arc(arc) => DrawnPath::Arc {
                        center: at(arc.center),
                        radius: arc.radius * transform.scale(),
                        start: arc.start_angle,
                        sweep: arc.extent.sweep(),
                    },
                };
                (basis.bbox(), StrokeJoints::Unjoined, path)
            }
            StrokePath::Polyline(line) => {
                let points = &self.store.polyline_points[line.points.range()];
                (
                    line.bbox,
                    StrokeJoints::polyline(line.points.len, line.join),
                    DrawnPath::Points(points.iter().map(|&p| at(line.fit.apply(p))).collect()),
                )
            }
        };
        let rect = moved(bbox, origin);
        let covered = StrokeReach {
            width,
            fringe: 0.0,
            cap,
            joints,
        }
        .bbox(rect);
        let paint = DrawnPaint::Stroke {
            path,
            width: width * transform.scale(),
            cap,
            color: RgbaF32::from(fill.color),
        };
        self.keep(Place { rect, covered }, spin, paint);
    }

    fn image(&mut self, payload: DrawClosedPayload<ClosedImage>, spin: Option<Spin>) {
        let ClosedImage { rect, tint, .. } = payload.paint;
        let tint = RgbaF32::from(tint);
        self.keep(Place::of(rect), spin, DrawnPaint::Image { tint });
    }

    fn icon(&mut self, payload: DrawIconPayload, spin: Option<Spin>) {
        let tint = RgbaF32::from(payload.tint);
        self.keep(Place::of(payload.rect), spin, DrawnPaint::Icon { tint });
    }

    fn effect(&mut self, payload: DrawClosedPayload<ClosedEffect>, spin: Option<Spin>) {
        let DrawClosedPayload { geometry, paint } = payload;
        let rect = geometry.bounds();
        let covered = match paint.read {
            EffectRead::Material { capture: _, stage } => {
                self.closed(geometry, stage.paint, true, spin);
                return;
            }
            EffectRead::Color {
                outside: Some(past),
            } => rect.inflated(past),
            EffectRead::Color { outside: None } | EffectRead::Backdrop { .. } => rect,
        };
        let time_s = paint.time;
        self.keep(Place { rect, covered }, spin, DrawnPaint::Effect { time_s });
    }
}

fn drawn_fill(fill: GpuFill) -> DrawnFill {
    if fill.kind == FillKind::SOLID {
        DrawnFill::Solid(RgbaF32::from(fill.color))
    } else {
        DrawnFill::Gradient
    }
}

fn drawn_border(border: LoweredBorder, scale: f32) -> Border {
    Border {
        color: RgbaF32::from(border.color),
        width: border.width * scale,
    }
}

fn moved(rect: Rect, by: Vec2) -> Rect {
    Rect {
        min: rect.min + by,
        size: rect.size,
    }
}
