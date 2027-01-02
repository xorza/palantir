use crate::common::span::Span;
use crate::internals::panic_probe;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::circular_arc::ArcExtent;
use crate::primitives::geometry::corners::{self, Corners};
use crate::primitives::geometry::cubic_bezier::CubicBezier;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::mesh::Mesh;
use crate::primitives::geometry::quadratic_bezier::QuadraticBezier;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::shadow::ShadowKind;
use crate::primitives::paint::stroke::Stroke;
use crate::primitives::text::text_input::TextInput;
use crate::shape::Shape;
use crate::shape::geometry::arc_geometry::ArcGeometry;
use crate::shape::geometry::box_geometry::PlacedBox;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::placed_stroke::PlacedStroke;
use crate::shape::geometry::point_placement::PointPlacement;
use crate::shape::geometry::stroke_geometry::StrokeGeometry;
use crate::shape::geometry::triangle_geometry::PlacedTriangle;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::curve_ramp::CurveRamp;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::paint::lowered_stroke::LoweredStroke;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::shape::sealed::DrawWith;
use crate::shape::test_internals;
use crate::text::font_slant::FontSlant;
use crate::text::glyph_font::GlyphFont;
use crate::text::wrap::TextWrap;
use glam::Vec2;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::ptr;

/// The record a shape and its paint lower to, in a store of its own.
fn lower<S: DrawWith<P>, P>(pair: (S, P)) -> Option<ShapeRecord> {
    test_internals::record(&mut RecordStore::default(), pair)
}

/// Corners exactly on one line drop at record, under no winding's bias. A sliver keeps its record,
/// as a fit may widen it, and places nothing as given where its twice-area is at most 1e-4 of its
/// longest edge squared.
#[test]
fn a_triangle_drops_where_it_has_no_area_at_record_or_once_placed() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Drops {
        AtRecord,
        Placed,
        Never,
    }

    #[derive(Clone, Copy, Debug)]
    struct Case {
        label: &'static str,
        a: Vec2,
        b: Vec2,
        c: Vec2,
        radius: f32,
        drops: Drops,
    }

    let cases = [
        Case {
            label: "counter_clockwise",
            a: Vec2::ZERO,
            b: Vec2::new(100.0, 0.0),
            c: Vec2::new(0.0, 100.0),
            radius: 0.0,
            drops: Drops::Never,
        },
        Case {
            label: "clockwise",
            a: Vec2::ZERO,
            b: Vec2::new(0.0, 100.0),
            c: Vec2::new(100.0, 0.0),
            radius: 0.0,
            drops: Drops::Never,
        },
        Case {
            label: "collinear",
            a: Vec2::ZERO,
            b: Vec2::new(40.0, 40.0),
            c: Vec2::new(100.0, 100.0),
            radius: 0.0,
            drops: Drops::AtRecord,
        },
        Case {
            label: "repeated_vertex",
            a: Vec2::new(10.0, 20.0),
            b: Vec2::new(10.0, 20.0),
            c: Vec2::new(100.0, 100.0),
            radius: 0.0,
            drops: Drops::AtRecord,
        },
        Case {
            label: "near_degenerate_unit_scale",
            a: Vec2::ZERO,
            b: Vec2::new(1.0, 0.0),
            c: Vec2::new(1.0, 0.00005),
            radius: 0.0,
            drops: Drops::Placed,
        },
        Case {
            label: "near_degenerate_hundred_scale",
            a: Vec2::ZERO,
            b: Vec2::new(100.0, 0.0),
            c: Vec2::new(100.0, 0.005),
            radius: 0.0,
            drops: Drops::Placed,
        },
        Case {
            label: "above_threshold_unit_scale",
            a: Vec2::ZERO,
            b: Vec2::new(1.0, 0.0),
            c: Vec2::new(1.0, 0.0002),
            radius: 0.0,
            drops: Drops::Never,
        },
        Case {
            label: "above_threshold_hundred_scale",
            a: Vec2::ZERO,
            b: Vec2::new(100.0, 0.0),
            c: Vec2::new(100.0, 0.02),
            radius: 0.0,
            drops: Drops::Never,
        },
        Case {
            label: "collinear_rounded",
            a: Vec2::ZERO,
            b: Vec2::new(40.0, 40.0),
            c: Vec2::new(100.0, 100.0),
            radius: 3.0,
            drops: Drops::AtRecord,
        },
        Case {
            label: "near_degenerate_hundred_scale_rounded",
            a: Vec2::ZERO,
            b: Vec2::new(100.0, 0.0),
            c: Vec2::new(50.0, 0.004),
            radius: 3.0,
            drops: Drops::Placed,
        },
        Case {
            label: "point",
            a: Vec2::new(10.0, 10.0),
            b: Vec2::new(10.0, 10.0),
            c: Vec2::new(10.0, 10.0),
            radius: 0.0,
            drops: Drops::AtRecord,
        },
        Case {
            label: "point_rounded",
            a: Vec2::new(10.0, 10.0),
            b: Vec2::new(10.0, 10.0),
            c: Vec2::new(10.0, 10.0),
            radius: 3.0,
            drops: Drops::AtRecord,
        },
    ];

    for case in cases {
        let shape = Shape::triangle(case.a, case.b, case.c).radius(case.radius);
        let drops = match lower((shape, RgbaF32::WHITE)) {
            None => Drops::AtRecord,
            Some(ShapeRecord::Closed { geometry, .. }) => match geometry.place(Rect::ZERO) {
                None => Drops::Placed,
                Some(_) => Drops::Never,
            },
            other => panic!("{}: a triangle records {other:?}", case.label),
        };
        assert_eq!(drops, case.drops, "case: {}", case.label);
    }
}

