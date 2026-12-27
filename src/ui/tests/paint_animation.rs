//! A paint animation from the record call to the encoded draw.

use std::time::Duration;

use glam::Vec2;

use crate::animation::paint_curve::PaintCurve;
use crate::host::harness::Harness;
use crate::internals::paint_capture::PaintCall;
use crate::internals::panic_probe;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::paint::stroke::Stroke;
use crate::scene::forest::Forest;
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::shape::geometry::closed_geometry::PlacedClosed;
use crate::shape::paint_animation::{PaintAnimation, PaintRepeat};
use crate::text::glyph_font::GlyphFont;
use crate::ui::frame_report::FramePaint;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::ui::tests::support::SURFACE;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;

/// `add_shape` hands back the shape where the pair paints and `None` where it paints nothing: a
/// white rect and a text run paint; the same rect in a transparent fill, a rect of no width and
/// empty text do not. With no node open, either kind panics.
#[test]
fn add_shape_returns_none_where_the_pair_paints_nothing() {
    let mut h = Harness::new(SURFACE);
    let _ = h.frame(|ui| {
        let rect = Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0));
        let thin = Shape::rect().at(Rect::new(0.0, 0.0, 0.0, 8.0));
        let font = GlyphFont::new(12.0);
        assert!(ui.add_shape(rect, RgbaF32::WHITE).is_some(), "a white rect");
        assert!(
            ui.add_shape(Shape::text("label", font), RgbaF32::WHITE)
                .is_some(),
            "a text run"
        );
        assert!(
            ui.add_shape(rect, RgbaF32::TRANSPARENT).is_none(),
            "a transparent fill"
        );
        assert!(
            ui.add_shape(thin, RgbaF32::WHITE).is_none(),
            "a rect of no width"
        );
        assert!(
            ui.add_shape(Shape::text("", font), RgbaF32::WHITE)
                .is_none(),
            "empty text"
        );
    });
    // An overlay opens no node of its own: a shape drawn straight in its body is refused before it
    // records, the one that paints nothing as the one that paints.
    for color in [RgbaF32::WHITE, RgbaF32::TRANSPARENT] {
        let mut h = Harness::new(SURFACE);
        panic_probe::assert_panics_with(Forest::NO_OPEN_NODE, || {
            h.frame(|ui| {
                ui.layer(Layer::Popup).at(Vec2::ZERO).show(|ui| {
                    let _ = ui.add_shape(Shape::rect(), color);
                });
            });
        });
    }
}

/// A fractional alpha survives the whole path (encoder sample, sink gate, payload color lane):
/// opaque red with alpha lerping `0.0` → `1.0` over one second on a linear curve encodes a fill
/// alpha of `0.5` at 500 ms.
#[test]
fn a_fractional_alpha_reaches_the_encoded_fill() {
    let record = |ui: &mut Ui| {
        Block::new()
            .id(WidgetId::from_hash("faded"))
            .size(20.0)
            .show(ui);
        if let Some(shape) = ui.add_shape(
            Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
            RgbaF32::srgb(1.0, 0.0, 0.0),
        ) {
            shape.animate(PaintAnimation::alpha(0.0, 1.0).with_period(Duration::from_secs(1)));
        }
    };

    let mut h = Harness::mono(SURFACE);
    let _ = h.set_time(Duration::from_millis(500)).frame(record);
    let cmds = h.encode_paint();

    let alphas: Vec<f32> = cmds
        .calls
        .iter()
        .filter_map(|call| match call {
            PaintCall::Fill(p, _) => Some(RgbaF32::from(p.paint.fill.color).a),
            PaintCall::Shadow(p, _) => Some(RgbaF32::from(p.shadow.color).a),
            _ => None,
        })
        .collect();
    assert_eq!(alphas, [0.5], "the one quad, encoded at half alpha");
}

/// An animation repaints its shape where its value changed and nowhere else. Over a 1 s period read
/// at every frame, a square wave is solid to 500 ms and hidden after, so of the frames at 100, 400,
/// 600 and 900 ms the one at 600 alone paints; a linear fade paints at each, and one from 0.5 to
/// 0.5 at none.
#[test]
fn an_animation_repaints_where_its_value_changed() {
    let fade = PaintAnimation::alpha(0.0, 1.0);
    let (paints, still) = (FramePaint::Partial, FramePaint::Skip);
    for (label, animation, want) in [
        (
            "a square wave",
            fade.with_curve(PaintCurve::SQUARE),
            [still, still, paints, still],
        ),
        ("a fade", fade, [paints; 4]),
        ("a constant", PaintAnimation::alpha(0.5, 0.5), [still; 4]),
    ] {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            if let Some(shape) = ui.add_shape(
                Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
                RgbaF32::WHITE,
            ) {
                shape.animate(animation);
            }
        });
        let painted = [100, 400, 600, 900].map(|at| {
            h.set_time(Duration::from_millis(at))
                .frame(|_| panic!("a paint-only frame records nothing"))
                .paint
        });
        assert_eq!(painted, want, "{label}");
    }
}

