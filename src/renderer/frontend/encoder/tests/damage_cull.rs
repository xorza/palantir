//! Which draws survive a partial frame's damage filter.

use std::num::NonZeroU32;

use glam::{UVec2, Vec2};

use crate::damage::region::DamageRegion;
use crate::host::harness::Harness;
use crate::internals::paint_capture::{PaintCall, PaintCapture};
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::renderer::frontend::encoder::tests::support::{drawn_fills, screen_rects_by_fill};
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::shape::paint_animation::{PaintAnimation, PaintRepeat};
use crate::text::glyph_font::GlyphFont;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel};

#[test]
fn damage_filter_partitions_drawrects_by_dirty_region() {
    let red = RgbaF32::srgb(1.0, 0.0, 0.0);
    let green = RgbaF32::srgb(0.0, 1.0, 0.0);
    let cases: &[(&str, Rect, &[RgbaF32])] = &[
        (
            "outside_filter_skipped",
            Rect::new(0.0, 0.0, 30.0, 200.0),
            &[red],
        ),
        (
            "inside_filter_kept",
            Rect::new(0.0, 0.0, 200.0, 200.0),
            &[red, green],
        ),
    ];
    for (label, filter, expected) in cases {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                    .chrome(Chrome::new(red))
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("b"))
                    .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                    .chrome(Chrome::new(green))
                    .show(ui);
            });
        });
        let cmds = h.encode_paint_for(DamageRegion::from(*filter));
        let expected: Vec<_> = expected.iter().map(|c| c.to_f16()).collect();
        assert_eq!(drawn_fills(&cmds), expected, "case: {label}");
    }
}

/// Cull a subtree when the filter misses it: a clipped or transformed parent's Push/Pop and
/// descendant draws are all suppressed, since children stay inside the parent's screen rect.
#[test]
fn damage_filter_culls_subtree_outside_damage() {
    #[derive(Debug)]
    enum Wrap {
        Clipped,
        Transformed,
    }
    let cases = [
        ("clipped", Wrap::Clipped, ["PushClip", "Fill", "PopClip"]),
        (
            "transformed",
            Wrap::Transformed,
            ["PushTransform", "Fill", "PopTransform"],
        ),
    ];
    for (label, wrap, kept) in cases {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                let inner = |ui: &mut Ui| {
                    Block::new()
                        .id(WidgetId::from_hash("inner"))
                        .size(20.0)
                        .chrome(Chrome::new(RgbaF32::srgb(1.0, 0.0, 0.0)))
                        .show(ui);
                };
                match wrap {
                    Wrap::Clipped => Panel::hstack()
                        .id(WidgetId::from_hash("clipped"))
                        .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                        .clip(ClipMode::Rect)
                        .show(ui, inner),
                    Wrap::Transformed => Panel::hstack()
                        .id(WidgetId::from_hash("transformed"))
                        .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                        .transform(TranslateScale::from_translation(Vec2::new(5.0, 5.0)))
                        .show(ui, inner),
                };
            });
        });
        // A region past the subtree culls push, pop and draw; one over it keeps all three, so an
        // encoder that draws nothing fails the second row.
        let past = h.encode_paint_for(DamageRegion::from(Rect::new(150.0, 150.0, 50.0, 50.0)));
        assert!(
            past.calls.is_empty(),
            "case {label}: region past the subtree painted {:?}",
            past.kinds()
        );
        let over = h.encode_paint_for(DamageRegion::from(Rect::new(0.0, 0.0, 50.0, 50.0)));
        assert_eq!(over.kinds(), kept, "case {label}: region over the subtree");
    }
}

/// A leaf inside any of the damage rects paints: the two top corners, each under its own rect,
/// and not the bottom one, under neither.
#[test]
fn damage_filter_paints_leaves_in_any_rect() {
    let corners = [
        ("tl", Vec2::new(0.0, 0.0), RgbaF32::srgb(1.0, 0.0, 0.0)),
        ("tr", Vec2::new(160.0, 0.0), RgbaF32::srgb(0.0, 1.0, 0.0)),
        ("bl", Vec2::new(0.0, 160.0), RgbaF32::srgb(0.0, 0.0, 1.0)),
    ];
    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                for (key, at, fill) in corners {
                    Block::new()
                        .id(WidgetId::from_hash(key))
                        .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                        .at(at)
                        .chrome(Chrome::new(fill))
                        .show(ui);
                }
            });
    });
    let rects = [
        Rect::new(0.0, 0.0, 50.0, 50.0),
        Rect::new(150.0, 0.0, 50.0, 50.0),
    ];
    let cmds = h.encode_paint_for(DamageRegion::from_rects(&rects));
    assert_eq!(
        screen_rects_by_fill(&cmds),
        [
            (corners[0].2.to_f16(), Rect::new(0.0, 0.0, 40.0, 40.0)),
            (corners[1].2.to_f16(), Rect::new(160.0, 0.0, 40.0, 40.0)),
        ],
    );
}

