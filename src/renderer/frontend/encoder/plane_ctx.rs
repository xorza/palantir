//! [`PlaneCtx`]: one plane's encode walk, built per tree by
//! [`Encoder::encode`](crate::renderer::frontend::encoder::Encoder::encode).

use crate::cascade::plane_cascade::PlaneCascade;
use crate::layout::plane_layout::PlaneLayout;
use crate::layout::text::text_runs::TextRuns;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::backdrop_key::BackdropKey;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::image::image_filter::{ImageDownsample, ImageFilter};
use crate::primitives::paint::image::image_placement::FitRect;
use crate::renderer::backdrop_captures::BackdropTicket;
use crate::renderer::frontend::encoder::cull_region::CullRegion;
use crate::renderer::frontend::encoder::gradient_resolver::GradientPass;
use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
use crate::renderer::frontend::payload::brush_source::BrushSource;
use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::{
    ClosedEffect, EffectCaptureDraw, EffectRead,
};
use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
use crate::renderer::frontend::payload::draw_closed_payload::closed_image::{
    ClosedImage, GpuViewDraw,
};
use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
use crate::renderer::frontend::payload::draw_shadow_payload::DrawShadowPayload;
use crate::renderer::frontend::payload::draw_stroke_payload::{
    DrawStrokePayload, PolylinePath, StrokePath,
};
use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::gpu_fill::GpuFill;
use crate::renderer::render_buffer::image_flags::ImageFlags;
use crate::renderer::row_table::lut_row::LutRow;
use crate::scene::tree::Tree;
use crate::scene::tree::iter::TreeItem;
use crate::scene::tree::node_id::NodeId;
use crate::scene::tree::paint_animations::PaintAnimationCursor;
use crate::shape::geometry::box_geometry::PlacedBox;
use crate::shape::geometry::closed_geometry::PlacedClosed;
use crate::shape::geometry::placed_stroke::PlacedStroke;
use crate::shape::geometry::stroke_geometry::{PolylineGeometry, StrokeGeometry};
use crate::shape::paint::closed_paint::{ClosedPaint, RecordedRead};
use crate::shape::paint::curve_ramp::CurveRamp;
use crate::shape::paint::image_source::ImageSource;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_material::LoweredMaterial;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::paint::lowered_shadow::LoweredShadow;
use crate::shape::paint::lowered_stroke::LoweredStroke;
use crate::shape::record::{ShapeRecord, TextAnchor};
use crate::shape::record_store::recorded_gradients::GradientId;
use crate::text::shaped_ref::ShapedTextRef;
use crate::text::shaped_text::ShapedText;
use glam::Vec2;
use std::time::Duration;

/// One shape of a node's paint stream: its owner, its index in the owner's shapes, the record, and
/// what a text record measured to.
#[derive(Clone, Copy, Debug)]
struct ShapeItem<'s> {
    owner: NodeId,
    idx: u32,
    record: &'s ShapeRecord,
    shaped: Option<ShapedText>,
}

/// What one plane's encode walk reads and where it stands: the plane's tree, layout and cascade,
/// the frame's inputs, and the walk's own cursors.
#[derive(Debug)]
pub(super) struct PlaneCtx<'a, 'g> {
    pub(super) tree: &'a Tree,
    pub(super) layout: &'a PlaneLayout,
    /// The plane's cascade: its nodes' input hashes and subtree paint rects, and its backdrops in
    /// paint order.
    pub(super) cascade: &'a PlaneCascade,
    pub(super) frame: EncodeFrame<'a>,
    pub(super) gradients: &'a mut GradientPass<'g>,
    pub(super) paint_animation_cursor: PaintAnimationCursor<'a>,
    /// The ticket of each of the plane's backdrops.
    pub(super) tickets: &'a [Option<BackdropTicket>],
    pub(super) next_backdrop: usize,
}

