//! [`Harness::drawn`]: each kind of draw as it reads, and which of a frame's draws it lists.

use std::f32::consts::PI;
use std::time::Duration;

use glam::{UVec2, Vec2};
use palantir_core::internals::Ui;
use palantir_core::suite_internals::ONE_COLOR;
use palantir_core::{
    Border, Chrome, ClipMode, Configure, Corners, CubicBezier, EffectName, EffectPaint,
    EffectSource, Fit, FontSlant, GlyphFont, Gradient, IconPaint, IconTable, Image, ImagePaint,
    Key, Layer, LineCap, Material, Mesh, Paint, PaintAnimation, Recording, Rect, RgbaF32, Shadow,
    Shape, Sizing, Stroke, SystemScale, TextShaper, TranslateScale, Visibility, WidgetId,
};
use palantir_host::{Harness, HarnessDepth};
use palantir_render::internals::headless_test_gpu;
use palantir_render::{Drawn, DrawnFill, DrawnPaint, DrawnPath};
use palantir_widgets::{Block, Canvas, Checkbox, Panel, Text};

const SURFACE: UVec2 = UVec2::new(400, 300);
/// Each channel a half float holds.
const INK: RgbaF32 = RgbaF32::new(0.5, 0.25, 1.0, 0.5);

fn probe() -> WidgetId {
    WidgetId::from_hash("probe")
}

fn harness() -> Harness {
    Harness::builder(SURFACE).shaper(TextShaper::mono()).build()
}

const GLOW: EffectName<()> = EffectName::named("glow").expect("the name fits");

/// [`harness`] with [`GLOW`] loaded.
fn with_effect() -> Harness {
    let wgsl =
        "fn effect(input: EffectInput) -> EffectOutput { return effect_over(vec4<f32>(1.0)); }";
    let h = harness();
    h.assets()
        .load_effect(GLOW, EffectSource::new(wgsl))
        .unwrap();
    h
}

/// What the probe drew by `paint`. It stands at (30, 40) and moves its content by (-20, -20) at
/// twice the size, so a point `p` of it lies at `2p + (10, 20)`.
fn zoomed(h: &mut Harness, paint: impl Fn(&mut Ui)) -> Vec<Drawn> {
    h.frame(|ui| {
        Canvas::new()
            .auto_id()
            .size(Sizing::FILL)
            .show(ui, |canvas| {
                canvas.at((30.0, 40.0), |ui| {
                    Panel::zstack()
                        .id(probe())
                        .size((100.0, 50.0))
                        .transform(TranslateScale::new(Vec2::splat(-20.0), 2.0))
                        .show(ui, |ui| paint(ui))
                });
            });
    });
    h.drawn(probe())
}

/// The one draw of the probe itself, which lies at `rect`.
fn only(drawn: &[Drawn], rect: Rect) -> &DrawnPaint {
    let [only] = drawn else {
        panic!("one draw: {drawn:?}");
    };
    assert_eq!(only.by, probe());
    assert_eq!(only.rect, rect);
    &only.paint
}

/// A box of a child, chrome and all: 20 × 10 at the origin comes out 40 × 20 at (10, 20), its
/// corners of 3 as 6 and its border of 1 as 2. The child drew it, not the widget asked for.
#[test]
fn a_childs_box_reads_in_window_points() {
    let child = WidgetId::from_hash("child");
    let chrome = Chrome {
        corners: Corners::all(3.0),
        paint: Paint::from(INK).with_border(Border::new(RgbaF32::WHITE, 1.0)),
    };
    let drawn = zoomed(&mut harness(), |ui| {
        Block::new()
            .id(child)
            .size((20.0, 10.0))
            .chrome(chrome.clone())
            .show(ui);
    });
    let [drawn] = drawn.as_slice() else {
        panic!("one draw: {drawn:?}");
    };
    assert_eq!(drawn.by, child);
    assert_eq!(drawn.rect, Rect::new(10.0, 20.0, 40.0, 20.0));
    let DrawnPaint::Box {
        corners,
        fill,
        border,
        has_material,
        ..
    } = drawn.paint
    else {
        panic!("a box: {drawn:?}");
    };
    assert_eq!(corners, Corners::all(6.0));
    assert_eq!(fill, DrawnFill::Solid(INK));
    assert_eq!(border, Border::new(RgbaF32::WHITE, 2.0));
    assert!(!has_material);
}