/// A triangle takes a gradient and interns it as a rect's does, so the two share one.
#[test]
fn a_triangle_records_its_gradient_as_a_rect_does() {
    let gradient = Gradient::linear(0.5, [RgbaF32::WHITE, RgbaF32::BLACK]);
    let triangle = Shape::triangle(Vec2::ZERO, Vec2::X * 4.0, Vec2::Y * 4.0);
    let _ = DrawWith::prepare(&triangle, gradient.clone());
    let mut store = RecordStore::default();
    let Some(ShapeRecord::Closed {
        geometry: ClosedGeometry::Triangle(_),
        paint:
            ClosedPaint::Fill {
                paint: LoweredPaint { fill, .. },
                ..
            },
    }) = test_internals::record(&mut store, (triangle, gradient.clone()))
    else {
        panic!("a triangle of a gradient records a triangle quad");
    };
    let Some(ShapeRecord::Closed {
        geometry: ClosedGeometry::Box(_),
        paint:
            ClosedPaint::Fill {
                paint: LoweredPaint {
                    fill: rect_fill, ..
                },
                ..
            },
    }) = test_internals::record(&mut store, (Shape::rect(), gradient))
    else {
        panic!("a rect of a gradient records a box");
    };
    let LoweredBrush::Gradient { id, hash } = fill else {
        panic!("a triangle's gradient lowers to a gradient, got {fill:?}");
    };
    let LoweredBrush::Gradient {
        id: rect_id,
        hash: rect_hash,
    } = rect_fill
    else {
        panic!("a rect's gradient lowers to a gradient, got {rect_fill:?}");
    };
    assert_eq!(id, rect_id);
    assert_eq!(hash, rect_hash);
}

