//! The exhaustive pin: every named field on every shape either moves the
//! hash or is listed as deliberately excluded.

use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::circular_arc::ArcExtent;
use crate::primitives::geometry::cubic_bezier::CubicBezier;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::identity::icon_handle::IconHandle;
use crate::primitives::identity::icon_ref::IconRef;
use crate::primitives::identity::icon_set_id::IconSetId;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::line_style::{Dash, LineCap, LineJoin};
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::shadow::ShadowKind;
use crate::primitives::paint::stroke::Stroke;
use crate::shape::geometry::arc_geometry::ArcGeometry;
use crate::shape::geometry::bezier_geometry::BezierGeometry;
use crate::shape::geometry::stroke_geometry::{PolylineColorSpan, PolylineGeometry};
use crate::shape::geometry::triangle_geometry::TriangleGeometry;
use crate::shape::paint::curve_ramp::CurveRamp;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_material::LoweredMaterial;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::paint::lowered_shadow::LoweredShadow;
use crate::shape::record::*;
use crate::shape::record_store::recorded_gradients::GradientId;
use crate::text::family_keys::FamilyKey;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;

/// Every field of every record moves the hash, or is listed as deliberately excluded and must not.
/// The compiler catches only new fields, not one bound and never hashed. Exclusions: `bbox` is
/// derived, spans are frame-local, a polyline's geometry and `Mesh` fold bulk inputs into
/// `content_hash`.
#[test]
fn every_named_field_either_moves_the_hash_or_is_pinned_as_excluded() {
    #[track_caller]
    fn moves(label: &str, a: &ShapeRecord, b: &ShapeRecord) {
        assert_ne!(
            a.content_hash(),
            b.content_hash(),
            "{label}: the field never reaches the hasher",
        );
    }
    #[track_caller]
    fn excluded(label: &str, a: &ShapeRecord, b: &ShapeRecord) {
        assert_eq!(
            a.content_hash(),
            b.content_hash(),
            "{label}: the field must stay out of the hash",
        );
    }

    let white = RgbaF16::of(RgbaF32::WHITE);
    let red = RgbaF16::of(RgbaF32::srgba(1.0, 0.0, 0.0, 1.0));
    let solid = LoweredBrush::Solid(white);
    let stroke = LoweredBorder::lower(Border::new(RgbaF32::BLACK, 1.0));
    let stroke2 = LoweredBorder::lower(Border::new(RgbaF32::BLACK, 2.0));
    let rect = |r| Some(Rect::new(r, 0.0, 4.0, 4.0));
    let point = |x| Vec2::new(x, 0.0);

    let quad_box = |local_rect, outline, fill, stroke| ShapeRecord::Closed {
        geometry: ClosedGeometry::Box(BoxGeometry {
            local_rect,
            outline,
        }),
        paint: ClosedPaint::Fill {
            paint: LoweredPaint {
                fill,
                border: stroke,
                shadow: LoweredShadow::lower(Shadow::NONE),
            },
            material: None,
        },
    };
    let rounded = BoxOutline::Rect(Corners::all(2.0));
    let base = quad_box(rect(0.0), rounded, solid, stroke);
    moves(
        "Quad/Box.local_rect",
        &base,
        &quad_box(rect(1.0), rounded, solid, stroke),
    );
    moves(
        "Quad/Box.outline corners",
        &base,
        &quad_box(
            rect(0.0),
            BoxOutline::Rect(Corners::all(3.0)),
            solid,
            stroke,
        ),
    );
    // A circle carries no corners, so the outline's kind alone tells it from a sharp rect.
    moves(
        "Quad/Box.outline circle",
        &quad_box(rect(0.0), BoxOutline::Rect(Corners::ZERO), solid, stroke),
        &quad_box(rect(0.0), BoxOutline::Circle, solid, stroke),
    );
    moves(
        "Quad/Box.fill",
        &base,
        &quad_box(rect(0.0), rounded, LoweredBrush::Solid(red), stroke),
    );
    let box_with = |shadow: Shadow, material| ShapeRecord::Closed {
        geometry: ClosedGeometry::Box(BoxGeometry {
            local_rect: rect(0.0),
            outline: rounded,
        }),
        paint: ClosedPaint::Fill {
            paint: LoweredPaint {
                fill: solid,
                border: stroke,
                shadow: LoweredShadow::lower(shadow),
            },
            material,
        },
    };
    let shadow = Shadow {
        color: RgbaF32::BLACK,
        offset: Vec2::new(1.0, 2.0),
        blur: 3.0,
        spread: 1.0,
        kind: ShadowKind::Drop,
    };
    moves("Quad/Box.shadow", &base, &box_with(shadow, None));
    for (label, changed) in [
        (
            "color",
            Shadow {
                color: RgbaF32::WHITE,
                ..shadow
            },
        ),
        (
            "offset",
            Shadow {
                offset: Vec2::new(9.0, 2.0),
                ..shadow
            },
        ),
        (
            "blur",
            Shadow {
                blur: 4.0,
                ..shadow
            },
        ),
        (
            "spread",
            Shadow {
                spread: 2.0,
                ..shadow
            },
        ),
        (
            "inset",
            Shadow {
                kind: ShadowKind::Inset,
                ..shadow
            },
        ),
    ] {
        moves(
            &format!("Quad/Box.shadow.{label}"),
            &box_with(shadow, None),
            &box_with(changed, None),
        );
    }
    moves(
        "Quad/Box.material",
        &base,
        &box_with(Shadow::NONE, Some(LoweredMaterial::fixture(8.0))),
    );
    moves(
        "Quad/Box.border",
        &base,
        &quad_box(rect(0.0), rounded, solid, stroke2),
    );
    // A gradient's content hash rides in its brush; its frame-local id does not move the hash.
    let gradient = |id, hash| LoweredBrush::Gradient {
        id: GradientId(id),
        hash: ContentHash::from_u64(hash),
    };
    let gradient_box = |fill| quad_box(rect(0.0), rounded, fill, stroke);
    moves(
        "Quad/Box.fill gradient hash",
        &gradient_box(gradient(0, 1)),
        &gradient_box(gradient(0, 2)),
    );
    excluded(
        "Quad/Box.fill gradient id",
        &gradient_box(gradient(0, 1)),
        &gradient_box(gradient(5, 1)),
    );

    let triangle = |corners, radius, placement, fill, stroke| ShapeRecord::Closed {
        geometry: ClosedGeometry::Triangle(TriangleGeometry {
            corners,
            radius,
            placement,
        }),
        paint: ClosedPaint::Fill {
            paint: LoweredPaint {
                fill,
                border: stroke,
                shadow: LoweredShadow::default(),
            },
            material: None,
        },
    };
    let corners = [point(0.0), point(1.0), point(2.0)];
    let natural = PointPlacement::NATURAL;
    let base = triangle(corners, 1.0, natural, solid, stroke);
    for (label, moved) in [
        ("a", [point(9.0), point(1.0), point(2.0)]),
        ("b", [point(0.0), point(9.0), point(2.0)]),
        ("c", [point(0.0), point(1.0), point(9.0)]),
    ] {
        moves(
            &format!("Quad/Triangle.corners.{label}"),
            &base,
            &triangle(moved, 1.0, natural, solid, stroke),
        );
    }
    moves(
        "Quad/Triangle.radius",
        &base,
        &triangle(corners, 2.0, natural, solid, stroke),
    );
    for (label, placement) in placements(rect) {
        moves(
            &format!("Quad/Triangle.placement.{label}"),
            &base,
            &triangle(corners, 1.0, placement, solid, stroke),
        );
    }
    moves(
        "Quad/Triangle.fill",
        &base,
        &triangle(corners, 1.0, natural, LoweredBrush::Solid(red), stroke),
    );
    let gradient_triangle = |fill| triangle(corners, 1.0, natural, fill, stroke);
    moves(
        "Quad/Triangle.fill gradient hash",
        &gradient_triangle(gradient(0, 1)),
        &gradient_triangle(gradient(0, 2)),
    );
    excluded(
        "Quad/Triangle.fill gradient id",
        &gradient_triangle(gradient(0, 1)),
        &gradient_triangle(gradient(5, 1)),
    );
    let ShapeRecord::Closed {
        geometry: ClosedGeometry::Triangle(geometry),
        paint: ClosedPaint::Fill { paint, .. },
    } = base
    else {
        unreachable!("`triangle` builds a triangle");
    };
    moves(
        "Quad/Triangle.material",
        &base,
        &ShapeRecord::Closed {
            geometry: ClosedGeometry::Triangle(geometry),
            paint: ClosedPaint::Fill {
                paint,
                material: Some(LoweredMaterial::fixture(8.0)),
            },
        },
    );
    moves(
        "Quad/Triangle.border",
        &base,
        &triangle(corners, 1.0, natural, solid, stroke2),
    );

    // A stroke's paint, apart from a border's: each of its fields moves the hash of every kind of
    // path, a ramp by its content hash and never by its frame-local id.
    let none = CurveRamp::None;
    let interned = |id, hash| CurveRamp::Interned {
        id: GradientId(id),
        hash: ContentHash::from_u64(hash),
    };
    let line = LoweredStroke::lower(Stroke::new(RgbaF32::BLACK, 1.0), none);
    let line_changes = [
        ("width", LoweredStroke { width: 2.0, ..line }),
        (
            "color",
            LoweredStroke {
                color: RgbaF16::of(RgbaF32::srgba(1.0, 0.0, 0.0, 1.0)),
                ..line
            },
        ),
        (
            "cap",
            LoweredStroke {
                cap: LineCap::Round,
                ..line
            },
        ),
        (
            "join",
            LoweredStroke {
                join: LineJoin::Round,
                ..line
            },
        ),
        (
            "ramp present",
            LoweredStroke {
                ramp: interned(0, 1),
                ..line
            },
        ),
        (
            "dash present",
            LoweredStroke {
                dash: Some(Dash::new(6.0, 4.0)),
                ..line
            },
        ),
    ];

    let polyline = PolylineGeometry {
        points: Span::new(0, 2),
        colors: PolylineColorSpan::PerPoint(Span::new(0, 2)),
        bbox: Rect::ZERO,
        placement: PointPlacement::NATURAL,
        content_hash: ContentHash::from_u64(7),
    };
    let stroked_polyline = |geometry, stroke| ShapeRecord::Stroke {
        geometry: StrokeGeometry::Polyline(geometry),
        stroke,
    };
    let base = stroked_polyline(polyline, line);
    // A dash moves the hash by each of its lengths, not by its presence alone.
    let dashed = |on, off| {
        stroked_polyline(
            polyline,
            LoweredStroke {
                dash: Some(Dash::new(on, off)),
                ..line
            },
        )
    };
    moves(
        "Polyline.stroke.dash on",
        &dashed(6.0, 4.0),
        &dashed(7.0, 4.0),
    );
    moves(
        "Polyline.stroke.dash off",
        &dashed(6.0, 4.0),
        &dashed(6.0, 5.0),
    );
    moves(
        "Polyline.content_hash",
        &base,
        &stroked_polyline(
            PolylineGeometry {
                content_hash: ContentHash::from_u64(8),
                ..polyline
            },
            line,
        ),
    );
    for (label, placement) in placements(rect) {
        moves(
            &format!("Polyline.placement.{label}"),
            &base,
            &replaced(base.clone(), placement),
        );
    }
    for (label, stroke) in line_changes {
        moves(
            &format!("Polyline.stroke.{label}"),
            &base,
            &stroked_polyline(polyline, stroke),
        );
    }
    // The spans are frame-local, the colors' kind is folded into `content_hash` at lowering, and
    // `bbox` derives from the points.
    for (label, geometry) in [
        (
            "points span",
            PolylineGeometry {
                points: Span::new(99, 2),
                ..polyline
            },
        ),
        (
            "colors span",
            PolylineGeometry {
                colors: PolylineColorSpan::PerPoint(Span::new(99, 2)),
                ..polyline
            },
        ),
        (
            "colors kind",
            PolylineGeometry {
                colors: PolylineColorSpan::Single,
                ..polyline
            },
        ),
        (
            "bbox",
            PolylineGeometry {
                bbox: Rect::new(5.0, 5.0, 5.0, 5.0),
                ..polyline
            },
        ),
    ] {
        excluded(
            &format!("Polyline.{label}"),
            &base,
            &stroked_polyline(geometry, line),
        );
    }

    let recorded = |hash| RecordedText {
        span: Span::new(0, 1),
        hash: ContentHash::from_u64(hash),
    };
    // A struct update varies one metric without restating the rest.
    let face = ShapingFont {
        font_size: 12.0,
        line_height: 14.0,
        family: FamilyKey::from_raw(0),
        weight: FontWeight::REGULAR,
        slant: FontSlant::Normal,
    };
    let text = |local_origin, t, color, font, wrap, align| ShapeRecord::Text {
        local_origin,
        text: t,
        color,
        font,
        wrap,
        align,
    };
    let base = text(
        None,
        recorded(1),
        white,
        face,
        TextWrap::SingleLine,
        Align::CENTER,
    );
    moves(
        "Text.local_origin",
        &base,
        &text(
            Some(point(1.0)),
            recorded(1),
            white,
            face,
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.text",
        &base,
        &text(
            None,
            recorded(2),
            white,
            face,
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.color",
        &base,
        &text(
            None,
            recorded(1),
            red,
            face,
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.font.font_size",
        &base,
        &text(
            None,
            recorded(1),
            white,
            ShapingFont {
                font_size: 13.0,
                ..face
            },
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.font.line_height",
        &base,
        &text(
            None,
            recorded(1),
            white,
            ShapingFont {
                line_height: 15.0,
                ..face
            },
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.wrap",
        &base,
        &text(
            None,
            recorded(1),
            white,
            face,
            TextWrap::Wrap,
            Align::CENTER,
        ),
    );
    moves(
        "Text.align",
        &base,
        &text(
            None,
            recorded(1),
            white,
            face,
            TextWrap::SingleLine,
            Align::TOP_LEFT,
        ),
    );
    moves(
        "Text.font.family",
        &base,
        &text(
            None,
            recorded(1),
            white,
            ShapingFont {
                family: FamilyKey::from_raw(1),
                ..face
            },
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.font.weight",
        &base,
        &text(
            None,
            recorded(1),
            white,
            ShapingFont {
                weight: FontWeight::BOLD,
                ..face
            },
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );
    moves(
        "Text.font.slant",
        &base,
        &text(
            None,
            recorded(1),
            white,
            ShapingFont {
                slant: FontSlant::Italic,
                ..face
            },
            TextWrap::SingleLine,
            Align::CENTER,
        ),
    );

    let mesh = |local_rect, tint, vertices, idxs, bbox, content_hash| ShapeRecord::Mesh {
        placement: PointPlacement {
            local_rect,
            fit: Fit::Natural,
        },
        tint,
        vertices,
        idxs,
        bbox,
        content_hash: ContentHash::from_u64(content_hash),
    };
    let base = mesh(
        rect(0.0),
        white,
        Span::new(0, 3),
        Span::new(0, 3),
        Rect::ZERO,
        7,
    );
    moves(
        "Mesh.placement.local_rect",
        &base,
        &mesh(
            rect(1.0),
            white,
            Span::new(0, 3),
            Span::new(0, 3),
            Rect::ZERO,
            7,
        ),
    );
    for (label, placement) in placements(rect) {
        moves(
            &format!("Mesh.placement.{label}"),
            &base,
            &replaced(base.clone(), placement),
        );
    }
    moves(
        "Mesh.tint",
        &base,
        &mesh(
            rect(0.0),
            red,
            Span::new(0, 3),
            Span::new(0, 3),
            Rect::ZERO,
            7,
        ),
    );
    moves(
        "Mesh.content_hash",
        &base,
        &mesh(
            rect(0.0),
            white,
            Span::new(0, 3),
            Span::new(0, 3),
            Rect::ZERO,
            8,
        ),
    );
    excluded(
        "Mesh.vertices span",
        &base,
        &mesh(
            rect(0.0),
            white,
            Span::new(99, 3),
            Span::new(0, 3),
            Rect::ZERO,
            7,
        ),
    );
    excluded(
        "Mesh.indices span",
        &base,
        &mesh(
            rect(0.0),
            white,
            Span::new(0, 3),
            Span::new(99, 3),
            Rect::ZERO,
            7,
        ),
    );
    excluded(
        "Mesh.bbox",
        &base,
        &mesh(
            rect(0.0),
            white,
            Span::new(0, 3),
            Span::new(0, 3),
            Rect::new(5.0, 5.0, 5.0, 5.0),
            7,
        ),
    );

    let image = |local_rect, tint, source, placement, min_filter, mag_filter, downsample| {
        ShapeRecord::Closed {
            geometry: ClosedGeometry::Box(BoxGeometry {
                local_rect,
                outline: BoxOutline::Rect(Corners::ZERO),
            }),
            paint: ClosedPaint::Image {
                tint,
                source,
                placement,
                min_filter,
                mag_filter,
                downsample,
            },
        }
    };
    let texture = ImageSource::Texture {
        id: TextureId(1),
        size: glam::UVec2::new(2, 3),
        generation: 0,
    };
    let base = image(
        rect(0.0),
        white,
        texture,
        ImagePlacement::Fit(Fit::Fill),
        ImageFilter::Linear,
        ImageFilter::Linear,
        ImageDownsample::Single,
    );
    moves(
        "ImagePaint.geometry.local_rect",
        &base,
        &image(
            rect(1.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    let ShapeRecord::Closed {
        paint:
            ClosedPaint::Image {
                tint,
                source,
                placement,
                min_filter,
                mag_filter,
                downsample,
                ..
            },
        ..
    } = base
    else {
        unreachable!("`image` builds an image record");
    };
    let shaped = |geometry| ShapeRecord::Closed {
        geometry,
        paint: ClosedPaint::Image {
            tint,
            source,
            placement,
            min_filter,
            mag_filter,
            downsample,
        },
    };
    let triangle = |radius| {
        ClosedGeometry::Triangle(TriangleGeometry {
            corners: [point(0.0), point(1.0), point(2.0)],
            radius,
            placement: PointPlacement::NATURAL,
        })
    };
    moves(
        "ImagePaint.geometry.corners",
        &base,
        &shaped(ClosedGeometry::Box(BoxGeometry {
            local_rect: rect(0.0),
            outline: BoxOutline::Rect(Corners::all(4.0)),
        })),
    );
    moves(
        "ImagePaint.geometry.circle",
        &base,
        &shaped(ClosedGeometry::Box(BoxGeometry {
            local_rect: rect(0.0),
            outline: BoxOutline::Circle,
        })),
    );
    moves("ImagePaint.geometry.kind", &base, &shaped(triangle(1.0)));
    moves(
        "ImagePaint.geometry.triangle",
        &shaped(triangle(1.0)),
        &shaped(triangle(2.0)),
    );
    moves(
        "ImagePaint.tint",
        &base,
        &image(
            rect(0.0),
            red,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    moves(
        "ImagePaint.source",
        &base,
        &image(
            rect(0.0),
            white,
            ImageSource::GpuView {
                id: TextureId(1),
                epoch: 1,
            },
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    moves(
        "ImagePaint.source.generation",
        &base,
        &image(
            rect(0.0),
            white,
            ImageSource::Texture {
                id: TextureId(1),
                size: glam::UVec2::new(2, 3),
                generation: 1,
            },
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    moves(
        "ImagePaint.fit",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Cover),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    moves(
        "ImagePaint.min_filter",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Nearest,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    moves(
        "ImagePaint.mag_filter",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Nearest,
            ImageDownsample::Single,
        ),
    );
    // Both tap modes share the field's bit range in the hash byte; folding them would let one
    // reuse the other's pixels.
    moves(
        "ImagePaint.downsample=Mean",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Mean,
        ),
    );
    moves(
        "ImagePaint.downsample=Peak",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Peak,
        ),
    );
    moves(
        "ImagePaint.downsample Mean vs Peak",
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Mean,
        ),
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Peak,
        ),
    );
    moves(
        "ImagePaint.placement tile",
        &base,
        &image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Tile {
                offset: Vec2::ZERO,
                scale: Vec2::ONE,
            },
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        ),
    );
    let with_source = |source| {
        image(
            rect(0.0),
            white,
            source,
            ImagePlacement::Fit(Fit::Fill),
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        )
    };
    // The view's epoch is the texture's size word, `2 | 3 << 32`, and both generations read 0: only
    // the source's kind keeps them apart.
    moves(
        "ImagePaint.source kind",
        &base,
        &with_source(ImageSource::GpuView {
            id: TextureId(1),
            epoch: 2 | (3 << 32),
        }),
    );
    moves(
        "ImagePaint.source.size",
        &base,
        &with_source(ImageSource::Texture {
            id: TextureId(1),
            size: glam::UVec2::new(3, 2),
            generation: 0,
        }),
    );
    let tile = |offset, scale| {
        image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::Tile { offset, scale },
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        )
    };
    let tiled = tile(Vec2::ZERO, Vec2::ONE);
    moves(
        "ImagePaint.placement tile offset",
        &tiled,
        &tile(Vec2::X, Vec2::ONE),
    );
    moves(
        "ImagePaint.placement tile scale",
        &tiled,
        &tile(Vec2::ZERO, Vec2::splat(2.0)),
    );
    let tile_size = |size| {
        image(
            rect(0.0),
            white,
            texture,
            ImagePlacement::TileSize { size },
            ImageFilter::Linear,
            ImageFilter::Linear,
            ImageDownsample::Single,
        )
    };
    let sized = tile_size(Vec2::ONE);
    moves("ImagePaint.placement tile kind", &tiled, &sized);
    moves(
        "ImagePaint.placement tile size",
        &sized,
        &tile_size(Vec2::new(1.0, 2.0)),
    );

    let icon = |icon, fit, tint, desaturate| ShapeRecord::Closed {
        geometry: ClosedGeometry::Box(BoxGeometry {
            local_rect: rect(0.0),
            outline: BoxOutline::Rect(Corners::ZERO),
        }),
        paint: ClosedPaint::Icon {
            handle: IconHandle::new(icon, Size::new(24.0, 24.0)),
            fit,
            tint,
            desaturate,
        },
    };
    let glyph = IconRef::fixture(0, 0);
    let base = icon(glyph, Fit::Contain, white, false);
    let far_set = IconRef {
        set: IconSetId::fixture(1 << 16),
        ..glyph
    };
    for (label, changed) in [
        (
            "set",
            icon(IconRef::fixture(1, 0), Fit::Contain, white, false),
        ),
        (
            "set past 16 bits",
            icon(far_set, Fit::Contain, white, false),
        ),
        (
            "icon",
            icon(IconRef::fixture(0, 1), Fit::Contain, white, false),
        ),
        ("fit", icon(glyph, Fit::Cover, white, false)),
        ("tint", icon(glyph, Fit::Contain, red, false)),
        ("desaturate", icon(glyph, Fit::Contain, white, true)),
    ] {
        moves(&format!("Icon.{label}"), &base, &changed);
    }

    let curve = |bezier, stroke| ShapeRecord::Stroke {
        geometry: StrokeGeometry::Bezier(BezierGeometry {
            bezier,
            placement: PointPlacement::NATURAL,
        }),
        stroke,
    };
    let cubic = CubicBezier {
        p0: Vec2::ZERO,
        p1: Vec2::ZERO,
        p2: Vec2::ZERO,
        p3: Vec2::ZERO,
    };
    let base = curve(cubic, line);
    for (label, bezier) in [
        (
            "p0",
            CubicBezier {
                p0: point(1.0),
                ..cubic
            },
        ),
        (
            "p1",
            CubicBezier {
                p1: point(1.0),
                ..cubic
            },
        ),
        (
            "p2",
            CubicBezier {
                p2: point(1.0),
                ..cubic
            },
        ),
        (
            "p3",
            CubicBezier {
                p3: point(1.0),
                ..cubic
            },
        ),
    ] {
        moves(
            &format!("Curve.bezier.{label}"),
            &base,
            &curve(bezier, line),
        );
    }
    for (label, stroke) in line_changes {
        moves(
            &format!("Curve.stroke.{label}"),
            &base,
            &curve(cubic, stroke),
        );
    }
    let ramped = LoweredStroke {
        ramp: interned(0, 1),
        ..line
    };
    moves(
        "Curve.stroke.ramp hash",
        &curve(cubic, ramped),
        &curve(
            cubic,
            LoweredStroke {
                ramp: interned(0, 2),
                ..line
            },
        ),
    );
    excluded(
        "Curve.stroke.ramp id (frame-local)",
        &curve(cubic, ramped),
        &curve(
            cubic,
            LoweredStroke {
                ramp: interned(7, 1),
                ..line
            },
        ),
    );
    for (label, placement) in placements(rect) {
        moves(
            &format!("Curve.placement.{label}"),
            &base,
            &replaced(base.clone(), placement),
        );
    }

    let arc = |geometry, stroke| ShapeRecord::Stroke {
        geometry: StrokeGeometry::Arc(geometry),
        stroke,
    };
    let quarter = ArcGeometry {
        local_rect: None,
        start_angle: 0.0,
        extent: ArcExtent::Sweep(1.0),
    };
    let base = arc(quarter, line);
    for (label, changed) in [
        (
            "local_rect",
            ArcGeometry {
                local_rect: rect(0.0),
                ..quarter
            },
        ),
        (
            "start_angle",
            ArcGeometry {
                start_angle: 0.5,
                ..quarter
            },
        ),
        (
            "sweep",
            ArcGeometry {
                extent: ArcExtent::Sweep(2.0),
                ..quarter
            },
        ),
        (
            "extent",
            ArcGeometry {
                extent: ArcExtent::Closed,
                ..quarter
            },
        ),
    ] {
        moves(&format!("Arc.arc.{label}"), &base, &arc(changed, line));
    }
    for (label, stroke) in line_changes {
        moves(&format!("Arc.stroke.{label}"), &base, &arc(quarter, stroke));
    }
    // A curve and an arc of one stroke hash apart by their geometry's kind alone.
    moves("Stroke.geometry kind", &curve(cubic, line), &base);
}

/// A placement that differs from [`PointPlacement::NATURAL`] in each field, as `rect` places one.
fn placements(rect: impl Fn(f32) -> Option<Rect>) -> [(&'static str, PointPlacement); 2] {
    [
        (
            "local_rect",
            PointPlacement {
                local_rect: rect(3.0),
                fit: Fit::Natural,
            },
        ),
        (
            "fit",
            PointPlacement {
                local_rect: None,
                fit: Fit::Contain,
            },
        ),
    ]
}

/// `record`, a polyline, a mesh or a curve, with its placement set to `to`.
fn replaced(mut record: ShapeRecord, to: PointPlacement) -> ShapeRecord {
    match &mut record {
        ShapeRecord::Stroke {
            geometry: StrokeGeometry::Polyline(PolylineGeometry { placement, .. }),
            ..
        }
        | ShapeRecord::Mesh { placement, .. }
        | ShapeRecord::Stroke {
            geometry: StrokeGeometry::Bezier(BezierGeometry { placement, .. }),
            ..
        } => *placement = to,
        other => panic!("{other:?} has no point placement"),
    }
    record
}
