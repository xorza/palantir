//! What one node redrawing damages, shape by shape.

use crate::animation::animation_spec::AnimationSpec;
use crate::damage::Damage;
use crate::damage::tests::support::{BLUE, DISPLAY, RED, Rig, one_frame};
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::libm_ext::Libm;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::paint::stroke::Stroke;
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::shape::Shape;
use crate::text::glyph_font::GlyphFont;
use crate::text::{RASTER_SLACK_PX, TEXT_SCALE_STEP};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, button::Button, panel::Panel};
use glam::{UVec2, Vec2};

/// The first frame has no `prev_frame`, so every painting node is added; the non-painting root
/// stays out of `dirty`/`region`.
#[test]
fn first_frame_marks_every_painting_node_dirty() {
    let mut rig = Rig::cold(DISPLAY.physical);
    rig.frame(|ui| {
        one_frame(ui, BLUE);
    });
    let painting = rig.h.ui().cascade().planes[Plane::MAIN]
        .paint_arena
        .node_spans
        .iter()
        .filter(|s| s.len > 0)
        .count();
    assert_eq!(rig.h.frames().damage().counters().dirty().len(), painting);
    assert!(rig.h.frames().damage().raw_rects().is_empty());
}

/// Re-recording identical authoring gives zero dirty nodes and no damage rect.
#[test]
fn unchanged_authoring_produces_no_damage() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |ui: &mut Ui| {
        one_frame(ui, BLUE);
    };
    rig.frame(build);
    rig.frame(build);

    assert!(rig.h.frames().damage().counters().dirty().is_empty());
    assert!(rig.h.damage_region().is_empty());
    assert_eq!(Damage::new(rig.h.collapsed_damage()), None);
}

/// An authoring change on one leaf dirties just that leaf; the unchanged parent stays clean.
#[test]
fn fill_change_marks_only_the_changed_leaf() {
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| {
        one_frame(ui, BLUE);
    });
    rig.frame(|ui| {
        one_frame(ui, RED);
    });

    assert_eq!(rig.h.frames().damage().counters().dirty().len(), 1);
    let dirty_id = rig.h.frames().damage().counters().dirty()[0];
    assert_eq!(
        rig.h.ui().tree(Layer::Main).records.widget_id()[dirty_id.idx()],
        WidgetId::from_hash("a")
    );
    assert_eq!(
        rig.h.damage_region().iter_rects().next(),
        Some(rig.h.ui().arranged_rect(Layer::Main, dirty_id))
    );
}

/// A sibling reflow shifts downstream rects, so neighbors are dirty by rect comparison.
#[test]
fn sibling_reflow_marks_downstream_neighbor_dirty() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |a_size: f32, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size((Sizing::fixed(a_size), Sizing::fixed(20.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("b"))
                    .size((Sizing::fixed(30.0), Sizing::fixed(20.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                    .show(ui);
            });
    };
    rig.frame(|ui| build(50.0, ui));
    rig.frame(|ui| build(80.0, ui));

    // `a` changed authoring; `b`'s x shifts 50 -> 80. Both are dirty.
    let dirty_ids: Vec<WidgetId> = rig
        .h
        .frames()
        .damage()
        .counters()
        .dirty()
        .iter()
        .map(|n| rig.h.ui().tree(Layer::Main).records.widget_id()[n.idx()])
        .collect();
    assert!(dirty_ids.contains(&WidgetId::from_hash("a")));
    assert!(dirty_ids.contains(&WidgetId::from_hash("b")));
}

/// A widget that disappears contributes its previous rect to damage.
#[test]
fn removed_widget_contributes_prev_rect_to_damage() {
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Button::new()
                    .id(WidgetId::from_hash("gone"))
                    .label("X")
                    .show(ui);
            });
    });
    let prev_button_rect = rig
        .h
        .frames()
        .damage()
        .prev_paint_rect(WidgetId::from_hash("gone"))
        .expect("gone painted last frame");

    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |_| {});
    });

    let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
    assert_eq!(rects, vec![prev_button_rect]);
}