/// A triangle casts no shadow, over a material or alone, unlike a rect: the one rule it adds
/// to a box's paint, checked through both paths a fill takes.
#[test]
fn a_triangle_refuses_the_shadow_a_rect_casts() {
    let shadowed = Paint::from(RgbaF32::WHITE).with_shadow(Shadow::drop(
        RgbaF32::BLACK,
        Vec2::new(2.0, 3.0),
        4.0,
    ));
    let triangle = Shape::triangle(Vec2::ZERO, Vec2::X, Vec2::Y);
    let rect = Shape::rect();
    let _ = DrawWith::prepare(&rect, shadowed.clone());
    let _ = DrawWith::prepare(&rect, shadowed.clone().with_material(Material::blur(4.0)));
    let _ = DrawWith::prepare(&triangle, Paint::from(RgbaF32::WHITE));
    panic_probe::assert_panics_with("a triangle casts no shadow", || {
        let _ = DrawWith::prepare(&triangle, shadowed.clone());
    });
    panic_probe::assert_panics_with("a triangle casts no shadow", || {
        let _ = DrawWith::prepare(
            &triangle,
            shadowed.clone().with_material(Material::blur(4.0)),
        );
    });
}

/// A triangle wears a material as a rect does; a capturing one makes the record read a backdrop.
/// A material alone paints, with no fill or border.
#[test]
fn a_triangle_wears_a_material_as_a_rect_does() {
    use crate::primitives::paint::material::Material;
    use crate::primitives::paint::material::material_paint::MaterialPaint;

    let paint = MaterialPaint::from(Material::blur(4.0));
    let triangle = Shape::triangle(Vec2::ZERO, Vec2::X * 4.0, Vec2::Y * 4.0);
    let _ = DrawWith::prepare(&triangle, paint.clone());
    let Some(record) = lower((triangle, paint.clone())) else {
        panic!("a triangle of a material records it");
    };
    let ShapeRecord::Closed {
        geometry: ClosedGeometry::Triangle(_),
        paint: ClosedPaint::Fill {
            material: Some(material),
            ..
        },
    } = record
    else {
        panic!("a triangle's material lowers into its quad, got {record:?}");
    };
    let Some(ShapeRecord::Closed {
        geometry: ClosedGeometry::Box(_),
        paint:
            ClosedPaint::Fill {
                material: Some(rect_material),
                ..
            },
    }) = lower((Shape::rect(), paint))
    else {
        panic!("a rect of a material records it");
    };
    assert_eq!(material, rect_material);
    assert!(record.reads_backdrop());
}

/// Rounding moves each edge in by the radius and dilates back by it, so the edges stay put.
///
/// The 30-40-50 right triangle has perimeter 120, incenter `(30·40, 40·30) / 120 = (10, 10)` and
/// inradius `1200 / 120 = 10`. Radius 5 halves each corner's way to the incenter: `(5, 5)`,
/// `(20, 5)`, `(5, 25)`, whose edges `y = 5`, `x = 5` and `4x + 3y = 95` lie 5 inside the sharp
/// `y = 0`, `x = 0` and `4x + 3y = 120`, so the shape reaches `(25, 30)`. Radius 25 clamps to the
/// inradius: all three sit on the incenter, and the shape is the incircle.
#[test]
fn triangle_rounding_keeps_the_edges() {
    let mut store = RecordStore::default();
    let cases = [
        (0.0, 0.0, Rect::new(0.0, 0.0, 30.0, 40.0)),
        (5.0, 5.0, Rect::new(0.0, 0.0, 25.0, 30.0)),
        (25.0, 10.0, Rect::new(0.0, 0.0, 20.0, 20.0)),
    ];
    for (radius, clamped, expected_bbox) in cases {
        let corners = [Vec2::ZERO, Vec2::new(30.0, 0.0), Vec2::new(0.0, 40.0)];
        let shape = Shape::triangle(corners[0], corners[1], corners[2]).radius(radius);
        let record = test_internals::record(&mut store, (shape, RgbaF32::WHITE));
        let Some(ShapeRecord::Closed {
            geometry: ClosedGeometry::Triangle(geometry),
            paint: ClosedPaint::Fill { .. },
        }) = record
        else {
            panic!("a triangle lowers to a triangle quad, got {record:?}");
        };
        let placed = geometry.place(Size::ZERO);
        assert_eq!(
            placed,
            Some(PlacedTriangle::new(corners, clamped)),
            "radius {radius}"
        );
        assert_eq!(
            placed.map(|placed| (placed.radius(), placed.inradius())),
            Some((clamped, 10.0)),
            "radius {radius}"
        );
        assert_eq!(
            placed.map(|placed| placed.bbox()),
            Some(expected_bbox),
            "radius {radius}"
        );
    }
}