/// A gradient reads as one, a material as a box that shows one over its fill, and a triangle by the
/// box of its corners: (5, 5), (25, 5), (5, 15) give 20 × 10 at (5, 5).
#[test]
fn fills_read_by_their_kind() {
    let at = Rect::new(5.0, 5.0, 20.0, 10.0);
    let placed = Rect::new(20.0, 30.0, 40.0, 20.0);
    let mut h = harness();

    let gradient = Gradient::linear(0.0, [RgbaF32::BLACK, RgbaF32::WHITE]);
    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::rect().at(at), gradient.clone());
    });
    let DrawnPaint::Box {
        fill, has_material, ..
    } = only(&drawn, placed)
    else {
        panic!("a box: {drawn:?}");
    };
    assert_eq!((*fill, *has_material), (DrawnFill::Gradient, false));

    let drawn = zoomed(&mut h, |ui| {
        let paint = Paint::from(INK).with_material(Material::blur(4.0));
        ui.add_shape(Shape::rect().at(at), paint);
    });
    let DrawnPaint::Box {
        fill, has_material, ..
    } = only(&drawn, placed)
    else {
        panic!("a box: {drawn:?}");
    };
    assert_eq!((*fill, *has_material), (DrawnFill::Solid(INK), true));

    let drawn = zoomed(&mut h, |ui| {
        let corners = [(5.0, 5.0), (25.0, 5.0), (5.0, 15.0)].map(Vec2::from);
        let paint = Paint::from(INK).with_border(Border::new(RgbaF32::WHITE, 1.0));
        ui.add_shape(Shape::triangle(corners[0], corners[1], corners[2]), paint);
    });
    let DrawnPaint::Triangle {
        fill,
        border,
        has_material,
        ..
    } = only(&drawn, placed)
    else {
        panic!("a triangle: {drawn:?}");
    };
    assert_eq!((*fill, *has_material), (DrawnFill::Solid(INK), false));
    assert_eq!(*border, Border::new(RgbaF32::WHITE, 2.0));
}

/// Text reads as it was given, though mono shapes none: "save" of size 10 is 4 × 5 wide, so 40 in
/// the window, its line of 12 is 24, and its font twice as large.
#[test]
fn text_reads_under_mono() {
    let font = GlyphFont::new(10.0).with_line_height(12.0);
    let drawn = zoomed(&mut harness(), |ui| {
        ui.add_shape(Shape::text("save", font), INK);
    });
    let DrawnPaint::Text {
        text, font, color, ..
    } = only(&drawn, Rect::new(10.0, 20.0, 40.0, 24.0))
    else {
        panic!("text: {drawn:?}");
    };
    assert_eq!(text, "save");
    assert_eq!(*font, GlyphFont::new(20.0).with_line_height(24.0));
    assert_eq!(*color, INK);
}

/// Each stroke by its path, its box that of the path alone, and its width of 2 as 4. An arc of half
/// a turn from 0 runs through the lower half of its circle.
#[test]
fn strokes_read_by_their_path() {
    let stroke = Stroke::new(INK, 2.0).with_cap(LineCap::Round);
    let mut h = harness();
    let path_of = |drawn: &[Drawn], rect| {
        let DrawnPaint::Stroke {
            path,
            width,
            cap,
            color,
            ..
        } = only(drawn, rect)
        else {
            panic!("a stroke: {drawn:?}");
        };
        assert_eq!((*width, *cap, *color), (4.0, LineCap::Round, INK));
        path.clone()
    };

    let curve = CubicBezier {
        p0: Vec2::new(5.0, 5.0),
        p1: Vec2::new(10.0, 5.0),
        p2: Vec2::new(20.0, 15.0),
        p3: Vec2::new(25.0, 15.0),
    };
    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::cubic_bezier(curve), stroke);
    });
    let moved = CubicBezier {
        p0: Vec2::new(20.0, 30.0),
        p1: Vec2::new(30.0, 30.0),
        p2: Vec2::new(50.0, 50.0),
        p3: Vec2::new(60.0, 50.0),
    };
    assert_eq!(
        path_of(&drawn, Rect::new(20.0, 30.0, 40.0, 20.0)),
        DrawnPath::Cubic(moved)
    );

    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(
            Shape::arc(0.0, PI).at(Rect::new(10.0, 10.0, 20.0, 20.0)),
            stroke,
        );
    });
    let DrawnPath::Arc {
        center,
        radius,
        start,
        sweep,
    } = path_of(&drawn, drawn[0].rect)
    else {
        panic!("an arc: {drawn:?}");
    };
    assert_eq!((center, radius), (Vec2::new(50.0, 60.0), 20.0));
    assert_eq!((start, sweep), (0.0, PI));
    let (rect, half) = (drawn[0].rect, Rect::new(30.0, 60.0, 40.0, 20.0));
    // The box's ends come of a sine and a cosine at half a turn.
    assert!((rect.min - half.min).abs().max_element() < 1e-4, "{rect:?}");
    assert!(
        (rect.max() - half.max()).abs().max_element() < 1e-4,
        "{rect:?}"
    );

    let drawn = zoomed(&mut h, |ui| {
        let points = [(5.0, 5.0), (25.0, 5.0), (25.0, 15.0)].map(Vec2::from);
        ui.add_shape(Shape::polyline(&points), stroke);
    });
    assert_eq!(
        path_of(&drawn, Rect::new(20.0, 30.0, 40.0, 20.0)),
        DrawnPath::Points(
            [(20.0, 30.0), (60.0, 30.0), (60.0, 50.0)]
                .map(Vec2::from)
                .to_vec()
        )
    );

    // Two corners of a 10 × 10 box, fitted to the widget's 100 × 50.
    let drawn = zoomed(&mut h, |ui| {
        let corners = [Vec2::ZERO, Vec2::splat(10.0)];
        ui.add_shape(Shape::polyline(&corners).fit(Fit::Fill), stroke);
    });
    assert_eq!(
        path_of(&drawn, Rect::new(10.0, 20.0, 200.0, 100.0)),
        DrawnPath::Points([(10.0, 20.0), (210.0, 120.0)].map(Vec2::from).to_vec())
    );
}