/// What every plane of a frame encodes under.
#[derive(Clone, Copy, Debug)]
pub(super) struct EncodeFrame<'a> {
    pub(super) damage_filter: Option<CullRegion<'a>>,
    /// Logical-px inflation of each subtree paint rect before the damage cull, covering the AA pad
    /// the backend PreClears.
    pub(super) damage_cull_margin: f32,
    pub(super) viewport: Rect,
    pub(super) now: Duration,
}

/// What makes a shape a material's: its material, and what it reads, the ticket the backdrop
/// ledger wrote for it.
#[derive(Clone, Copy, Debug)]
struct BackdropLook {
    material: LoweredMaterial,
    read: EffectCaptureDraw,
}

/// A stroke record as one paint call draws it: its path, its lowered stroke, and what its paint
/// animation does to it this frame.
#[derive(Clone, Copy, Debug)]
struct StrokeItem {
    geometry: StrokeGeometry,
    stroke: LoweredStroke,
    animation: DrawAnimation,
}

/// A closed fill as one paint call draws it: the shape in the logical frame, its fill, border and
/// shadow, the material it shows through where it wears one, and what its paint animation does to
/// it this frame.
#[derive(Clone, Copy, Debug)]
struct FillItem {
    geometry: PlacedClosed,
    fill: LoweredBrush,
    border: LoweredBorder,
    shadow: LoweredShadow,
    backdrop: Option<BackdropLook>,
    animation: DrawAnimation,
}

/// Where a backdrop is recorded: by its owner, as its shape at `shape_idx`.
#[derive(Clone, Copy, Debug)]
struct BackdropSite {
    owner: NodeId,
    shape_idx: u32,
}

impl PlaneCtx<'_, '_> {
    /// What makes the rect recorded at `site` a material's box: `material` and what it reads;
    /// `None` for a rect of no material, or a backdrop the cascade lists not.
    fn backdrop_look(
        &mut self,
        site: BackdropSite,
        material: Option<LoweredMaterial>,
    ) -> Option<BackdropLook> {
        let material = material?;
        let read = EffectCaptureDraw {
            ticket: self.backdrop_ticket(site)?,
            reach: material.capture.reach,
        };
        Some(BackdropLook { material, read })
    }

    /// Paint a closed fill, a node's chrome or a shape's: a box's drop shadow under its fill, its
    /// fill or its material, and its inset shadow over the fill inside its border, in the order of
    /// CSS Backgrounds 3 §7.1. A material draws its fill and border over the whole shape, in one
    /// draw.
    fn paint_fill(&mut self, item: FillItem, out: &mut impl PaintSink) {
        let FillItem {
            geometry,
            fill,
            border,
            shadow,
            backdrop,
            animation,
        } = item;
        let fill = self.brush_source(fill);
        // A drop shadow is cast by the box, under its fill; an inset one by its padding box, over
        // it.
        let inset = shadow.inset();
        let shadow = match geometry {
            PlacedClosed::Box(placed) if inset => {
                let width = border.width;
                let padding_box = Rect {
                    min: Vec2::ZERO,
                    size: placed.rect.size,
                }
                .deflated(width);
                let source = PlacedBox {
                    rect: placed.rect.resolve_local(Some(padding_box)),
                    corners: placed
                        .corners
                        .inner(placed.rect.size, Spacing::saturating([width; 4])),
                };
                Some(DrawShadowPayload { source, shadow })
            }
            PlacedClosed::Box(placed) => Some(DrawShadowPayload {
                source: placed,
                shadow,
            }),
            PlacedClosed::Triangle(_) => {
                debug_assert!(shadow.is_noop(), "a triangle casts no shadow");
                None
            }
        };
        if let Some(shadow) = shadow.filter(|_| !inset) {
            out.draw(shadow, animation);
        }
        match backdrop {
            Some(look) => out.draw(
                DrawClosedPayload {
                    geometry,
                    paint: ClosedEffect::material(look.material, look.read, fill, border),
                },
                animation,
            ),
            None => out.draw(
                DrawClosedPayload {
                    geometry,
                    paint: ClosedFill::new(fill, border),
                },
                animation,
            ),
        }
        if let Some(shadow) = shadow.filter(|_| inset) {
            out.draw(shadow, animation);
        }
    }