#[test]
fn typed_builders_set_the_fields_they_name() {
    let rect = Rect::new(1.0, 2.0, 30.0, 40.0);
    let rect_shape = Shape::rect().at(rect).corners(6.0);
    assert_eq!(rect_shape.local_rect, Some(rect));
    assert_eq!(rect_shape.corners.to_array(), [6.0; 4]);

    // Every point shape takes its rect and its fit into one placement.
    let placed = PointPlacement {
        local_rect: Some(rect),
        fit: Fit::Contain,
    };
    let mesh = Mesh::new();
    let mesh_shape = Shape::mesh(&mesh).at(rect).fit(Fit::Contain);
    assert!(ptr::eq(mesh_shape.mesh, &raw const mesh));
    assert_eq!(mesh_shape.placement, placed);
    let triangle = Shape::triangle(Vec2::ZERO, Vec2::X, Vec2::Y);
    assert_eq!(
        triangle.geometry.placement,
        PointPlacement::NATURAL,
        "natural by default"
    );
    assert_eq!(
        triangle.at(rect).fit(Fit::Contain).geometry.placement,
        placed
    );
    let points = [Vec2::ZERO, Vec2::X];
    assert_eq!(
        Shape::polyline(&points)
            .at(rect)
            .fit(Fit::Contain)
            .placement,
        placed
    );

    // A rect of no size only anchors a natural point shape: the corners move by (10, 10).
    let anchored = Shape::triangle(Vec2::ZERO, Vec2::X * 4.0, Vec2::Y * 4.0)
        .at(Rect::new(10.0, 10.0, 0.0, 0.0));
    let Some(ShapeRecord::Closed {
        geometry: ClosedGeometry::Triangle(geometry),
        paint: ClosedPaint::Fill { .. },
    }) = lower((anchored, RgbaF32::WHITE))
    else {
        panic!("a triangle in a rect of no size keeps its record");
    };
    assert_eq!(
        geometry.place(Size::ZERO).map(|placed| placed.corners()),
        Some([
            Vec2::new(10.0, 10.0),
            Vec2::new(14.0, 10.0),
            Vec2::new(10.0, 14.0)
        ])
    );

    // A sweep within one full circle stays as authored, its ends included; past one, it clamps
    // to `±2π` with its sign.
    for (sweep, want) in [
        (FRAC_PI_2, FRAC_PI_2),
        (-PI, -PI),
        (TAU, TAU),
        (-TAU, -TAU),
        (3.0 * PI, TAU),
        (-5.0 * PI, -TAU),
        (f32::MAX, TAU),
    ] {
        let arc = Shape::arc(0.25, sweep);
        assert_eq!(arc.geometry.start_angle, 0.25, "sweep {sweep}");
        assert_eq!(arc.geometry.extent, ArcExtent::Sweep(want), "sweep {sweep}");
    }
}

