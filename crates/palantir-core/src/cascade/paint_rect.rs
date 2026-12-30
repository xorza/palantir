//! How much of the screen one node's paint can reach, and the damage that comes to.

use crate::cascade::paint::{PaintArena, PaintRow};
use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::span::Span;
use crate::layout::plane_layout::PlaneLayout;
use crate::layout::text::text_runs::TextRuns;
use crate::primitives::geometry::fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::paint::antialias::AA_HALF_WIDTH;
use crate::primitives::paint::line_style::LineCap;
use crate::scene::tree::Tree;
use crate::scene::tree::iter::TreeItem;
use crate::scene::tree::node_id::NodeId;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::placed_stroke::PlacedStroke;
use crate::shape::geometry::stroke_geometry::{PolylineGeometry, StrokeGeometry};
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::record::{ShapeRecord, TextAnchor};
use crate::shape::stroke_bounds::{StrokeJoints, StrokeReach};
use crate::text;
use crate::text::shaped_text::ShapedText;
use glam::Vec2;
use std::hash::Hash;

/// How an owner-local rect reaches screen space: translate by the owner's arranged `origin`, then
/// apply `transform`, the parent's for chrome and the shape transform for shapes.
#[derive(Clone, Copy, Debug)]
struct Lift {
    origin: Vec2,
    transform: TranslateScale,
}

impl Lift {
    #[inline]
    fn to_screen(self, local: Rect, clip: Option<Rect>) -> Rect {
        let r = self.transform.apply_rect(Rect {
            min: self.origin + local.min,
            size: local.size,
        });
        clip_screen(r, clip)
    }
}

/// A screen rect held inside an optional clip. `None` means "no clip on this branch", not "clip
/// to nothing".
#[inline]
pub(super) fn clip_screen(screen: Rect, clip: Option<Rect>) -> Rect {
    clip.map_or(screen, |c| screen.clamp_to(c))
}

/// Pad a text shape's screen rect by [`text::paint_slack`] of its local inked size at
/// `display_scale`, then clamp it to `clip`: the composer paints at the ladder-snapped scale and
/// each glyph on the pixel grid, the cascade lifts at the unsnapped scale and the exact ink.
#[inline]
fn inflate_text_damage(screen: Rect, inked: Size, display_scale: f32, clip: Option<Rect>) -> Rect {
    // A run with no ink has no slack. `screen` is not clipped yet: a run just past the clip can
    // still reach into it by its slack.
    if screen.is_paint_empty() {
        return screen;
    }
    let Size { w: pad_w, h: pad_h } = text::paint_slack(inked, display_scale);
    let inflated = Rect {
        min: Vec2::new(screen.min.x - pad_w, screen.min.y - pad_h),
        size: Size {
            w: screen.size.w + 2.0 * pad_w,
            h: screen.size.h + 2.0 * pad_h,
        },
    };
    clip_screen(inflated, clip)
}

/// What a run's pixels follow from that its content hash leaves out, and its clipped rect may hide:
/// the padding that places an anchored run, and the shape measure gave it.
#[inline]
fn run_state(anchor: TextAnchor, padding: Spacing, shaped: ShapedText) -> ContentHash {
    let mut state = Hasher::new();
    shaped.key.hash(&mut state);
    if anchor.local_origin.is_none() {
        padding.hash(&mut state);
    }
    ContentHash::finish(&state)
}

/// Where a node's rows go.
#[derive(Debug)]
pub(super) enum Rows<'a> {
    Append(&'a mut Vec<PaintRow>),
    /// Over the rows the node had. `count` is how many came, those past the last slot included.
    Patch {
        slots: &'a mut [PaintRow],
        count: &'a mut usize,
    },
}

impl Rows<'_> {
    #[inline]
    fn push(&mut self, row: PaintRow) {
        match self {
            Self::Append(rows) => rows.push(row),
            Self::Patch { slots, count } => {
                if let Some(slot) = slots.get_mut(**count) {
                    *slot = row;
                }
                **count += 1;
            }
        }
    }
}

/// One node's rows as they are pushed, and the screen union of those that produce pixels.
#[derive(Debug)]
struct PaintSpan<'a> {
    rows: Rows<'a>,
    /// Seeded at `Rect::ZERO`, `Rect::union`'s identity: a node painting nothing folds to zero and
    /// a fully-clipped shape cannot drag the extent to the clip edge.
    union: Rect,
}