/// An added widget contributes its current rect and lands in the dirty list.
#[test]
fn added_widget_contributes_current_rect_to_damage() {
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |_| {});
    });
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("new"))
                    .size(50.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .show(ui);
            });
    });

    let dirty_ids: Vec<WidgetId> = rig
        .h
        .frames()
        .damage()
        .counters()
        .dirty()
        .iter()
        .map(|n| rig.h.ui().tree(Layer::Main).records.widget_id()[n.idx()])
        .collect();
    assert!(dirty_ids.contains(&WidgetId::from_hash("new")));
    let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
    assert_eq!(rects, [Rect::new(0.0, 0.0, 50.0, 50.0)]);
}

/// Hovering a button dirties exactly the button, and so does leaving it: in each direction the
/// pointer settles where it starts, moves, and the one frame after the move damages the hovered
/// button's rect alone, small enough to stay a partial repaint, and the next frame nothing. Frames
/// settle before the move is asserted, as hit-test lags a frame.
#[test]
fn button_hover_and_unhover_damage_cover_only_the_button() {
    let build = |rig: &mut Rig| {
        let mut hot = None;
        rig.frame(|ui| {
            let shown = Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |ui| {
                    let hot = Button::new()
                        .id(WidgetId::from_hash("hot"))
                        .label("Hover me")
                        .show(ui)
                        .node(ui);
                    Button::new()
                        .id(WidgetId::from_hash("cold"))
                        .label("Quiet")
                        .show(ui);
                    hot
                });
            hot = Some(shown.inner);
        });
        hot.expect("the frame recorded")
    };
    for entering in [true, false] {
        let dir = if entering { "hover" } else { "unhover" };
        let mut rig = Rig::mono(UVec2::new(400, 400));
        rig.h.ui_mut().theme_mut().button.defaults.transition = AnimationSpec::SNAP;
        let hot = build(&mut rig);
        let hot_rect = rig.h.ui().arranged_rect(Layer::Main, hot);
        let (off, on) = (Vec2::new(380.0, 380.0), hot_rect.min + Vec2::new(5.0, 5.0));
        let (from, to) = if entering { (off, on) } else { (on, off) };

        rig.h.hover(from);
        build(&mut rig);
        build(&mut rig);
        assert!(
            rig.h.frames().damage().counters().dirty().is_empty(),
            "{dir}: the pointer settles before it moves"
        );

        rig.h.hover(to);
        build(&mut rig);
        let dirty: Vec<_> = rig.h.frames().damage().counters().dirty().to_vec();
        assert_eq!(dirty.len(), 1, "{dir}: only the button is dirty");
        assert_eq!(
            rig.h.ui().tree(Layer::Main).records.widget_id()[dirty[0].idx()],
            WidgetId::from_hash("hot"),
            "{dir}"
        );
        assert_eq!(
            rig.h.damage_region().iter_rects().next(),
            Some(hot_rect),
            "{dir}"
        );
        assert_eq!(
            Damage::expect_partial(Damage::new(rig.h.collapsed_damage())),
            hot_rect.into(),
            "{dir}: small per-button damage must not trip the full-repaint heuristic",
        );

        build(&mut rig);
        assert!(
            rig.h.frames().damage().counters().dirty().is_empty(),
            "{dir}: a settled pointer damages nothing more"
        );
    }
}