#[test]
fn viewport_and_damage_culls_advance_the_sparse_paint_animation_cursor() {
    use crate::display::Display;

    use crate::animation::paint_curve::PaintCurve;
    use std::time::Duration;

    const HALF: Duration = Duration::from_millis(500);

    #[derive(Clone, Copy, Debug)]
    enum Cull {
        Viewport,
        Damage,
    }

    for cull in [Cull::Viewport, Cull::Damage] {
        let display = Display::from_physical(UVec2::new(100, 100), 1.0);
        let mut h = Harness::mono(display.physical);
        h.set_time(HALF).frame(|ui| {
            Panel::canvas()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    for (key, pos, started_at) in [
                        (
                            "culled-visible",
                            match cull {
                                Cull::Viewport => Vec2::new(500.0, 500.0),
                                Cull::Damage => Vec2::new(10.0, 10.0),
                            },
                            HALF,
                        ),
                        ("kept-hidden", Vec2::new(60.0, 10.0), Duration::ZERO),
                    ] {
                        Panel::zstack()
                            .id(WidgetId::from_hash(key))
                            .at(pos)
                            .size(20.0)
                            .show(ui, |ui| {
                                if let Some(shape) = ui.add_shape(
                                    Shape::rect().at(Rect::new(0.0, 0.0, 20.0, 20.0)),
                                    RgbaF32::WHITE,
                                ) {
                                    shape.animate(
                                        PaintAnimation::alpha(0.0, 1.0)
                                            .with_period(HALF * 2)
                                            .with_steps(NonZeroU32::new(2).unwrap())
                                            .with_repeat(PaintRepeat::Settle {
                                                started_at,
                                                after: Duration::MAX,
                                            })
                                            .with_curve(PaintCurve::SQUARE),
                                    );
                                }
                            });
                    }
                });
        });

        let animated: Vec<u32> = h
            .ui()
            .tree(Layer::Main)
            .paint_animations
            .entries
            .iter()
            .map(|entry| entry.shape_idx)
            .collect();
        assert_eq!(animated, [0, 1]);
        let cmds = match cull {
            Cull::Viewport => h.encode_paint(),
            Cull::Damage => {
                h.encode_paint_for(DamageRegion::from(Rect::new(55.0, 5.0, 35.0, 30.0)))
            }
        };
        assert_eq!(
            screen_rects_by_fill(&cmds),
            [],
            "{cull:?}: the first visible animation must be culled and the later hidden animation must still be sampled",
        );
        // Uncut by damage the same scene draws the visible one, so the none above is the cull's.
        if matches!(cull, Cull::Damage) {
            let drawn: Vec<Rect> = screen_rects_by_fill(&h.encode_paint())
                .into_iter()
                .map(|(_, rect)| rect)
                .collect();
            assert_eq!(
                drawn,
                [Rect::new(10.0, 10.0, 20.0, 20.0)],
                "uncut, the visible one draws"
            );
        }
    }
}

/// The damage cull must test `PlaneCascade::subtree_paint_rects` (own extent rolled up with
/// descendants'), or a descendant overflowing its parent is skipped though its pixels lie in damage
/// (panning a node graph left stale trails). Parent Canvas Fixed 50×50, child Fixed 40×40
/// `.at(60, 0)`, damage = the child's rect: the child must emit a rect quad.
#[test]
fn damage_filter_includes_descendant_overflowing_parent_rect() {
    let mut h = Harness::mono(UVec2::new(400, 400));
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::canvas()
                .id(WidgetId::from_hash("overflow-parent"))
                .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("overflowing-child"))
                        .at((60.0, 0.0))
                        .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                        .chrome(Chrome::new(RgbaF32::srgb(1.0, 0.0, 0.0)))
                        .show(ui);
                });
        });
    });
    let damage = Rect::new(60.0, 0.0, 40.0, 40.0);
    let cmds = h.encode_paint_for(DamageRegion::from(damage));
    assert_eq!(
        screen_rects_by_fill(&cmds),
        [(RgbaF32::srgb(1.0, 0.0, 0.0).to_f16(), damage)],
        "the overflowing child paints inside damage and must not be culled by the parent's tight `paint_rect`",
    );
}