impl PaintSpan<'_> {
    /// Push one paint row and fold its screen rect into the union in one step, so
    /// [`PaintRectCtx::compute_paint_rect`]'s invariant cannot desync. A paint-empty screen still
    /// pushes its row (damage matches by identity) but drops out of the union.
    #[inline]
    fn push(&mut self, screen: Rect, hash: ContentHash) {
        self.union = self.union.union(screen);
        self.rows.push(PaintRow { screen, hash });
    }

    /// Push a row that produces no pixels of its own (an invisible chrome, a child marker) without
    /// touching the union.
    #[inline]
    fn push_unpainted(&mut self, hash: ContentHash) {
        self.rows.push(PaintRow {
            screen: Rect::ZERO,
            hash,
        });
    }
}

/// Inputs to [`Self::compute_paint_rect`], threaded from `run_tree`.
///
/// Everything here the walk already holds: `shape_transform` (`parent ∘ self_anchored`) and
/// `clips` are computed once to avoid re-probing columns, and `visible_rect` is pushed into `hits`
/// and `entries` anyway. [`Self::has_children`] is here because the walk decides a leaf's rollup
/// on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct PaintRectCtx<'a> {
    pub(super) tree: &'a Tree,
    pub(super) layout: &'a PlaneLayout,
    pub(super) node: NodeId,
    pub(super) visible_rect: Rect,
    pub(super) parent_transform: TranslateScale,
    pub(super) parent_clip: Option<Rect>,
    pub(super) shape_clip: Option<Rect>,
    pub(super) shape_transform: TranslateScale,
    /// The node's own rounded clip as its descendants inherit it
    /// ([`CascadeCtx::rounded`](crate::cascade::engine::CascadeCtx::rounded)), zero without one.
    pub(super) own_clip: ContentHash,
    pub(super) display_scale: f32,
    pub(super) clips: bool,
    pub(super) has_children: bool,
    pub(super) invisible: bool,
}