/// A turning shape of each kind that turns is damaged against the square its bound sweeps, which
/// holds the bound the composer culls by at every angle, so `extend_predamaged` covers every
/// angle.
///
/// Fixture: 80x40 owner, pivot (40,20). Each shape spans (10,10)-(70,30): a line between those
/// corners, a triangle and a mesh with one vertex on each, a rect, and six mono glyphs 10 wide at
/// line height 20. The farthest corner of that box is r = sqrt(30^2 + 10^2) = 31.623 from the
/// pivot, and a quarter turn puts (70,30) at pivot + (-10,30), outside the owner box. Pads past the
/// square: the line's butt end's corner, its half-width and
/// fringe across, 0.5 + 0.5 = 1, and its fringe along, sqrt(1^2 + 0.5^2) = 1.118 (no join); the
/// triangle's AA fringe, 0.5 at scale 1; none for the mesh and the rect; the text's snap slack,
/// which turns with it, so that of the square: 2r x 0.0025 = 0.158 on every side, where the
/// unturned run's (60 x 0.0025, 20 x 0.0025) = (0.15, 0.05) would leave a turned corner out. Time
/// zero, so the cascade covers the sweep from the registration alone.
#[test]
fn a_turning_shape_is_damaged_against_the_square_it_sweeps() {
    use crate::primitives::geometry::mesh::Mesh;
    use crate::shape::paint_animation::PaintAnimation;
    use crate::shape::paint_animation::PaintRepeat;
    use std::f32::consts::TAU;
    use std::time::Duration;

    #[derive(Clone, Copy, Debug)]
    enum Kind {
        Line,
        Triangle,
        Mesh,
        Rect,
        Text,
    }

    let (lo, hi) = (Vec2::new(10.0, 10.0), Vec2::new(70.0, 30.0));
    let corner = Vec2::new(10.0, 30.0);
    let mut mesh = Mesh::with_capacity(3, 3);
    let vertices = [lo, hi, corner].map(|pos| mesh.add_vertex(pos, RED));
    mesh.add_triangle(vertices[0], vertices[1], vertices[2]);
    let owner_id = WidgetId::from_hash("spin_owner");
    let r = 30.0_f32.libm_hypot(10.0);
    for (kind, pad) in [
        (Kind::Line, 1.0f32.libm_hypot(0.5)),
        (Kind::Triangle, 0.5),
        (Kind::Mesh, 0.0),
        (Kind::Rect, 0.0),
        // The swept square's scale-step slack, and a pixel of the raster's grid at scale 1.
        (Kind::Text, 2.0 * r * 0.0025 + RASTER_SLACK_PX),
    ] {
        let mut rig = Rig::cold(DISPLAY.physical);
        rig.frame(|ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(owner_id)
                        .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                        .show(ui, |ui| {
                            let turn = PaintAnimation::turn(0.0, 1.0)
                                .with_started_at(Duration::ZERO)
                                .with_period(Duration::from_secs_f32(TAU / 1.0))
                                .with_repeat(PaintRepeat::Forever);
                            match kind {
                                Kind::Line => {
                                    if let Some(shape) = ui.add_shape(
                                        Shape::polyline(&[lo, hi]),
                                        Stroke::new(RED, 1.0),
                                    ) {
                                        shape.animate(turn);
                                    }
                                }
                                Kind::Triangle => {
                                    if let Some(shape) =
                                        ui.add_shape(Shape::triangle(lo, hi, corner), RED)
                                    {
                                        shape.animate(turn);
                                    }
                                }
                                Kind::Mesh => {
                                    if let Some(shape) =
                                        ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE)
                                    {
                                        shape.animate(turn);
                                    }
                                }
                                Kind::Rect => {
                                    if let Some(shape) = ui.add_shape(
                                        Shape::rect().at(Rect::from_min_max(lo, hi)),
                                        RED,
                                    ) {
                                        shape.animate(turn);
                                    }
                                }
                                Kind::Text => {
                                    if let Some(shape) = ui.add_shape(
                                        Shape::text("abcdef", GlyphFont::new(20.0)).at_origin(lo),
                                        RgbaF32::WHITE,
                                    ) {
                                        shape.animate(turn);
                                    }
                                }
                            }
                        });
                });
        });

        let owner = rig.h.rect(owner_id).expect("the owner arranged");
        let node_idx = rig.h.ui().cascade().endpoint(owner_id).unwrap().node.idx();
        let span = rig.h.ui().cascade().planes[Plane::MAIN]
            .paint_arena
            .node_spans[node_idx];
        assert_eq!(
            span.len, 1,
            "{kind:?}: the owner paints the one animated shape"
        );
        let row =
            rig.h.ui().cascade().planes[Plane::MAIN].paint_arena.rows[span.start as usize].screen;

        let pivot = owner.min + Vec2::new(40.0, 20.0);
        let want = Rect::from_center_size(pivot, Size::from(2.0 * r)).inflated(pad);
        assert_eq!(row, want, "{kind:?}: the damage is the swept square");
        let quarter_turn = pivot + Vec2::new(-10.0, 30.0);
        assert!(
            row.contains(quarter_turn),
            "{kind:?}: damaged {row:?} misses the sweep"
        );
        assert!(
            !owner.contains(quarter_turn),
            "the fixture's sweep must leave the owner box, or it proves nothing"
        );
    }
}