    /// Draw `item` in `owner_rect`, faded and turned by its animation. A polyline crosses with its
    /// staged points and colors, fitted to the owner. A cubic or an arc places in the owner: its
    /// curve on the curve pipeline, owner-local, the basis crossing verbatim so cull, spin and
    /// sub-instance sizing stay one code path; or its cap's dot as a box, in the stroke color
    /// times the ramp at its start.
    fn paint_stroke(&mut self, item: StrokeItem, owner_rect: Rect, out: &mut impl PaintSink) {
        let StrokeItem {
            geometry,
            stroke,
            animation,
        } = item;
        let ramp_row = match stroke.ramp {
            CurveRamp::None => None,
            CurveRamp::Interned { id, hash: _ } => Some(self.gradient_row(id)),
        };
        let payload = |path| DrawStrokePayload {
            path,
            origin: owner_rect.min,
            fill: GpuFill::curve(stroke.color, ramp_row),
            width: stroke.width,
            cap: stroke.cap,
            dash: stroke.dash,
        };
        let place = match geometry {
            StrokeGeometry::Polyline(PolylineGeometry {
                points,
                colors,
                bbox,
                placement,
                content_hash: _,
            }) => {
                debug_assert!(ramp_row.is_none(), "a polyline draws no ramp");
                let fit = placement.map(bbox, owner_rect.size);
                out.draw(
                    payload(StrokePath::Polyline(PolylinePath {
                        bbox: fit.apply_rect(bbox),
                        fit,
                        points,
                        colors,
                        join: stroke.join,
                    })),
                    animation,
                );
                return;
            }
            StrokeGeometry::Bezier(geometry) => {
                geometry.place(owner_rect.size, stroke.cap, stroke.width)
            }
            StrokeGeometry::Arc(geometry) => {
                geometry.place(owner_rect.size, stroke.cap, stroke.width)
            }
        };
        match place {
            PlacedStroke::Curve(basis) => out.draw(payload(StrokePath::Curve(basis)), animation),
            PlacedStroke::Dot(PlacedBox { rect, corners }) => {
                let color = match stroke.ramp {
                    CurveRamp::None => stroke.color,
                    CurveRamp::Interned { id, hash: _ } => RgbaF32::from(stroke.color)
                        .tinted(self.gradients.ramp(id).color_at(0.0))
                        .to_f16(),
                };
                let dot = PlacedClosed::Box(PlacedBox {
                    rect: owner_rect.resolve_local(Some(rect)),
                    corners,
                });
                out.draw(
                    DrawClosedPayload {
                        geometry: dot,
                        paint: ClosedFill::new(BrushSource::Solid(color), LoweredBorder::NONE),
                    },
                    animation,
                );
            }
            PlacedStroke::Nothing => {}
        }
    }

    /// The ticket of the backdrop recorded at `site`, as the tree lists it; `None` for a backdrop
    /// the cascade lists not, whose rect lies outside every clip.
    fn backdrop_ticket(&mut self, site: BackdropSite) -> Option<BackdropTicket> {
        let BackdropSite { owner, shape_idx } = site;
        let entries = &self.tree.backdrops;
        let at = entries
            .binary_search_by_key(&shape_idx, |entry| entry.shape_idx)
            .expect("a painted backdrop is listed");
        let key = BackdropKey {
            owner: self.tree.records.widget_id()[owner.idx()],
            shape: entries[at].row,
        };
        let Some(ahead) = self.cascade.backdrops[self.next_backdrop..]
            .iter()
            .position(|backdrop| backdrop.key == key)
        else {
            debug_assert!(
                !self.cascade.backdrops[..self.next_backdrop]
                    .iter()
                    .any(|backdrop| backdrop.key == key),
                "backdrops paint in the cascade's order"
            );
            return None;
        };
        let at = self.next_backdrop + ahead;
        self.next_backdrop = at + 1;
        let ticket = self.tickets[at];
        if let Some(ticket) = ticket {
            debug_assert_eq!(ticket.capture.key, key, "a backdrop's ticket is its own");
        }
        ticket
    }