impl PaintRectCtx<'_> {
    /// Append the node's rows to `arena` as its span. Returns [`Self::compute_paint_rect`]'s rect.
    #[inline(always)]
    pub(super) fn append(self, arena: &mut PaintArena) -> Rect {
        let node = self.node.idx();
        let start = arena.rows.len() as u32;
        let rect = self.compute_paint_rect(Rows::Append(&mut arena.rows));
        arena.node_spans[node] = Span::new(start, arena.rows.len() as u32 - start);
        rect
    }

    /// Overwrite the node's rows in `arena` in place. Returns [`Self::compute_paint_rect`]'s rect,
    /// or `None` when the node now has another count of rows: its span is then half written, no
    /// other one is touched, and the plane is to be repacked.
    #[inline(always)]
    pub(super) fn patch(self, arena: &mut PaintArena) -> Option<Rect> {
        let span = arena.node_spans[self.node.idx()];
        let mut count = 0;
        let rect = self.compute_paint_rect(Rows::Patch {
            slots: &mut arena.rows[span.range()],
            count: &mut count,
        });
        (count == span.len as usize).then_some(rect)
    }

    /// Push every paint row for `node` to `rows`: chrome at row 0 when present, then direct shapes
    /// and child markers in record order. Returns the screen union of the rows that produce pixels,
    /// the `subtree_paint_rects` seed for the encoder's cull.
    ///
    /// Chrome rides `parent_transform`; shapes ride `shape_transform`. Child markers are pushed raw
    /// (zero screen, child `WidgetId` as hash) so damage sees paint-order interleave.
    ///
    /// An invisible node gets no row and `Rect::ZERO`, so a hidden subtree does not inflate its
    /// ancestors' `subtree_paint_rects` and defeat the cull. Damage reads the emptied span as a
    /// rows-to-rowless transition. `Tree::container_text` uses the same reading, which [`TextRuns`]'
    /// text-record pairing depends on.
    ///
    /// # Invariant
    ///
    /// The returned rect is the union of the non-paint-empty rows plus the clip-only fold, so it
    /// equals `paint::union_screens` except for a chromeless clip-only container, where it adds
    /// that container's visible rect: the encoder culls on it, while damage must not invent pixels.
    /// [`PaintSpan::push`] keeps union and rows in lockstep; child markers bypass it, and the
    /// clip-only branch is the one fold-without-push.
    // Inlined into each caller, where the variant of `rows` is known, so each way compiles apart. It
    // is too long for the compiler to do so by itself.
    #[inline(always)]
    pub(super) fn compute_paint_rect(self, rows: Rows<'_>) -> Rect {
        let Self {
            tree,
            layout,
            node,
            visible_rect,
            parent_transform,
            parent_clip,
            shape_clip,
            shape_transform,
            own_clip,
            display_scale,
            clips,
            has_children,
            invisible,
        } = self;
        if invisible {
            return Rect::ZERO;
        }
        let layout_rect = layout.rect[node.idx()];
        let mut span = PaintSpan {
            rows,
            union: Rect::ZERO,
        };
        let chrome = Lift {
            origin: layout_rect.min,
            transform: parent_transform,
        };
        let shape = Lift {
            origin: layout_rect.min,
            transform: shape_transform,
        };

        let owner_local = Rect {
            min: Vec2::ZERO,
            size: layout_rect.size,
        };

        match tree.chrome(node) {
            Some(row) if row.is_invisible() => {
                span.push_unpainted(row.hash);
                span.union = visible_rect;
            }
            Some(row) => {
                let screen = if row.shadow.is_noop() {
                    visible_rect
                } else {
                    let chrome_local = owner_local.union(row.shadow.paint_rect(Rect {
                        min: Vec2::ZERO,
                        size: layout_rect.size,
                    }));
                    chrome.to_screen(chrome_local, parent_clip)
                };
                span.push(screen, row.hash);
            }
            None if clips => {
                // Chromeless clip-only container: union the owner rect into the cull rollup so the
                // encoder emits the PushClip/PopClip pair even when the subtree paints nothing.
                span.union = visible_rect;
            }
            None => {}
        }

        // The owner-local bound a shape is damaged against: its own bound, or the square that
        // bound sweeps under a rotating paint anim; the composer culls by the bound at this
        // frame's angle.
        let spun_if_animated = |bbox: Rect, shape_idx: u32| {
            if tree.paint_animations.rotates(shape_idx) {
                bbox.spun_cover(layout_rect.spin_pivot())
            } else {
                bbox
            }
        };
        let has_shapes = tree.records.shape_span()[node.idx()].len > 0;
        if has_shapes || has_children {
            let mut text_runs = TextRuns::new(layout.text_spans[node.idx()]);
            let shape_hashes = tree.shapes.hashes.as_slice();
            // A shape wider than the clip keeps its hash and clipped screen rect while its panel's
            // own transform moves it, and any shape keeps both while its panel's rounded clip cuts
            // it along another arc, so only its row's hash can tell the row diff that its pixels
            // changed. Chrome paints under the parent's transform and clips, so its row stays out.
            let own_state = tree
                .transform_of(node)
                .map_or_else(ContentHash::default, TranslateScale::paint_hash)
                .xor(own_clip);
            let widget_ids = tree.records.widget_id();
            for item in tree.tree_items(node) {
                let (idx, s) = match item {
                    TreeItem::ShapeRecord(idx, s) => (idx, s),
                    TreeItem::Child(c) => {
                        span.push_unpainted(widget_ids[c.id.idx()].as_hash());
                        continue;
                    }
                };
                // Every direct text shape has one layout-derived entry, handed out by the cursor
                // the encoder walks the column with.
                let shaped = text_runs.shaped(s, layout);
                let mut hash = shape_hashes[idx as usize].xor(own_state);
                // A native stroke's reach: its centerline grown by its width, cap and the AA
                // fringe, or its cap's dot.
                let native_screen = |place: PlacedStroke, cap: LineCap, width: f32| match place {
                    PlacedStroke::Curve(basis) => {
                        let centerline = shape.to_screen(spun_if_animated(basis.bbox(), idx), None);
                        let screen = StrokeReach {
                            width: width * shape_transform.scale(),
                            fringe: AA_HALF_WIDTH / display_scale,
                            cap,
                            joints: StrokeJoints::Unjoined,
                        }
                        .bbox(centerline);
                        clip_screen(screen, shape_clip)
                    }
                    PlacedStroke::Dot(dot) => {
                        shape.to_screen(spun_if_animated(dot.rect, idx), shape_clip)
                    }
                    PlacedStroke::Nothing => Rect::ZERO,
                };
                let screen = match s {
                    ShapeRecord::Text {
                        local_origin,
                        align,
                        ..
                    } => {
                        let shaped =
                            shaped.expect("a text record always draws its run from the cursor");
                        let padding = tree.records.layout()[node.idx()].padding;
                        let anchor = TextAnchor {
                            local_origin: *local_origin,
                            align: *align,
                        };
                        hash = hash.xor(run_state(anchor, padding, shaped));
                        let inked = anchor
                            .bbox_local(layout_rect.size, padding, shaped.extent.size)
                            .inflated_by(shaped.extent.ink);
                        // A turned run's slack turns with it, so it pads the swept square by that
                        // square's slack.
                        let swept = spun_if_animated(inked, idx);
                        inflate_text_damage(
                            shape.to_screen(swept, None),
                            swept.size,
                            display_scale,
                            shape_clip,
                        )
                    }
                    ShapeRecord::Stroke { geometry, stroke } => match geometry {
                        StrokeGeometry::Polyline(PolylineGeometry {
                            points,
                            bbox,
                            placement,
                            ..
                        }) => {
                            // The AA fringe is physical: inflate only after the centerline and
                            // stroke width reach screen space.
                            let fitted = placement.map(*bbox, layout_rect.size).apply_rect(*bbox);
                            let centerline = shape.to_screen(spun_if_animated(fitted, idx), None);
                            let screen = StrokeReach {
                                width: stroke.width * shape_transform.scale(),
                                fringe: AA_HALF_WIDTH / display_scale,
                                cap: stroke.cap,
                                joints: StrokeJoints::polyline(points.len, stroke.join),
                            }
                            .bbox(centerline);
                            clip_screen(screen, shape_clip)
                        }
                        StrokeGeometry::Bezier(geometry) => native_screen(
                            geometry.place(layout_rect.size, stroke.cap, stroke.width),
                            stroke.cap,
                            stroke.width,
                        ),
                        StrokeGeometry::Arc(geometry) => native_screen(
                            geometry.place(layout_rect.size, stroke.cap, stroke.width),
                            stroke.cap,
                            stroke.width,
                        ),
                    },
                    // A triangle's bbox carries its corner radius but not the physical AA fringe,
                    // added here like the stroked kinds above.
                    ShapeRecord::Closed {
                        geometry: ClosedGeometry::Triangle(geometry),
                        ..
                    } => match geometry.place(layout_rect.size) {
                        Some(placed) => clip_screen(
                            shape
                                .to_screen(spun_if_animated(placed.bbox(), idx), None)
                                .inflated(AA_HALF_WIDTH / display_scale),
                            shape_clip,
                        ),
                        None => Rect::ZERO,
                    },
                    // A box's fill resolves its whole bound, its shadow's halo included, in
                    // owner-local space, so one lift finishes it.
                    ShapeRecord::Closed {
                        geometry,
                        paint: ClosedPaint::Fill(paint),
                    } => shape.to_screen(
                        spun_if_animated(paint.bbox_local(*geometry, layout_rect.size), idx),
                        shape_clip,
                    ),
                    // Bounded by the rect the encoder draws.
                    ShapeRecord::Closed {
                        geometry: ClosedGeometry::Box(geometry),
                        paint:
                            ClosedPaint::Image {
                                source, placement, ..
                            },
                    } => shape.to_screen(
                        spun_if_animated(
                            placement
                                .resolve(geometry.place(layout_rect.size).rect, source.intrinsic())
                                .rect,
                            idx,
                        ),
                        shape_clip,
                    ),
                    // The box's rect, a circle's square, grown by a halo's reach and by the
                    // physical antialiasing reach its stages draw, as a triangle's is.
                    ShapeRecord::Closed {
                        geometry: ClosedGeometry::Box(geometry),
                        paint: ClosedPaint::Effect { read, .. },
                    } => clip_screen(
                        shape
                            .to_screen(
                                spun_if_animated(
                                    geometry
                                        .place(layout_rect.size)
                                        .rect
                                        .inflated(read.halo_reach()),
                                    idx,
                                ),
                                None,
                            )
                            .inflated(AA_HALF_WIDTH / display_scale),
                        shape_clip,
                    ),
                    ShapeRecord::Closed {
                        geometry: ClosedGeometry::Box(geometry),
                        paint: ClosedPaint::Icon { handle, fit, .. },
                    } => shape.to_screen(
                        spun_if_animated(
                            fit::place_artwork(
                                *fit,
                                geometry.place(layout_rect.size).rect,
                                handle.view_box(),
                            ),
                            idx,
                        ),
                        shape_clip,
                    ),
                    // The vertex hull, which can exceed the owner rect: the owner rect would make
                    // partial damage too small.
                    ShapeRecord::Mesh {
                        bbox, placement, ..
                    } => shape.to_screen(
                        spun_if_animated(
                            placement.map(*bbox, layout_rect.size).apply_rect(*bbox),
                            idx,
                        ),
                        shape_clip,
                    ),
                };
                span.push(screen, hash);
            }
            debug_assert!(
                text_runs.is_drained(),
                "cascade text count differs from the node's shaped-text span",
            );
        }

        span.union
    }
}