#[test]
fn a_text_too_small_to_draw_records_nothing() {
    use crate::primitives::math::domain::EPS;

    let mut store = RecordStore::default();
    let cases = [
        ("valid", 16.0, 19.2, false),
        ("zero font", 0.0, 19.2, true),
        ("sub-epsilon font", EPS * 0.5, 19.2, true),
        ("epsilon font", EPS, 19.2, true),
        ("zero line height", 16.0, 0.0, true),
        ("sub-epsilon line height", 16.0, EPS * 0.5, true),
        ("epsilon line height", 16.0, EPS, true),
    ];

    // `local_origin` is the one Text scalar `GlyphFont::metrics_valid` doesn't cover; `at_origin`
    // refuses a non-finite one.
    for (label, local_origin) in [
        ("no origin", None),
        ("finite origin", Some(Vec2::new(1.0, 2.0))),
    ] {
        let shape = Shape::text(
            "visible",
            GlyphFont {
                line_height: 19.2,
                ..GlyphFont::new(16.0)
            },
        );
        let shape = match local_origin {
            Some(origin) => shape.at_origin(origin),
            None => shape,
        };
        assert!(
            test_internals::record(&mut store, (shape, RgbaF32::WHITE)).is_some(),
            "{label}: a visible run does not stop painting over its origin",
        );
    }

    let mut run = |text: &str, color| {
        let shape = Shape::text(text, GlyphFont::new(16.0));
        test_internals::record(&mut store, (shape, color))
    };
    assert!(
        run("hidden", RgbaF32::TRANSPARENT).is_some(),
        "a transparent run still sizes its node"
    );
    assert!(
        run("", RgbaF32::WHITE).is_none(),
        "an empty run shapes nothing"
    );

    for (label, font_size, line_height, expected_noop) in cases {
        let shape = Shape::text(
            "visible",
            GlyphFont {
                line_height,
                slant: FontSlant::Italic,
                ..GlyphFont::new(font_size)
            },
        )
        .wrap(TextWrap::SingleLine)
        .align(Align::TOP_LEFT);
        assert_eq!(
            test_internals::record(&mut store, (shape.clone(), RgbaF32::WHITE)).is_none(),
            expected_noop,
            "{label}"
        );
        assert_eq!(
            shape.font.slant,
            FontSlant::Italic,
            "{label}: every face axis the builder sets must reach the shape",
        );
    }
}

/// Borrowed, owned and interned text record the one run; the first two are copied into the
/// pass's arena, a handle passes through.
#[test]
fn text_records_each_input_form_as_one_run() {
    let mut store = RecordStore::default();
    let interned = store.text.intern("run");
    let font = GlyphFont::new(16.0);
    let mut recorded = |text: TextInput<'_>| match test_internals::record(
        &mut store,
        (Shape::text(text, font), RgbaF32::WHITE),
    ) {
        Some(ShapeRecord::Text { text, .. }) => text,
        other => panic!("a text run records as text: {other:?}"),
    };
    let borrowed = recorded(TextInput::from("run"));
    let owned = recorded(TextInput::from(String::from("run")));
    let handle = recorded(TextInput::from(interned));
    // "run" interned once up front at 0..3, then copied by the borrowed record to 3..6 and by the
    // owned one to 6..9; the handle's record reads the bytes it names.
    assert_eq!(handle.span, Span::new(0, 3));
    assert_eq!(handle.span, interned.span);
    assert_eq!(borrowed.span, Span::new(3, 3));
    assert_eq!(owned.span, Span::new(6, 3));
    for text in [borrowed, owned, handle] {
        assert_eq!(store.text.interned().resolve(text.span), "run");
        assert_eq!(text.hash, handle.hash);
    }
}

/// A curve paints nothing when its stroke does or its color ramp is transparent everywhere.
#[test]
fn curve_noop_follows_the_stroke_and_the_ramp() {
    let visible = ColorRamp::from([RgbaF32::TRANSPARENT, RgbaF32::WHITE]);
    let transparent = ColorRamp::from([RgbaF32::TRANSPARENT, RgbaF32::TRANSPARENT]);
    let cases = [
        ("transparent_stroke", RgbaF32::TRANSPARENT, 1.0, None, true),
        ("visible_stroke", RgbaF32::WHITE, 1.0, None, false),
        ("zero_width", RgbaF32::WHITE, 0.0, None, true),
        ("visible_ramp", RgbaF32::WHITE, 1.0, Some(visible), false),
        (
            "transparent_ramp",
            RgbaF32::WHITE,
            1.0,
            Some(transparent),
            true,
        ),
        (
            "transparent_stroke_visible_ramp",
            RgbaF32::TRANSPARENT,
            1.0,
            Some(visible),
            true,
        ),
    ];
    for (label, color, width, ramp, expected_noop) in cases {
        let mut stroke = Stroke::new(color, width);
        if let Some(ramp) = ramp {
            stroke = stroke.with_ramp(ramp);
        }
        assert_eq!(
            lower((Shape::line(Vec2::ZERO, Vec2::X), stroke)).is_none(),
            expected_noop,
            "case: {label}"
        );
    }
}