/// A shape that changes inside an unchanged box repaints that box: mirrored in y or turned half
/// round, which flips an even number of signs, or with a point at the owner's corner taken from its
/// start or put before it.
#[test]
fn a_shape_that_changes_inside_its_box_repaints_it() {
    use crate::primitives::geometry::mesh::Mesh;

    #[derive(Clone, Copy, Debug)]
    enum Kind {
        Line,
        Polyline,
        Triangle,
        Mesh,
    }

    fn draw(ui: &mut Ui, kind: Kind, points: &[Vec2]) {
        let stroke = Stroke::new(RED, 2.0);
        match (kind, points) {
            (Kind::Line, &[from, to]) => ui.add_shape(Shape::line(from, to), stroke),
            (Kind::Polyline, _) => ui.add_shape(Shape::polyline(points), stroke),
            (Kind::Triangle, &[a, b, c]) => ui.add_shape(Shape::triangle(a, b, c), RED),
            (Kind::Mesh, _) => {
                let mut mesh = Mesh::new();
                for (idx, &point) in points.iter().enumerate() {
                    // The vertex put before the fan's four is clear, so all it hashes is zeros.
                    let clear = idx == 0 && points.len() == 5;
                    mesh.add_vertex(point, if clear { RgbaF32::TRANSPARENT } else { RED });
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE)
            }
            _ => unreachable!("{kind:?} of {} points", points.len()),
        };
    }

    let at = |points: &[(f32, f32)]| points.iter().map(|&p| Vec2::from(p)).collect::<Vec<_>>();
    let mirrored = |points: &[Vec2]| points.iter().map(|p| Vec2::new(p.x, -p.y)).collect();
    let line = at(&[(-20.0, -10.0), (20.0, 10.0)]);
    let zigzag = at(&[(-20.0, -10.0), (-10.0, 10.0), (10.0, -10.0), (20.0, 10.0)]);
    let skewed = at(&[(-20.0, -10.0), (-5.0, 10.0), (10.0, -10.0), (20.0, 10.0)]);
    let triangle = at(&[(-20.0, -10.0), (0.0, 10.0), (20.0, 10.0)]);
    let quad = at(&[(-20.0, -10.0), (20.0, -10.0), (20.0, 10.0), (-20.0, 10.0)]);
    let outline = at(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (0.0, 10.0),
        (0.0, 0.0),
    ]);
    let fan = at(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)]);
    let shifted_fan = at(&[
        (0.0, 0.0),
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (0.0, 10.0),
    ]);
    let cases: [(&str, Kind, Vec<Vec2>, Vec<Vec2>); 7] = [
        ("line", Kind::Line, line.clone(), mirrored(&line)),
        ("zigzag", Kind::Polyline, zigzag.clone(), mirrored(&zigzag)),
        (
            "half turn",
            Kind::Polyline,
            skewed.clone(),
            skewed.iter().map(|&p| -p).collect(),
        ),
        // Its middle corner keeps its place, so two signs flip.
        (
            "triangle",
            Kind::Triangle,
            triangle,
            at(&[(-20.0, 10.0), (0.0, -10.0), (20.0, 10.0)]),
        ),
        ("quad", Kind::Mesh, quad.clone(), mirrored(&quad)),
        (
            "first edge",
            Kind::Polyline,
            outline.clone(),
            outline[1..].to_vec(),
        ),
        ("first vertex", Kind::Mesh, fan, shifted_fan),
    ];
    for (label, kind, before, after) in cases {
        let owner_id = WidgetId::from_hash("owner");
        let record = |ui: &mut Ui, points: &[Vec2]| {
            Panel::zstack()
                .id(WidgetId::from_hash("root"))
                .padding(40.0)
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(owner_id)
                        .size(50.0)
                        .show(ui, |ui| draw(ui, kind, points));
                });
        };
        let mut rig = Rig::mono(DISPLAY.physical);
        rig.frame(|ui| record(ui, &before));
        let was: Vec<Rect> = rig
            .h
            .frames()
            .damage()
            .prev_paint_rows(owner_id)
            .iter()
            .map(|row| row.screen)
            .collect();
        assert_eq!(was.len(), 1, "{label}: one shape");
        rig.frame(|ui| record(ui, &after));
        let now = rig.h.frames().damage().prev_paint_rows(owner_id)[0].screen;
        assert_eq!(now, was[0], "{label}: the fixture's boxes must agree");
        assert_eq!(
            rig.h.damage_region().iter_rects().collect::<Vec<_>>(),
            was,
            "{label}"
        );
    }
}