    #[inline]
    fn brush_source(&mut self, brush: LoweredBrush) -> BrushSource {
        self.gradients.source(brush)
    }

    fn gradient_row(&mut self, id: GradientId) -> LutRow {
        self.gradients.resolve(id).lut_row
    }

    /// Whether a partial frame repaints nothing of `screen`, a paint rect of the cascade's, which
    /// is inflated by `damage_cull_margin` to cover the AA pad the backend PreClears, else a draw
    /// in the pad ring is cleared but skipped.
    fn misses_damage(&self, screen: Rect) -> bool {
        self.frame.damage_filter.is_some_and(|region| {
            !region.any_intersects(screen.inflated(self.frame.damage_cull_margin))
        })
    }

    /// Emits one of a node's shapes.
    fn emit_one_shape(&mut self, item: ShapeItem<'_>, out: &mut impl PaintSink) {
        let ShapeItem {
            owner: id,
            idx: shape_idx,
            record: shape,
            shaped,
        } = item;
        // Shape setters check every input, so nothing non-finite reaches here. No "not a no-op"
        // assert: that needs resolved geometry, which first exists in `Draw*Payload::is_noop`.
        debug_assert!(
            !shape.has_nan(),
            "a NaN reached the encoder past the shape setters' checks: {shape:?}",
        );
        let paint_mod = self
            .paint_animation_cursor
            .sample(shape_idx, self.frame.now);
        if is_invisible(paint_mod.alpha) {
            return;
        }
        let owner_rect = self.layout.rect[id.idx()];
        let animation = DrawAnimation {
            alpha: paint_mod.alpha,
            spin: Spin::about_owner(owner_rect, paint_mod.rotation),
        };
        match shape {
            ShapeRecord::Closed { geometry, paint } => {
                let Some(placed) = geometry.place(owner_rect) else {
                    return;
                };
                let site = BackdropSite {
                    owner: id,
                    shape_idx,
                };
                match paint {
                    ClosedPaint::Fill(paint) => {
                        let LoweredPaint {
                            fill,
                            border,
                            shadow,
                            material,
                        } = *paint;
                        let backdrop = self.backdrop_look(site, material);
                        self.paint_fill(
                            FillItem {
                                geometry: placed,
                                fill,
                                border,
                                shadow,
                                backdrop,
                                animation,
                            },
                            out,
                        );
                    }
                    ClosedPaint::Image {
                        tint,
                        source,
                        placement,
                        min_filter,
                        mag_filter,
                        downsample,
                    } => {
                        // Either source carries its texture id; a `GpuView` also names its owner,
                        // whose callback the backend finds in `GpuViews`, and the epoch saying
                        // whether the target is current.
                        let (handle, view) = match source {
                            ImageSource::Texture { id, .. } => (*id, None),
                            ImageSource::GpuView { id: target, epoch } => {
                                let owner = self.tree.records.widget_id()[id.idx()];
                                (
                                    *target,
                                    Some(GpuViewDraw {
                                        owner,
                                        epoch: *epoch,
                                    }),
                                )
                            }
                        };
                        let FitRect {
                            rect,
                            uv_min,
                            uv_size,
                        } = placement.resolve(placed.bounds(), source.intrinsic());
                        let mut flags = ImageFlags::NONE;
                        if placement.is_tiled() {
                            flags = flags.union(ImageFlags::TILED);
                        }
                        if *min_filter == ImageFilter::Nearest {
                            flags = flags.union(ImageFlags::MIN_NEAREST);
                        }
                        if *mag_filter == ImageFilter::Nearest {
                            flags = flags.union(ImageFlags::MAG_NEAREST);
                        }
                        flags = flags.union(match *downsample {
                            ImageDownsample::Single => ImageFlags::NONE,
                            ImageDownsample::Mean => ImageFlags::TAPS_MEAN,
                            ImageDownsample::Peak => ImageFlags::TAPS_PEAK,
                        });
                        out.draw(
                            DrawClosedPayload {
                                geometry: placed,
                                paint: ClosedImage {
                                    rect,
                                    uv_min,
                                    uv_size,
                                    tint: *tint,
                                    handle,
                                    flags,
                                    view,
                                },
                            },
                            animation,
                        );
                    }
                    ClosedPaint::Icon {
                        handle,
                        fit,
                        tint,
                        desaturate,
                    } => out.draw(
                        DrawIconPayload {
                            rect: fit.place_artwork(placed.bounds(), handle.view_box()),
                            icon: handle.icon,
                            tint: *tint,
                            desaturate: *desaturate,
                        },
                        animation,
                    ),
                    // An effect fades, turns and reads its time with its paint animation. A
                    // backdrop effect the cascade lists not lies outside every clip.
                    ClosedPaint::Effect {
                        read,
                        effect,
                        params,
                        images,
                        content_hash: _,
                    } => {
                        let read = match *read {
                            RecordedRead::Color { outside } => EffectRead::Color { outside },
                            RecordedRead::Backdrop { capture } => {
                                let Some(ticket) = self.backdrop_ticket(site) else {
                                    return;
                                };
                                EffectRead::Backdrop {
                                    capture: EffectCaptureDraw {
                                        ticket,
                                        reach: capture.reach,
                                    },
                                }
                            }
                        };
                        out.draw(
                            DrawClosedPayload {
                                geometry: placed,
                                paint: ClosedEffect {
                                    effect: *effect,
                                    params: *params,
                                    images: *images,
                                    read,
                                    opacity: 1.0,
                                    time: paint_mod.time,
                                },
                            },
                            animation,
                        );
                    }
                }
            }
            ShapeRecord::Text {
                local_origin,
                text,
                color,
                align,
                ..
            } => {
                let shaped = shaped.expect("a text record always draws its run from the cursor");
                let Some(key) = shaped.key else {
                    return;
                };
                // `None`: the bbox is placed in the owner's padded inner rect via
                // `Align::place_in`; `Some(origin)`: at `owner.min + origin`. Shared with the
                // cascade (`TextAnchor::bbox_local`), so damage agrees with paint.
                let anchor = TextAnchor {
                    local_origin: *local_origin,
                    align: *align,
                };
                let local = anchor.bbox_local(
                    owner_rect.size,
                    self.tree.records.layout()[id.idx()].padding,
                    shaped.extent.size,
                );
                let rect = owner_rect.resolve_local(Some(local));
                out.draw(
                    DrawTextPayload {
                        rect,
                        ink: shaped.extent.ink,
                        color: *color,
                        text: ShapedTextRef::new(key, text),
                    },
                    animation,
                );
            }
            ShapeRecord::Stroke { geometry, stroke } => self.paint_stroke(
                StrokeItem {
                    geometry: *geometry,
                    stroke: *stroke,
                    animation,
                },
                owner_rect,
                out,
            ),
            ShapeRecord::Mesh {
                placement,
                tint,
                vertices,
                idxs,
                bbox,
                content_hash: _,
            } => {
                let fit = placement.map(*bbox, owner_rect.size);
                out.draw(
                    DrawMeshPayload {
                        bbox: fit.apply_rect(*bbox),
                        origin: owner_rect.min,
                        fit,
                        tint: *tint,
                        vertices: *vertices,
                        idxs: *idxs,
                    },
                    animation,
                );
            }
        }
    }