/// Every curve lowers to a cubic with its tight centerline bbox. A line from (0, 0) to (9, 3) puts
/// its inner points on the thirds, (3, 1) and (6, 2), and is bounded by its ends. The quadratic
/// (0, 0), (6, 6), (12, 0) promotes to inner points `2/3` of the way to its control, (4, 4) and
/// (8, 4), and peaks at `t = ½`, `0.25·0 + 0.5·6 + 0.25·0 = 3`. A cubic passes through as authored;
/// the arch (0, 0), (3, 4), (6, 4), (9, 0) has `y(t) = 12·t(1 − t)`, peaking at 3.
#[test]
fn curves_lower_to_a_cubic_and_its_tight_bbox() {
    let stroke = Stroke::new(RgbaF32::WHITE, 1.0);
    let arch = CubicBezier {
        p0: Vec2::ZERO,
        p1: Vec2::new(3.0, 4.0),
        p2: Vec2::new(6.0, 4.0),
        p3: Vec2::new(9.0, 0.0),
    };
    let cases = [
        (
            "line",
            Shape::line(Vec2::ZERO, Vec2::new(9.0, 3.0)),
            CubicBezier {
                p0: Vec2::ZERO,
                p1: Vec2::new(3.0, 1.0),
                p2: Vec2::new(6.0, 2.0),
                p3: Vec2::new(9.0, 3.0),
            },
            Rect::new(0.0, 0.0, 9.0, 3.0),
        ),
        (
            "quadratic",
            Shape::quadratic_bezier(QuadraticBezier {
                p0: Vec2::ZERO,
                p1: Vec2::new(6.0, 6.0),
                p2: Vec2::new(12.0, 0.0),
            }),
            CubicBezier {
                p0: Vec2::ZERO,
                p1: Vec2::new(4.0, 4.0),
                p2: Vec2::new(8.0, 4.0),
                p3: Vec2::new(12.0, 0.0),
            },
            Rect::new(0.0, 0.0, 12.0, 3.0),
        ),
        (
            "cubic",
            Shape::cubic_bezier(arch),
            arch,
            Rect::new(0.0, 0.0, 9.0, 3.0),
        ),
    ];
    for (label, shape, want_bezier, want_bbox) in cases {
        let Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Bezier(geometry),
            stroke:
                LoweredStroke {
                    ramp: CurveRamp::None,
                    ..
                },
        }) = lower((shape, stroke))
        else {
            panic!("{label}: a curve without a ramp lowers to a ramp-less curve record");
        };
        assert_eq!(geometry.bezier, want_bezier, "{label}");
        let PlacedStroke::Curve(basis) = geometry.place(Size::ZERO, LineCap::Butt, 1.0) else {
            panic!("{label}: a curve with length places as a curve");
        };
        assert_eq!(basis.bbox(), want_bbox, "{label}");
    }
}