/// `NodeSnapshot.paint_span` covers one entry per Paint row (chrome at row 0, then direct shapes),
/// mirroring the plane's `paint_arena`.
#[test]
fn node_snapshot_decomposition_matches_cascade() {
    use crate::shape::Shape;
    let mut rig = Rig::cold(DISPLAY.physical);
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("multi"))
            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
            .chrome(Chrome::new(BLUE))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::line(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0)),
                    Stroke::new(RgbaF32::srgb(1.0, 0.0, 0.0), 1.0),
                );
                ui.add_shape(
                    Shape::line(Vec2::new(20.0, 20.0), Vec2::new(30.0, 30.0)),
                    Stroke::new(RgbaF32::srgb(0.0, 1.0, 0.0), 1.0),
                );
            });
    });
    let plane = Plane::MAIN;
    let node_idx = rig
        .h
        .ui()
        .cascade()
        .endpoint(WidgetId::from_hash("multi"))
        .unwrap()
        .node
        .idx();
    let node_span = rig.h.ui().cascade().planes[plane].paint_arena.node_spans[node_idx];
    let layer_paints = &rig.h.ui().cascade().planes[plane].paint_arena.rows;

    let chrome_paint = layer_paints[node_span.start as usize];
    assert!(
        chrome_paint.screen.area() > 0.0,
        "chrome panel must have non-zero chrome rect",
    );

    let snap_paints = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("multi"));
    assert_eq!(snap_paints.len(), 3, "chrome + 2 direct shapes ⇒ 3 rows");
    let cascade_paints = &layer_paints[node_span.range()];
    for (idx, p) in snap_paints.iter().enumerate() {
        assert_eq!(
            p.screen, cascade_paints[idx].screen,
            "paint #{idx} rect must match cascade column",
        );
        assert_eq!(
            p.hash, cascade_paints[idx].hash,
            "paint #{idx} hash must match cascade column",
        );
    }

    assert!(rig.h.frames().damage().raw_rects().is_empty());

    let two_lines = |ui: &mut Ui| {
        ui.add_shape(
            Shape::line(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0)),
            Stroke::new(RgbaF32::srgb(1.0, 0.0, 0.0), 1.0),
        );
        ui.add_shape(
            Shape::line(Vec2::new(20.0, 20.0), Vec2::new(30.0, 30.0)),
            Stroke::new(RgbaF32::srgb(0.0, 1.0, 0.0), 1.0),
        );
    };
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("multi"))
            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
            .chrome(Chrome::new(BLUE))
            .show(ui, |ui| two_lines(ui));
        Panel::hstack()
            .id(WidgetId::from_hash("multi2"))
            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
            .chrome(Chrome::new(BLUE))
            .show(ui, |ui| two_lines(ui));
    });
    let snap2_paints = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("multi2"));
    assert_eq!(
        rig.h.frames().damage().raw_rects().len(),
        3,
        "incremental Vacant insert pushes one rect per paint row",
    );
    assert_eq!(
        rig.h.frames().damage().raw_rects()[0],
        snap2_paints[0].screen
    );
    assert_eq!(
        rig.h.frames().damage().raw_rects()[1],
        snap2_paints[1].screen
    );
    assert_eq!(
        rig.h.frames().damage().raw_rects()[2],
        snap2_paints[2].screen
    );
}