    /// Paints `id` and its subtree in paint order; called once per root.
    pub(super) fn encode_node(&mut self, id: NodeId, out: &mut impl PaintSink) {
        if self.cascade.cascade_inputs[id.idx()].invisible() {
            return;
        }

        let subtree_paint_rect = self.cascade.subtree_paint_rects[id.idx()];
        if !subtree_paint_rect.intersects(self.frame.viewport) {
            return;
        }

        if self.misses_damage(subtree_paint_rect) {
            return;
        }

        let rect = self.layout.rect[id.idx()];

        // Clip is in parent space (pre-transform); the transform applies inside it, to children
        // only. Chrome paints before the clip is pushed: `Tree::open_node` folds its border into
        // the padding that deflates the clip, and chrome self-clips via its SDF. Chrome is `None`
        // only when every part is no-op. The focus ring paints last, over the content, in the
        // chrome's space.
        let clip = self.tree.records.attrs()[id.idx()].clip_mode().is_clip();
        let chrome = self.tree.chrome(id);

        if let Some(chrome) = chrome {
            let geometry = PlacedClosed::Box(PlacedBox {
                rect,
                corners: chrome.corners,
            });
            self.paint_fill(
                FillItem {
                    geometry,
                    fill: chrome.fill,
                    border: chrome.border,
                    shadow: chrome.shadow,
                    backdrop: None,
                    animation: DrawAnimation::STILL,
                },
                out,
            );
        }

        if clip {
            let mask_rect = self.tree.records.layout()[id.idx()].inner_rect(rect);
            out.push_clip(match self.tree.rounded_corners(id, rect) {
                Some(corners) => PushClipPayload {
                    rect: mask_rect,
                    corners,
                },
                None => PushClipPayload::rect(mask_rect),
            });
        }

        let transform = self.tree.anchored_transform(id, rect);

        // The body paints inside the node's transform; chrome stays in parent space, so a transform
        // pans/zooms content while the chrome stays anchored.
        if let Some(t) = transform {
            out.push_transform(t);
        }
        let mut runs = TextRuns::new(self.layout.text_spans[id.idx()]);
        let tree = self.tree;
        // The node's paint rows: the chrome's where it has one, then one an item.
        let rows = &self.cascade.paint_arena.rows_of(id.idx())[usize::from(chrome.is_some())..];
        debug_assert_eq!(
            rows.len(),
            tree.tree_items(id).count(),
            "the cascade pushes a paint row for each item the encoder walks"
        );
        for (item, row) in tree.tree_items(id).zip(rows) {
            match item {
                TreeItem::ShapeRecord(idx, record) => {
                    let shaped = runs.shaped(record, self.layout);
                    // The animation cursor and the tickets find their own place past a skipped
                    // shape, as past a skipped node.
                    if self.misses_damage(row.screen) {
                        continue;
                    }
                    let item = ShapeItem {
                        owner: id,
                        idx,
                        record,
                        shaped,
                    };
                    self.emit_one_shape(item, out);
                }
                TreeItem::Child(child) => {
                    self.encode_node(child.id, out);
                }
            }
        }
        debug_assert!(
            runs.is_drained(),
            "encoder text count differs from the node's shaped-text span",
        );
        if transform.is_some() {
            out.pop_transform();
        }

        if clip {
            out.pop_clip();
        }

        if let Some(chrome) = chrome
            && chrome.ring
        {
            self.paint_ring(rect, chrome.corners, out);
        }
    }

    /// Paint the focus ring at the edge of a node's `rect`, its inner band inside its outer one.
    fn paint_ring(&mut self, rect: Rect, corners: Corners, out: &mut impl PaintSink) {
        let LoweredRing { outer, inner } = self.tree.focus_ring;
        let inset = Spacing::saturating([outer.width; 4]);
        for (band, rect, corners) in [
            (outer, rect, corners),
            (
                inner,
                rect.deflated(outer.width),
                corners.inner(rect.size, inset),
            ),
        ] {
            let fill = self.brush_source(LoweredBrush::Solid(RgbaF16::TRANSPARENT));
            out.draw(
                DrawClosedPayload {
                    geometry: PlacedClosed::Box(PlacedBox { rect, corners }),
                    paint: ClosedFill::new(fill, band),
                },
                DrawAnimation::STILL,
            );
        }
    }
}