/// A static node in the backend's AA-padding ring (outside the raw damage rect, inside
/// `repaint_scissors::AA_PADDING_PX`, 2 physical px) must still draw, since the backend clears the
/// padded region every partial frame. A node beyond the ring must still be culled.
#[test]
fn damage_filter_repaints_neighbor_in_aa_pad_ring() {
    // At `scale_factor() == 1` the cull margin is `AA_PADDING_PX + ROUNDING_SLACK_PX = 2 + 1 = 3`
    // logical px: a neighbor 2 px away repaints, one 10 px away stays culled.
    let neighbor = Rect::new(100.0, 100.0, 20.0, 20.0);
    let cases: &[(&str, Rect, &[Rect])] = &[
        (
            "within_aa_pad_gap_2",
            Rect::new(60.0, 100.0, 38.0, 20.0),
            &[neighbor],
        ),
        // Any gap under 3 px repaints; at 3 the pad's 2 px of clear stops a pixel short, so it
        // stays culled.
        (
            "at_the_margin_gap_3",
            Rect::new(60.0, 100.0, 37.0, 20.0),
            &[],
        ),
        (
            "past_the_margin_gap_4",
            Rect::new(60.0, 100.0, 36.0, 20.0),
            &[],
        ),
        ("beyond_pad_gap_10", Rect::new(60.0, 100.0, 30.0, 20.0), &[]),
    ];
    for (label, damage, expected) in cases {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.frame(|ui| {
            Panel::canvas()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("neighbor"))
                        .at(Vec2::new(100.0, 100.0))
                        .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
                        .chrome(Chrome::new(RgbaF32::srgb(1.0, 0.0, 0.0)))
                        .show(ui);
                });
        });
        let cmds = h.encode_paint_for(DamageRegion::from(*damage));
        let drawn: Vec<Rect> = screen_rects_by_fill(&cmds)
            .into_iter()
            .map(|(_, rect)| rect)
            .collect();
        assert_eq!(drawn, *expected, "case: {label}");
    }
}

/// A partial frame draws only the shapes of a node its damage reaches, each row read against its
/// own shape: a canvas with a chrome, two texts around a child, three rects 40 px apart, the second
/// of them animated. Damage over the third rect alone draws the chrome, which is not culled, and
/// that rect; over the second text, that text with its own run, though the first is skipped before
/// it; over the animated rect, it at its animation's alpha 0.5. A whole frame draws them all.
#[test]
fn a_partial_frame_skips_a_nodes_shapes_outside_its_damage() {
    let [chrome, a, b, c] = [
        RgbaF32::srgb(0.2, 0.2, 0.2),
        RgbaF32::srgb(1.0, 0.0, 0.0),
        RgbaF32::srgb(0.0, 1.0, 0.0),
        RgbaF32::srgb(0.0, 0.0, 1.0),
    ];
    let mut h = Harness::new(UVec2::new(200, 200));
    h.frame(|ui| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(chrome))
            .show(ui, |ui| {
                let label = |ui: &mut Ui, text: &'static str, y: f32| {
                    ui.add_shape(
                        Shape::text(text, GlyphFont::new(16.0)).at_origin(Vec2::new(0.0, y)),
                        RgbaF32::WHITE,
                    );
                };
                let square = |x: f32| Shape::rect().at(Rect::new(x, 100.0, 20.0, 20.0));
                label(ui, "one", 0.0);
                ui.add_shape(square(0.0), a);
                Block::new()
                    .id(WidgetId::from_hash("child"))
                    .at((150.0, 0.0))
                    .size(10.0)
                    .show(ui);
                if let Some(shape) = ui.add_shape(square(40.0), b) {
                    shape.animate(PaintAnimation::alpha(0.5, 0.5).with_repeat(PaintRepeat::Held));
                }
                ui.add_shape(square(80.0), c);
                label(ui, "three", 50.0);
            });
    });
    let drawn = |cmds: &PaintCapture| {
        let texts: Vec<f32> = cmds
            .calls
            .iter()
            .filter_map(|call| match call {
                PaintCall::Text(p, _) => Some(p.rect.min.y),
                _ => None,
            })
            .collect();
        (drawn_fills(cmds), texts)
    };
    let half = b.with_alpha(0.5);
    let fills = |colors: &[RgbaF32]| colors.iter().map(|c| c.to_f16()).collect::<Vec<_>>();
    assert_eq!(
        drawn(&h.encode_paint()),
        (fills(&[chrome, a, half, c]), vec![0.0, 50.0])
    );
    for (label, damage, colors, texts) in [
        (
            "the third rect",
            Rect::new(85.0, 105.0, 5.0, 5.0),
            &[chrome, c][..],
            vec![],
        ),
        (
            "the second text",
            Rect::new(0.0, 55.0, 5.0, 5.0),
            &[chrome],
            vec![50.0],
        ),
        (
            "the animated rect",
            Rect::new(45.0, 105.0, 5.0, 5.0),
            &[chrome, half],
            vec![],
        ),
        (
            "between them",
            Rect::new(150.0, 150.0, 5.0, 5.0),
            &[chrome],
            vec![],
        ),
    ] {
        let cmds = h.encode_paint_for(DamageRegion::from(damage));
        assert_eq!(drawn(&cmds), (fills(colors), texts), "{label}");
    }
}