/// A multi-shape owner with disjoint shapes pushes only the moved shape's rect pair.
#[test]
fn per_shape_damage_only_pushes_changed_shapes() {
    use crate::shape::Shape;

    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |moving_y: f32, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("canvas"))
            .size((Sizing::fixed(180.0), Sizing::fixed(180.0)))
            .chrome(Chrome::new(BLUE))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 20.0, 10.0)),
                    RgbaF32::srgb(1.0, 0.0, 0.0),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(60.0, 0.0, 20.0, 10.0)),
                    RgbaF32::srgb(0.0, 1.0, 0.0),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, moving_y, 20.0, 10.0)),
                    RgbaF32::srgb(0.0, 0.0, 1.0),
                );
            });
    };

    rig.frame(|ui| build(120.0, ui));
    rig.frame(|ui| build(120.0, ui));
    assert!(
        rig.h.frames().damage().counters().dirty().is_empty(),
        "steady frame must produce no diff"
    );

    // Frame 3 nudges shape 2's y: only its prev (y=120) and curr (y=140) rects enter damage.
    let prev_snap = rig.h.frames().damage().prev()[&WidgetId::from_hash("canvas")];
    let prev_arena_len = rig.h.frames().damage().paints().slots.len();
    let prev_shape2_rect = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("canvas"))[1 + 2]
        .screen;
    rig.frame(|ui| build(140.0, ui));

    let canvas_snap = rig.h.frames().damage().prev()[&WidgetId::from_hash("canvas")];
    let cur_shape2_rect = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("canvas"))[1 + 2]
        .screen;
    assert_eq!(
        canvas_snap.paint_span, prev_snap.paint_span,
        "same-count paint changes must refresh the existing arena span",
    );
    assert_eq!(
        rig.h.frames().damage().paints().slots.len(),
        prev_arena_len,
        "an in-place refresh must not touch the allocator at all",
    );

    let region = rig.h.damage_region();
    let intersects = |r: Rect| region.iter_rects().any(|d| d.intersects(r));
    assert!(
        intersects(prev_shape2_rect),
        "old position of moved shape must be in damage region; \
         prev_rect = {prev_shape2_rect:?}, region = {region:?}",
    );
    assert!(
        intersects(cur_shape2_rect),
        "new position of moved shape must be in damage region; \
         cur_rect = {cur_shape2_rect:?}, region = {region:?}",
    );

    // Sentinel on the chrome's top edge (y < 120): the whole 180x180 paint_rect union would hit it.
    let stale_chrome_band = Rect::new(40.0, 40.0, 20.0, 20.0); // inside chrome, away from moved shape
    assert!(
        !intersects(stale_chrome_band),
        "unchanged chrome interior must not enter damage; \
         stale_band = {stale_chrome_band:?}, region = {region:?}",
    );
}

/// A chrome authoring change (same rect) must push the chrome rect: it is row 0 and carries its own hash via `Paint.hash`.
#[test]
fn chrome_authoring_change_pushes_chrome_paint_row() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |fill: RgbaF32, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("c"))
            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
            .chrome(Chrome::new(fill))
            .show(ui, |_| {});
    };
    rig.frame(|ui| build(BLUE, ui));
    rig.frame(|ui| build(BLUE, ui)); // settle
    let snap_rect = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("c"))[0]
        .screen;

    rig.frame(|ui| build(RED, ui));
    let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
    assert_eq!(rects, [snap_rect]);
}

/// The focus ring arriving damages that node only: it rides the chrome row, whose hash carries it.
#[test]
fn a_focus_ring_damages_only_its_node() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::widgets::block::Block;

    let [a, b] = ["a", "b"].map(WidgetId::from_hash);
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |ui: &mut Ui| {
        Panel::hstack().auto_id().gap(20.0).show(ui, |ui| {
            for id in [a, b] {
                Block::new()
                    .id(id)
                    .size((Sizing::fixed(40.0), Sizing::fixed(30.0)))
                    .focusable(true)
                    .show(ui);
            }
        });
    };
    rig.frame(build);
    rig.frame(build); // settle
    rig.h.key(Key::Tab);
    rig.frame(build);
    assert_eq!(rig.h.ui().focus(), Some(a));
    let a_rect = rig.h.frames().damage().prev_paint_rows(a)[0].screen;
    let b_rect = rig.h.ui().response_for(b).rect.expect("b arranged");
    let region = rig.h.damage_region();
    let rects: Vec<_> = region.iter_rects().collect();
    assert!(!rects.is_empty(), "the ring damages something");
    assert!(
        rects.iter().all(|r| a_rect.contains_rect(*r)),
        "every damage rect lies in the ringed node {a_rect:?}: {rects:?}",
    );
    assert!(
        rects.iter().all(|r| !r.intersects(b_rect)),
        "the neighbor {b_rect:?} is not damaged: {rects:?}",
    );
}