/// An arc and a circle keep their rect, angles and stroke for the owner to resolve: a circle runs
/// the full turn from 0. No sweep under a butt cap paints nothing; under a round cap it keeps its
/// record, whose cap paints as a dot ([`ArcGeometry::place`]).
#[test]
fn arcs_and_circles_lower_to_an_arc_record() {
    let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
    let stroke = Stroke::new(RgbaF32::WHITE, 2.0).with_cap(LineCap::Round);
    let record = |pair| match pair {
        Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Arc(geometry),
            stroke,
        }) => (stroke.cap, geometry, stroke.width),
        other => panic!("an arc lowers to an arc record, got {other:?}"),
    };
    assert_eq!(
        record(lower((Shape::arc(0.5, PI).at(rect), stroke))),
        (
            LineCap::Round,
            ArcGeometry {
                local_rect: Some(rect),
                start_angle: 0.5,
                extent: ArcExtent::Sweep(PI),
            },
            2.0,
        ),
    );
    assert_eq!(
        record(lower((Shape::circle(), stroke))),
        (
            LineCap::Round,
            ArcGeometry {
                local_rect: None,
                start_angle: 0.0,
                extent: ArcExtent::Closed,
            },
            2.0,
        ),
    );
    assert!(
        lower((Shape::arc(0.0, 0.0), stroke.with_cap(LineCap::Butt))).is_none(),
        "a butt cap has no extent"
    );
    assert!(lower((Shape::arc(0.0, 0.0), stroke)).is_some());
}

/// A curve of no length keeps its record, and its cap paints alone where it is placed, as SVG
/// paints a zero-length subpath: a round cap a disc and a square cap a square, the stroke width
/// across and centered on the point. A butt cap has no extent, so the curve drops here. Width 4
/// at (3, 4) covers (1, 2) to (5, 6).
#[test]
fn a_curve_of_no_length_paints_its_cap_alone() {
    let wide = Stroke::new(RgbaF32::WHITE, 4.0);
    let at = Vec2::new(3.0, 4.0);
    let dot = Shape::cubic_bezier(CubicBezier {
        p0: at,
        p1: at,
        p2: at,
        p3: at,
    });
    let cases = [
        (
            "round line",
            Shape::line(at, at),
            LineCap::Round,
            corners::saturating([2.0; 4]),
        ),
        (
            "square line",
            Shape::line(at, at),
            LineCap::Square,
            Corners::ZERO,
        ),
        (
            "round cubic",
            dot,
            LineCap::Round,
            corners::saturating([2.0; 4]),
        ),
    ];
    for (label, shape, cap, want_corners) in cases {
        let Some(ShapeRecord::Stroke {
            geometry: StrokeGeometry::Bezier(geometry),
            ..
        }) = lower((shape, wide.with_cap(cap)))
        else {
            panic!("{label}: a capped curve of no length keeps its record");
        };
        assert_eq!(
            geometry.place(Size::ZERO, cap, 4.0),
            PlacedStroke::Dot(PlacedBox {
                rect: Rect::new(1.0, 2.0, 4.0, 4.0),
                corners: want_corners,
            }),
            "{label}"
        );
    }
    assert!(
        lower((Shape::line(at, at), wide)).is_none(),
        "a butt cap has no extent"
    );
    assert!(lower((dot, wide)).is_none(), "nor on a cubic");
    let points = [at; 2];
    assert!(
        lower((Shape::polyline(&points), wide)).is_none(),
        "nor on a polyline"
    );
    assert!(lower((Shape::polyline(&points), wide.with_cap(LineCap::Round))).is_some());
    let near = Shape::line(at, at + Vec2::new(3e-5, 0.0));
    assert!(
        lower((near, wide)).is_some(),
        "a fit may give a short line its length"
    );
}