/// A turn records on every kind, and reaches the draws the encoder makes: here a line, a dot (a
/// curve of no length, painted as a quad), a rect and a text run each carry the quarter turn.
#[test]
fn a_turn_records_on_every_kind() {
    let quarter = PaintAnimation::turn(0.25, 0.25).with_repeat(PaintRepeat::Held);
    let stroke = Stroke::new(RgbaF32::WHITE, 2.0);
    let mut h = Harness::new(SURFACE);
    let _ = h.frame(|ui| {
        Block::new()
            .id(WidgetId::from_hash("spun"))
            .size(20.0)
            .show(ui);
        if let Some(shape) = ui.add_shape(Shape::line(Vec2::ZERO, Vec2::X * 8.0), stroke) {
            shape.animate(quarter);
        }
        if let Some(shape) = ui.add_shape(
            Shape::line(Vec2::ONE, Vec2::ONE),
            stroke.with_cap(LineCap::Round),
        ) {
            shape.animate(quarter);
        }
        if let Some(shape) = ui.add_shape(
            Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
            RgbaF32::WHITE,
        ) {
            shape.animate(quarter);
        }
        if let Some(shape) =
            ui.add_shape(Shape::text("turned", GlyphFont::new(14.0)), RgbaF32::WHITE)
        {
            shape.animate(quarter);
        }
    });
    let cmds = h.encode_paint();
    let turns: Vec<bool> = cmds
        .calls
        .iter()
        .filter_map(|call| match call {
            PaintCall::Stroke(_, spin) => Some(spin.is_some()),
            PaintCall::Fill(p, spin) => {
                Some(matches!(p.geometry, PlacedClosed::Box(_)) && spin.is_some())
            }
            PaintCall::Text(_, spin) => Some(spin.is_some()),
            _ => None,
        })
        .collect();
    assert_eq!(turns, [true, true, true, true]);
}

/// A quarter turn about a 20×20 owner's center (10, 10) reaches the encoded draws, each with its
/// pivot relative to the owner. A triangle, placed like a rect in the logical frame, keeps its
/// points and carries the pivot (10, 10); a mesh placed at (4, 4) carries it too, its place in the
/// fit that maps its vertices into the owner.
#[test]
fn a_turn_reaches_a_triangle_and_a_mesh() {
    use crate::primitives::geometry::fit::FitMap;
    use crate::primitives::geometry::mesh::Mesh;
    use crate::renderer::frontend::payload::spin::Spin;
    use crate::widgets::panel::Panel;
    use std::f32::consts::FRAC_PI_2;

    let mut mesh = Mesh::with_capacity(3, 3);
    let vertices =
        [Vec2::ZERO, Vec2::X * 8.0, Vec2::Y * 8.0].map(|pos| mesh.add_vertex(pos, RgbaF32::WHITE));
    mesh.add_triangle(vertices[0], vertices[1], vertices[2]);
    let quarter = PaintAnimation::turn(0.25, 0.25).with_repeat(PaintRepeat::Held);

    let mut h = Harness::mono(SURFACE);
    let _ = h.frame(|ui| {
        Panel::zstack()
            .id(WidgetId::from_hash("spun"))
            .size(20.0)
            .show(ui, |ui| {
                if let Some(shape) = ui.add_shape(
                    Shape::triangle(Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)),
                    RgbaF32::WHITE,
                ) {
                    shape.animate(quarter);
                }
                if let Some(shape) = ui.add_shape(
                    Shape::mesh(&mesh).at(Rect::new(4.0, 4.0, 8.0, 8.0)),
                    RgbaF32::WHITE,
                ) {
                    shape.animate(quarter);
                }
            });
    });
    let cmds = h.encode_paint();

    let triangle = cmds
        .calls
        .iter()
        .find_map(|call| match call {
            PaintCall::Fill(p, spin) => match p.geometry {
                PlacedClosed::Triangle(placed) => Some((placed.corners(), *spin)),
                PlacedClosed::Box(_) => None,
            },
            _ => None,
        })
        .expect("the triangle encodes");
    assert_eq!(
        triangle,
        (
            [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)],
            Some(Spin {
                pivot: Vec2::new(10.0, 10.0),
                angle: FRAC_PI_2,
            })
        )
    );

    let spin = cmds
        .calls
        .iter()
        .find_map(|call| match call {
            PaintCall::Mesh(p, spin) => Some((*spin, p.fit)),
            _ => None,
        })
        .expect("the mesh encodes");
    assert_eq!(
        spin,
        (
            Some(Spin {
                pivot: Vec2::new(10.0, 10.0),
                angle: FRAC_PI_2,
            }),
            FitMap {
                offset: Vec2::new(4.0, 4.0),
                scale: Vec2::ONE,
            },
        )
    );
}