/// A shadow lies at the box that casts it, its lengths scaled with it.
#[test]
fn a_shadow_reads_at_the_box_that_casts_it() {
    for shadow in [
        Shadow::drop(INK, Vec2::new(1.0, 2.0), 4.0).with_spread(0.5),
        Shadow::inset(INK, Vec2::new(1.0, 2.0), 4.0).with_spread(0.5),
    ] {
        let drawn = zoomed(&mut harness(), |ui| {
            ui.add_shape(Shape::rect().at(Rect::new(5.0, 5.0, 20.0, 10.0)), shadow);
        });
        let DrawnPaint::Shadow { shadow: read, .. } =
            only(&drawn, Rect::new(20.0, 30.0, 40.0, 20.0))
        else {
            panic!("a shadow: {drawn:?}");
        };
        let twice = Shadow {
            offset: Vec2::new(2.0, 4.0),
            blur: 8.0,
            spread: 1.0,
            ..shadow
        };
        assert_eq!(*read, twice);
    }
}

/// An image and an icon fill the 20 × 10 they are given by their tint, a mesh lies at its vertices'
/// box, and an effect at its shape.
#[test]
fn images_icons_meshes_and_effects_read() {
    let at = Rect::new(5.0, 5.0, 20.0, 10.0);
    let placed = Rect::new(20.0, 30.0, 40.0, 20.0);
    let mut h = with_effect();
    let image = Image::from_srgba8(UVec2::new(2, 1), vec![255; 8]).unwrap();
    let image = h.assets().load_image(&image).unwrap();
    let icons = h
        .assets()
        .load_icons(IconTable::from_svgs([("mark", ONE_COLOR)]).unwrap());
    let mark = icons.by_name("mark").unwrap();

    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(
            Shape::rect().at(at),
            ImagePaint::new(image.clone()).tint(INK),
        );
    });
    let DrawnPaint::Image { tint, .. } = only(&drawn, placed) else {
        panic!("an image: {drawn:?}");
    };
    assert_eq!(*tint, INK);

    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::rect().at(at), IconPaint::new(mark).tint(INK));
    });
    let DrawnPaint::Icon { tint, .. } = only(&drawn, placed) else {
        panic!("an icon: {drawn:?}");
    };
    assert_eq!(*tint, INK);

    // Twice as wide as tall, in 20 × 20: 20 × 10 at its middle.
    let square = Rect::new(5.0, 0.0, 20.0, 20.0);
    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::rect().at(square), IconPaint::new(mark));
    });
    only(&drawn, placed);
    let drawn = zoomed(&mut h, |ui| {
        let paint = ImagePaint::new(image.clone()).fit(Fit::Contain);
        ui.add_shape(Shape::rect().at(square), paint);
    });
    only(&drawn, placed);

    let mut mesh = Mesh::with_capacity(3, 3);
    let [a, b, c] = [(5.0, 5.0), (25.0, 5.0), (5.0, 15.0)]
        .map(|at| mesh.add_vertex(Vec2::from(at), RgbaF32::WHITE));
    mesh.add_triangle(a, b, c);
    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE);
    });
    assert!(matches!(only(&drawn, placed), DrawnPaint::Mesh { .. }));

    let drawn = zoomed(&mut h, |ui| {
        ui.add_shape(Shape::rect().at(at), EffectPaint::new(GLOW, ()));
    });
    let DrawnPaint::Effect { time_s, .. } = only(&drawn, placed) else {
        panic!("an effect: {drawn:?}");
    };
    assert_eq!(*time_s, 0.0);
}