/// Every `DamageEngine.prev` entry covers at least one Paint row (chrome is row 0), else
/// `DamageEngine::compute`'s removal tail leaves pixels unrepainted.
#[test]
fn chrome_only_owner_has_nonzero_paint_span() {
    let mut rig = Rig::mono(DISPLAY.physical);
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("chrome_only"))
            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
            .chrome(Chrome::new(BLUE))
            .show(ui, |_| {});
    };
    rig.frame(build);
    rig.frame(build); // settle prev

    let widget_id = WidgetId::from_hash("chrome_only");
    let snap = rig.h.frames().damage().prev()[&widget_id];
    assert_eq!(
        snap.paint_span.len, 1,
        "chrome-only owner must contribute exactly one Paint row (chrome)",
    );

    #[expect(clippy::iter_over_hash_type, reason = "each entry is checked alone")]
    for (k, s) in rig.h.frames().damage().prev() {
        assert!(
            s.paint_span.len > 0,
            "prev entry {k:?} has zero-len paint_span, violating painting-only invariant",
        );
    }
}

/// Changing a `TextShape` with `local_origin: Some(_)` damages the shaped-text bbox, not just the
/// origin point: prev and curr extents come from `PlaneLayout::text_shapes`.
#[test]
fn text_content_change_damages_shaped_extent_not_just_origin() {
    use crate::shape::Shape;
    use crate::text::wrap::TextWrap;
    use crate::widget_core::widget::Widget;

    // Mono geometry: glyph width = font_size * 0.5, line height = font_size; at 14, "abc" is 21x14 and "abcdef" 42x14.
    const FONT: f32 = 14.0;
    const ORIGIN: Vec2 = Vec2::new(10.0, 10.0);

    let mut rig = Rig::mono(DISPLAY.physical);
    let leaf_id = WidgetId::from_hash("text-host");
    let build = |text: &'static str, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .size((Sizing::fixed(100.0), Sizing::fixed(50.0)))
            .show(ui, |ui| {
                let widget = Widget::leaf().id(leaf_id);
                widget.record(ui, None, |ui| {
                    let text = ui.intern(text);
                    ui.add_shape(
                        Shape::text(
                            text,
                            GlyphFont {
                                line_height: FONT,
                                ..GlyphFont::new(FONT)
                            },
                        )
                        .at_origin(ORIGIN)
                        .wrap(TextWrap::Truncate),
                        RgbaF32::WHITE,
                    );
                });
            });
    };

    rig.frame(|ui| build("abc", ui));
    rig.frame(|ui| build("abc", ui));
    assert!(
        rig.h.frames().damage().counters().dirty().is_empty(),
        "steady frame must produce no diff"
    );

    // Damage rects inflate by `TEXT_SCALE_STEP * measured` per axis (`STEP/2` per side), and by a
    // pixel of the raster's grid a side at scale 1 (the cascade's `inflate_text_damage`).
    let inflate = 1.0 + TEXT_SCALE_STEP;
    let grid = 2.0 * RASTER_SLACK_PX;
    let prev_text_rect = rig.h.frames().damage().prev_paint_rows(leaf_id)[0].screen;
    let prev_size_short = Size::new(FONT * 0.5 * 3.0 * inflate + grid, FONT * inflate + grid);
    assert_eq!(
        prev_text_rect.size, prev_size_short,
        "the short text's damage size"
    );

    rig.frame(|ui| build("abcdef", ui));
    let cur_text_rect = rig.h.frames().damage().prev_paint_rows(leaf_id)[0].screen;
    let cur_size_long = Size::new(FONT * 0.5 * 6.0 * inflate + grid, FONT * inflate + grid);
    assert_eq!(
        cur_text_rect.size, cur_size_long,
        "the long text's damage size"
    );

    let region = rig.h.damage_region();
    let intersects = |r: Rect| region.iter_rects().any(|d| d.intersects(r));

    // Probe at origin.x + 30: inside the new "abcdef" rect (42px) but past the old "abc" (21px).
    let inside_new_only = Rect::new(ORIGIN.x + 30.0, ORIGIN.y + 5.0, 1.0, 1.0);
    assert!(
        intersects(inside_new_only),
        "probe inside new text but past old text must be in damage; \
         probe = {inside_new_only:?}, region = {region:?}",
    );

    let inside_old = Rect::new(ORIGIN.x + 10.0, ORIGIN.y + 5.0, 1.0, 1.0);
    assert!(
        intersects(inside_old),
        "probe inside old text must be in damage; \
         probe = {inside_old:?}, region = {region:?}",
    );
}