/// A rect shape's paint bbox takes in its drop shadow's halo and stays its rect under an inset
/// one or none: a blur of 4 reaches `4 · 4 = 16` px past its source, moved
/// 2 px down, so over a 100 × 60 owner the bbox runs from (−16, −14) to (116, 78).
#[test]
fn a_rect_shapes_bbox_takes_in_its_drop_shadow() {
    let owner = Size::new(100.0, 60.0);
    let bbox = |shadow: Shadow| {
        let paint = Paint::from(RgbaF32::WHITE).with_shadow(shadow);
        let Some(ShapeRecord::Closed {
            geometry,
            paint: ClosedPaint::Fill { paint, .. },
        }) = lower((Shape::rect(), paint))
        else {
            panic!("a rect lowers to a fill");
        };
        paint.bbox_local(geometry, owner)
    };
    let drop = Shadow::drop(RgbaF32::BLACK, Vec2::new(0.0, 2.0), 4.0);
    assert_eq!(bbox(drop), Rect::new(-16.0, -14.0, 132.0, 92.0));
    assert_eq!(
        bbox(Shadow::inset(RgbaF32::BLACK, Vec2::new(0.0, 2.0), 4.0)),
        Rect::new(0.0, 0.0, 100.0, 60.0)
    );
    assert_eq!(bbox(Shadow::NONE), Rect::new(0.0, 0.0, 100.0, 60.0));
}

/// A rect of no size casts the shadow its spread grows: 10 to 10 by 0 to 20 grown by 4 is
/// (6, 6, 8, 28). Without a spread, turned inward, of no color or of a size below none, it paints
/// nothing.
#[test]
fn a_rect_of_no_size_casts_its_spread() {
    let shadow = Shadow {
        spread: 4.0,
        ..Shadow::drop(RgbaF32::BLACK, Vec2::ZERO, 0.0)
    };
    let cast = |rect: Rect, shadow: Shadow| {
        let paint = Paint::from(RgbaF32::WHITE).with_shadow(shadow);
        lower((Shape::rect().at(rect), paint))
    };
    let line = Rect::new(10.0, 10.0, 0.0, 20.0);
    let Some(ShapeRecord::Closed {
        geometry,
        paint: ClosedPaint::Fill { paint, .. },
    }) = cast(line, shadow)
    else {
        panic!("a spread shadow records its box");
    };
    assert_eq!(
        paint.bbox_local(geometry, Size::new(100.0, 100.0)),
        Rect::new(6.0, 6.0, 8.0, 28.0)
    );
    let inset = Shadow {
        kind: ShadowKind::Inset,
        ..shadow
    };
    let clear = Shadow {
        color: RgbaF32::TRANSPARENT,
        ..shadow
    };
    let blurred = Shadow::drop(RgbaF32::BLACK, Vec2::ZERO, 4.0);
    for none in [blurred, inset, clear, Shadow::NONE] {
        assert!(cast(line, none).is_none(), "{none:?}");
    }
    assert!(cast(Rect::new(10.0, 10.0, -2.0, 20.0), shadow).is_none());
}

/// A border, a shadow or a material paints a box as that part alone, recording what that part's
/// paint records. An inset shadow is a drop shadow's values turned inward.
#[test]
fn a_box_takes_each_paint_part_alone() {
    use crate::primitives::paint::border::Border;
    use crate::primitives::paint::material::Material;

    let border = Border::new(RgbaF32::BLACK, 2.0);
    let shadow = Shadow::drop(RgbaF32::BLACK, Vec2::new(0.0, 2.0), 4.0);
    let material = Material::blur(4.0);
    assert_eq!(Paint::from(border), Paint::NONE.with_border(border));
    assert_eq!(Paint::from(shadow), Paint::NONE.with_shadow(shadow));
    assert_eq!(
        DrawWith::prepare(&Shape::rect(), border),
        Paint::NONE.with_border(border)
    );
    assert_eq!(
        DrawWith::prepare(&Shape::rect(), shadow),
        Paint::NONE.with_shadow(shadow)
    );
    assert_eq!(
        DrawWith::prepare(&Shape::circle(), material.clone()),
        Paint::NONE.with_material(material)
    );
    assert!(lower((Shape::rect(), border)).is_some(), "a border paints");

    let inset = Shadow::inset(RgbaF32::BLACK, Vec2::new(0.0, 2.0), 4.0);
    assert_eq!(
        inset,
        Shadow {
            kind: ShadowKind::Inset,
            ..shadow
        }
    );
    assert_eq!(shadow.kind, ShadowKind::Drop, "a drop shadow casts outward");
}