/// Of four blocks in a clip of 50 × 50, the one inside and the one it cuts are listed, each at its
/// whole rect, and the one past it is not; the last, past it too, casts a shadow that reaches in by
/// its blur, so the shadow is listed and its box is not. A widget lists its own alone, and one
/// the frame does not hold nothing.
#[test]
fn what_no_clip_shows_is_left_out() {
    let id = |name| WidgetId::from_hash(name);
    let at = [
        ("inside", (5.0, 5.0)),
        ("cut", (45.0, 5.0)),
        ("past", (200.0, 5.0)),
        ("casts", (5.0, 52.0)),
    ];
    let mut h = harness();
    h.frame(|ui| {
        Canvas::new()
            .id(probe())
            .size(50.0)
            .chrome(Chrome::from(INK))
            .clip(ClipMode::Rect)
            .show(ui, |canvas| {
                for (name, pos) in at {
                    let paint = if name == "casts" {
                        Paint::from(INK).with_shadow(Shadow::drop(INK, Vec2::ZERO, 8.0))
                    } else {
                        Paint::from(INK)
                    };
                    canvas.at(pos, |ui| {
                        Block::new()
                            .id(id(name))
                            .size(10.0)
                            .chrome(Chrome::from(paint))
                            .show(ui)
                    });
                }
            });
    });
    let listed = |of| -> Vec<(WidgetId, Rect, bool)> {
        h.drawn(of)
            .iter()
            .map(|d| (d.by, d.rect, matches!(d.paint, DrawnPaint::Shadow { .. })))
            .collect()
    };
    let inside = (id("inside"), Rect::new(5.0, 5.0, 10.0, 10.0), false);
    assert_eq!(
        listed(probe()),
        [
            (probe(), Rect::new(0.0, 0.0, 50.0, 50.0), false),
            inside,
            (id("cut"), Rect::new(45.0, 5.0, 10.0, 10.0), false),
            (id("casts"), Rect::new(5.0, 52.0, 10.0, 10.0), true),
        ]
    );
    assert_eq!(listed(id("inside")), [inside]);
    assert_eq!(listed(id("past")), []);
    assert_eq!(listed(id("no such widget")), []);
}

/// Clips and transforms add up down the tree: a box 20 wide at 5 in a widget twice its size, in one
/// three times its own at (10, 0), lies at 3 · (2 · 5) + 10 = 40 and is 120 wide. The inner clip
/// of 50 ends at 10 + 3 · 50 = 160, and the outer of 100 cuts that to 110, past which a box at 20,
/// 3 · (2 · 20) + 10 = 130, shows nothing though the inner clip alone would show it.
#[test]
fn clips_and_transforms_add_up() {
    let id = |name| WidgetId::from_hash(name);
    let mut h = harness();
    h.frame(|ui| {
        Panel::zstack()
            .id(id("window side"))
            .size((110.0, 100.0))
            .clip(ClipMode::Rect)
            .show(ui, |ui| {
                Panel::zstack()
                    .id(id("outer"))
                    .size(100.0)
                    .transform(TranslateScale::new(Vec2::new(10.0, 0.0), 3.0))
                    .show(ui, |ui| {
                        Panel::zstack()
                            .id(probe())
                            .size(50.0)
                            .clip(ClipMode::Rect)
                            .transform(TranslateScale::new(Vec2::ZERO, 2.0))
                            .show(ui, |ui| {
                                for x in [5.0, 20.0] {
                                    ui.add_shape(
                                        Shape::rect().at(Rect::new(x, 0.0, 20.0, 5.0)),
                                        INK,
                                    );
                                }
                            });
                    });
            });
    });
    let drawn = h.drawn(probe());
    let DrawnPaint::Box { .. } = only(&drawn, Rect::new(40.0, 0.0, 120.0, 30.0)) else {
        panic!("a box: {drawn:?}");
    };
}