/// A run's damage covers its glyphs' ink (an italic `f` reaches past its advance): the block grown
/// by the measured ink, then padded by the scale-step fraction and a pixel of the raster's grid at
/// scale 1, as `inflate_text_damage` does.
#[test]
fn a_text_run_damages_its_ink_past_the_block() {
    const ORIGIN: Vec2 = Vec2::new(20.0, 10.0);
    const FONT: f32 = 64.0;

    use crate::text::font_slant::FontSlant;
    use crate::text::wrap::TextWrap;
    use crate::widget_core::widget::Widget;
    let mut rig = Rig::of(Harness::new(DISPLAY.physical));
    let leaf_id = WidgetId::from_hash("text-host");
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .size((Sizing::fixed(200.0), Sizing::fixed(100.0)))
            .show(ui, |ui| {
                Widget::leaf().id(leaf_id).record(ui, None, |ui| {
                    let text = ui.intern("f");
                    ui.add_shape(
                        Shape::text(
                            text,
                            GlyphFont {
                                line_height: FONT,
                                slant: FontSlant::Italic,
                                ..GlyphFont::new(FONT)
                            },
                        )
                        .at_origin(ORIGIN)
                        .wrap(TextWrap::SingleLine),
                        RgbaF32::WHITE,
                    );
                });
            });
    });

    let shaped = rig.h.ui().plane_layout(Layer::Main).text_shapes[0];
    let [left, top, right, bottom] = shaped.extent.ink.to_array();
    assert!(
        left > 0.0 && right > 0.0,
        "the italic f reaches past both sides: {shaped:?}"
    );
    let inked = Size::new(
        shaped.extent.size.w + left + right,
        shaped.extent.size.h + top + bottom,
    );
    let pad = Vec2::new(inked.w, inked.h) * (TEXT_SCALE_STEP * 0.5) + Vec2::splat(RASTER_SLACK_PX);
    assert_eq!(
        rig.h.frames().damage().prev_paint_rows(leaf_id)[0].screen,
        Rect {
            min: ORIGIN - Vec2::new(left, top) - pad,
            size: Size::new(inked.w + 2.0 * pad.x, inked.h + 2.0 * pad.y),
        },
    );
    let paint = rig.h.encode_paint();
    assert_eq!(paint.calls[0].as_text().unwrap().ink, shaped.extent.ink);
}

/// A visibility flip on the same frame as a paint-row change must still damage the exact-matched rows, not only the changed shape.
#[test]
fn visibility_flip_with_coincident_shape_change_damages_whole_node() {
    const CHROME_PROBE: Rect = Rect::new(44.0, 44.0, 2.0, 2.0);
    const LINE_PROBE: Rect = Rect::new(10.0, 9.0, 2.0, 2.0);
    let node = |ui: &mut Ui, hidden: bool, color: RgbaF32| {
        let mut p = Panel::zstack()
            .id(WidgetId::from_hash("a"))
            .size(50.0)
            .chrome(Chrome::new(BLUE));
        if hidden {
            p = p.hidden();
        }
        p.show(ui, |ui| {
            ui.add_shape(
                Shape::line(Vec2::new(5.0, 10.0), Vec2::new(20.0, 10.0)),
                Stroke::new(color, 2.0).with_cap(LineCap::Round),
            );
        });
    };
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| node(ui, false, BLUE));
    let damage = rig.frame(|ui| node(ui, true, RED));
    let region = Damage::expect_partial(damage);
    assert!(
        region.any_intersects(LINE_PROBE),
        "changed shape's own rect must be damaged",
    );
    assert!(
        region.any_intersects(CHROME_PROBE),
        "exact-matched chrome must also clear when the node hides; region = {region:?}",
    );
}