/// What a clip leaves out is judged by what paints, not by where it lies. A box past the clip
/// turns into it, an effect outside its shape reaches in by 4, a stroke by half its width. Each is
/// listed where it lies, unturned, and left out a little further on.
#[test]
fn a_draw_is_listed_while_its_paint_reaches_into_the_clip() {
    let listed = |paint: &dyn Fn(&mut Ui)| {
        let mut h = with_effect();
        h.set_time(Duration::from_secs(1)).frame(|ui| {
            Canvas::new()
                .id(probe())
                .size(50.0)
                .clip(ClipMode::Rect)
                .show(ui, |canvas| paint(canvas.ui()));
        });
        h.drawn(probe())
    };

    // At 1 s of 4, an eighth of a turn about the owner's center, (25, 25). A box 4 wide about
    // (25, 55), past the clip, comes to (3.8, 46.2), and one about (48, 48), inside it, to
    // (25, 57.5), where its corners reach 2.8 up.
    let eighth = PaintAnimation::turn(0.0, 0.5).with_period(Duration::from_secs(4));
    for (min, shows) in [((23.0, 53.0), true), ((46.0, 46.0), false)] {
        let at = Rect::new(min.0, min.1, 4.0, 4.0);
        let drawn = listed(&|ui| {
            ui.add_shape(Shape::rect().at(at), INK).animate(eighth);
        });
        let rects: Vec<Rect> = drawn.iter().map(|drawn| drawn.rect).collect();
        assert_eq!(rects, if shows { vec![at] } else { vec![] }, "turned");
    }

    for (x, shows) in [(53.0, true), (55.0, false)] {
        let at = Rect::new(x, 10.0, 10.0, 10.0);
        let drawn = listed(&|ui| {
            ui.add_shape(
                Shape::rect().at(at),
                EffectPaint::new(GLOW, ()).outside(4.0),
            );
        });
        assert_eq!(drawn.len(), usize::from(shows), "halo, {x}: {drawn:?}");
        let drawn = listed(&|ui| {
            let line = Shape::line(Vec2::new(x, 10.0), Vec2::new(x, 20.0));
            ui.add_shape(line, Stroke::new(INK, 8.0));
        });
        assert_eq!(drawn.len(), usize::from(shows), "line, {x}: {drawn:?}");
        if shows {
            assert_eq!(drawn[0].rect, Rect::new(x, 10.0, 0.0, 10.0));
        }
    }
}

/// A slanted f inks past its block: with the block's right end at the clip's left edge it is listed
/// for that ink, and left out 20 further on.
#[test]
fn text_is_listed_while_its_ink_reaches_into_the_clip() {
    let font = GlyphFont::new(64.0).with_slant(FontSlant::Italic);
    let drawn_at = |x: f32| {
        let mut h = Harness::new(SURFACE);
        h.frame(|ui| {
            Canvas::new()
                .id(probe())
                .size(100.0)
                .clip(ClipMode::Rect)
                .show(ui, |canvas| {
                    let origin = Vec2::new(x, 0.0);
                    canvas
                        .ui()
                        .add_shape(Shape::text("f", font).at_origin(origin), INK);
                });
        });
        h.drawn(probe())
    };
    let width = drawn_at(0.0)[0].rect.size.w;
    assert_eq!(drawn_at(-width).len(), 1);
    assert_eq!(drawn_at(-width - 20.0).len(), 0);
}

/// A paint animation's fade is in the color, and an effect tells how far its animation is.
#[test]
fn a_draw_reads_as_it_stood_at_the_frames_time() {
    let second = || {
        let mut h = with_effect();
        h.set_time(Duration::from_secs(1));
        h
    };
    let at = Rect::new(5.0, 5.0, 20.0, 10.0);
    let placed = Rect::new(20.0, 30.0, 40.0, 20.0);
    let drawn = zoomed(&mut second(), |ui| {
        // A quarter of the way from 0 to 1.
        let fade = PaintAnimation::alpha(0.0, 1.0).with_period(Duration::from_secs(4));
        ui.add_shape(Shape::rect().at(at), RgbaF32::WHITE)
            .animate(fade);
    });
    let DrawnPaint::Box { fill, .. } = only(&drawn, placed) else {
        panic!("a box: {drawn:?}");
    };
    assert_eq!(*fill, DrawnFill::Solid(RgbaF32::WHITE.with_alpha(0.25)));

    let drawn = zoomed(&mut second(), |ui| {
        let clock = PaintAnimation::clock().with_period(Duration::from_secs(4));
        ui.add_shape(Shape::rect().at(at), EffectPaint::new(GLOW, ()))
            .animate(clock);
    });
    let DrawnPaint::Effect { time_s, .. } = only(&drawn, placed) else {
        panic!("an effect: {drawn:?}");
    };
    assert_eq!(*time_s, 1.0);
}

/// A widget in a hidden or collapsed one draws nothing, and a window at another scale reads in
/// logical points all the same.
#[test]
fn hidden_widgets_draw_nothing_and_points_are_logical() {
    for (visibility, count) in [
        (Visibility::Visible, 1),
        (Visibility::Hidden, 0),
        (Visibility::Collapsed, 0),
    ] {
        let mut h = Harness::builder(SURFACE)
            .shaper(TextShaper::mono())
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        h.frame(|ui| {
            Panel::zstack()
                .auto_id()
                .visibility(visibility)
                .show(ui, |ui| {
                    Block::new()
                        .id(probe())
                        .size(20.0)
                        .chrome(Chrome::from(INK))
                        .show(ui);
                });
        });
        let drawn = h.drawn(probe());
        assert_eq!(drawn.len(), count, "{visibility:?}");
        if count == 1 {
            assert_eq!(drawn[0].rect, Rect::new(0.0, 0.0, 20.0, 20.0));
        }
    }
}

/// A layer opened in a widget's body is a tree of its own, which its own ids read.
#[test]
fn a_layer_is_not_under_the_widget_that_opens_it() {
    let inside = WidgetId::from_hash("inside the layer");
    let mut h = harness();
    h.frame(|ui| {
        Panel::zstack()
            .id(probe())
            .size(50.0)
            .chrome(Chrome::from(INK))
            .show(ui, |ui| {
                ui.layer(Layer::Popup).at(Vec2::splat(5.0)).show(|ui| {
                    Block::new()
                        .id(inside)
                        .size(20.0)
                        .chrome(Chrome::from(INK))
                        .show(ui);
                });
            });
    });
    let rects = |id| -> Vec<Rect> { h.drawn(id).iter().map(|drawn| drawn.rect).collect() };
    assert_eq!(rects(probe()), [Rect::new(0.0, 0.0, 50.0, 50.0)]);
    assert_eq!(rects(inside), [Rect::new(5.0, 5.0, 20.0, 20.0)]);
}

/// The focus ring is the widget's own last two draws: boxes of no fill with a border each.
#[test]
fn the_focus_ring_is_the_widgets_last_two_boxes() {
    let mut h = harness();
    let frame = |h: &mut Harness| {
        h.frame(|ui| {
            Checkbox::new(true).id(probe()).show(ui);
        });
    };
    frame(&mut h);
    let bare = h.drawn(probe());
    h.key(Key::Tab);
    frame(&mut h);
    let ringed = h.drawn(probe());
    assert_eq!(ringed.len(), bare.len() + 2);
    for band in &ringed[bare.len()..] {
        assert_eq!(band.by, probe());
        let DrawnPaint::Box { fill, border, .. } = band.paint else {
            panic!("a band is a box: {band:?}");
        };
        assert_eq!(fill, DrawnFill::Solid(RgbaF32::TRANSPARENT));
        assert!(border.width > 0.0, "{band:?}");
    }
}

/// A frame painted under mono shows none of the text it lists, as its boxes are not the glyphs'.
#[test]
fn mono_text_is_listed_and_not_painted() {
    let gpu = headless_test_gpu();
    let text = |shaper: TextShaper| {
        let mut h = Harness::builder(UVec2::new(80, 30))
            .shaper(shaper)
            .depth(HarnessDepth::gpu(gpu.handles()))
            .build();
        h.prime(2, |ui: &mut Ui| {
            Text::new("WWWW").id(probe()).show(ui);
        });
        let listed = h.drawn(probe()).len();
        let image = h.read_back();
        let ground = image.texel(UVec2::new(79, 29));
        let painted = (0..30)
            .flat_map(|y| (0..80).map(move |x| UVec2::new(x, y)))
            .any(|at| image.texel(at) != ground);
        (listed, painted)
    };
    assert_eq!(text(TextShaper::mono()), (1, false));
    assert_eq!(text(TextShaper::default()), (1, true));
}
