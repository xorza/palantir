//! What a clip and an overhang do to the region that comes out.

use glam::{UVec2, Vec2};

use crate::damage::Damage;
use crate::damage::tests::support::{BLUE, DISPLAY, RED, Rig};
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::shadow::ShadowKind;
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::scene::tree::node_id::NodeId;
use crate::shape::Shape;
use crate::text::wrap::TextWrap;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel, text::Text};

/// A child whose layout rect overflows a clipped panel (e.g. a scrolled-away row in a `Scroll`)
/// contributes only its visible portion to damage, else panning a long list would trip
/// `FULL_REPAINT_THRESHOLD` every frame.
#[test]
fn child_overflowing_clipped_parent_damage_clipped_to_viewport() {
    let mut rig = Rig::mono(UVec2::new(400, 400));
    let mut child_node = None;
    let viewport_size = 100.0;
    let child_size = 200.0;
    let build = |fill: RgbaF32, rig: &mut Rig, child: &mut Option<NodeId>| {
        rig.frame(|ui| {
            // Root hstack so the inner zstack honors its `Fixed` size; root nodes are stretched to
            // the surface anchor, which would defeat the clip.
            Panel::hstack()
                .id(WidgetId::from_hash("clip-host"))
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(WidgetId::from_hash("clip-root"))
                        .size((Sizing::fixed(viewport_size), Sizing::fixed(viewport_size)))
                        .clip(ClipMode::Rect)
                        .show(ui, |ui| {
                            *child = Some(
                                Block::new()
                                    .id(WidgetId::from_hash("overflow"))
                                    .size(child_size)
                                    .chrome(Chrome::new(fill))
                                    .show(ui)
                                    .node(ui),
                            );
                        });
                });
        });
    };

    build(BLUE, &mut rig, &mut child_node);
    // Authoring change on the child only (fill flips). Its layout rect is far past the clip, but
    // the damage rect must stay inside the parent's clip.
    build(RED, &mut rig, &mut child_node);

    let region = rig.h.damage_region();
    let damage_rect = region
        .iter_rects()
        .next()
        .expect("child changed → some damage");
    assert!(
        damage_rect.size.w <= viewport_size + 0.5 && damage_rect.size.h <= viewport_size + 0.5,
        "damage rect must be clipped to the {viewport_size}px viewport; got {damage_rect:?}",
    );
}

/// A node painting a drop shadow contributes its **inflated** paint bounds
/// (`rect + offset`, then `4*sigma + max(spread, 0)` per side) to damage. Both
/// a rect shape's shadow and a node's chrome shadow must reach the same
/// `paint_rect`, so a tab swap clears the full halo.
#[test]
fn drop_shadow_overhang_contributes_to_damage_on_remove() {
    type Build = fn(&mut Ui);

    use crate::primitives::paint::shadow::Shadow;

    let frame_size = 50.0;
    let expected_paint_size = frame_size + 2.0 * (4.0 * 8.0 + 2.0);

    let cases: &[(&str, Build)] = &[
        ("shape", |ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("card"))
                .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                .chrome(Chrome::new(BLUE))
                .show(ui, |ui| {
                    ui.add_shape(
                        Shape::rect().corners(0.0),
                        Shadow {
                            color: RgbaF32::srgba(0.0, 0.0, 0.0, 0.5),
                            offset: Vec2::new(12.0, -7.0),
                            blur: 8.0,
                            spread: 2.0,
                            kind: ShadowKind::Drop,
                        },
                    );
                });
        }),
        ("chrome", |ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("card"))
                .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                .chrome(Chrome::NONE.with_fill(BLUE).with_shadow(Shadow {
                    color: RgbaF32::srgba(0.0, 0.0, 0.0, 0.5),
                    offset: Vec2::new(12.0, -7.0),
                    blur: 8.0,
                    spread: 2.0,
                    kind: ShadowKind::Drop,
                }))
                .show(ui, |_| {});
        }),
    ];
    for (label, build) in cases {
        let mut rig = Rig::mono(DISPLAY.physical);
        rig.frame(|ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, build);
        });
        let prev_rect = rig
            .h
            .frames()
            .damage()
            .prev_paint_rect(WidgetId::from_hash("card"))
            .expect("card painted last frame");
        assert_eq!(
            prev_rect.size,
            Size::new(expected_paint_size, expected_paint_size),
            "[{label}] offset moves the paint bbox without enlarging it",
        );

        rig.frame(|ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |_| {});
        });
        let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
        // `DamageEngine::prev` stores the raw paint_rect including the halo, which extends off the
        // top-left of the 200x200 surface. The damage region clips each rect to the surface in
        // `collapse_from`, so the damage is the visible part.
        assert_eq!(
            rects,
            vec![prev_rect.clamp_to(DISPLAY.logical_rect())],
            "[{label}] damage region",
        );
    }
}

/// A drop-shadow halo past a clipping ancestor contributes only the **clipped**
/// halo to damage: the overhang is folded into `paint_rect` in owner-local space
/// before the ancestor clip, so a clipping parent caps it at its bounds.
#[test]
fn shadow_overhang_inside_clipped_parent_is_clamped() {
    use crate::primitives::paint::shadow::Shadow;

    let viewport = 60.0;
    let card = 40.0;
    let blur = 8.0;

    let mut rig = Rig::mono(UVec2::new(200, 200));
    let build = |halo: RgbaF32, rig: &mut Rig| {
        rig.frame(|ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("host"))
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(WidgetId::from_hash("viewport"))
                        .size((Sizing::fixed(viewport), Sizing::fixed(viewport)))
                        .clip(ClipMode::Rect)
                        .show(ui, |ui| {
                            Panel::hstack()
                                .id(WidgetId::from_hash("card"))
                                .size((Sizing::fixed(card), Sizing::fixed(card)))
                                .chrome(Chrome::new(BLUE))
                                .show(ui, |ui| {
                                    ui.add_shape(
                                        Shape::rect().corners(0.0),
                                        Shadow {
                                            color: halo,
                                            offset: Vec2::ZERO,
                                            blur,
                                            spread: 0.0,
                                            kind: ShadowKind::Drop,
                                        },
                                    );
                                });
                        });
                });
        });
    };

    build(RgbaF32::srgba(0.0, 0.0, 0.0, 0.5), &mut rig);
    build(RgbaF32::srgba(0.0, 0.0, 0.0, 0.9), &mut rig);

    let damage: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
    assert_eq!(damage, [Rect::new(0.0, 0.0, viewport, viewport)]);
}

/// A direct shape on a clipped node has its per-shape rect (the column the damage diff reads)
/// clipped to the node's own clip mask, not just the ancestor clip: a `TextShape` with a scroll
/// `local_origin` would otherwise report its full shaped extent, and a scrolling multi-line
/// `TextEdit` damage the entire text.
///
/// Faked with a rect shape extending past the host's clip on the right; the per-shape rect must
/// be the host's deflated mask, not the full 400 px.
#[test]
fn direct_shape_on_clipped_node_clips_to_own_mask() {
    // The host is 80x40 and its direct shape extends to x=400; after the cascade walk the
    // shape's paint row must be clipped to the host's deflated mask.
    let mut rig = Rig::mono(DISPLAY.physical);
    let host_id = WidgetId::from_hash("clip-host");
    let build = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::hstack()
                .id(host_id)
                .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                .chrome(Chrome::new(BLUE))
                .clip(ClipMode::Rect)
                .show(ui, |ui| {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(0.0, 0.0, 400.0, 20.0)),
                        RgbaF32::srgb(1.0, 0.0, 0.0),
                    );
                });
        });
    };
    rig.frame(build);
    rig.frame(build);

    // The host node's first shape's cascaded screen rect must be clamped to
    // (host_width - padding-fold), not span 400 px.
    let cascade = rig.h.ui().cascade();
    let host_endpoint = cascade.endpoint(host_id).expect("host node recorded");
    let tree = rig.h.ui().tree(Layer::Main);
    let shape_span = tree.records.shape_span()[host_endpoint.node.idx()];
    assert_eq!(shape_span.len, 1, "the fixture adds one shape to the host");
    // Row 0 is the host's chrome `Paint` (the BLUE fill), whose screen is always the 80x40
    // arranged rect and would pass even with the clip regressed. The shape under test is row 1.
    let paint_arena = &cascade.planes[Plane::MAIN].paint_arena;
    let node_span = paint_arena.node_spans[host_endpoint.node.idx()];
    assert_eq!(node_span.len, 2, "chrome row + shape row");
    let shape_rect = paint_arena.rows[node_span.start as usize + 1].screen;
    assert_eq!(shape_rect, Rect::new(0.0, 0.0, 80.0, 20.0));
}

/// A transparent container with a rounded clip keeps a chrome row only so the mask can read its
/// corners. The row paints nothing, so adding a 100x100 container holding a 20x20 child at its
/// top-left damages exactly 20x20.
#[test]
fn a_transparent_rounded_clip_damages_nothing_of_its_own() {
    const CHILD: f32 = 20.0;
    let build = |ui: &mut Ui, with_host: bool| {
        Panel::hstack().auto_id().show(ui, |ui| {
            if !with_host {
                return;
            }
            Panel::zstack()
                .id(WidgetId::from_hash("rounded-host"))
                .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                .chrome(Chrome {
                    corners: Corners::all(12.0),
                    ..Default::default()
                })
                .clip(ClipMode::Rounded)
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("inner"))
                        .size(CHILD)
                        .chrome(Chrome::new(BLUE))
                        .show(ui);
                });
        });
    };
    let mut rig = Rig::mono(DISPLAY.physical);
    rig.frame(|ui| build(ui, false));
    rig.frame(|ui| build(ui, true));

    let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
    assert_eq!(rects, [Rect::new(0.0, 0.0, CHILD, CHILD)]);
}

/// Content that grows at a fixed offset moves the thumb, which damage covers though the bar
/// overlay's own authoring and rect hold: the thumb reads the viewport's content from outside its
/// subtree. A reserved gutter lies outside the viewport's clip, so the content's own damage misses
/// it. 300 px of content in a 100 px viewport is a 1/3 thumb, 400 px a 1/4 one.
#[test]
fn growing_scroll_content_damages_the_thumb_it_moves() {
    use crate::widgets::scroll::Scroll;

    let mut rig = Rig::mono(UVec2::new(200, 200));
    let scroll = WidgetId::from_hash("scroll");
    let thumb = scroll.with("viewport").with("vthumb");
    let build = |rig: &mut Rig, content: f32| {
        rig.frame(|ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("host"))
                .show(ui, |ui| {
                    Scroll::vertical()
                        .id(scroll)
                        .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                        .show(ui, |ui| {
                            Block::new()
                                .id(WidgetId::from_hash("content"))
                                .size((Sizing::fixed(50.0), Sizing::fixed(content)))
                                .chrome(Chrome::new(BLUE))
                                .show(ui);
                        });
                });
        });
    };
    build(&mut rig, 300.0);
    build(&mut rig, 300.0);
    let before = rig.h.rect(thumb).expect("the thumb shows on overflow");
    build(&mut rig, 400.0);
    let after = rig.h.rect(thumb).expect("the thumb shows on overflow");
    assert!(after.size.h < before.size.h, "{before:?} → {after:?}");
    let moved = Rect::new(
        before.min.x,
        after.max().y,
        before.size.w,
        before.max().y - after.max().y,
    );
    let region = rig.h.damage_region();
    assert!(
        region.iter_rects().any(|rect| rect.contains_rect(moved)),
        "the strip the thumb left, {moved:?}, is damaged: {:?}",
        region.iter_rects().collect::<Vec<_>>()
    );
}

/// A clip that turns between a rect and a rounded one repaints its corners, though neither the
/// clip's rect nor any row of its subtree moves: a 100x100 host at the origin, a child filling it,
/// damages the host's whole mask, each way, and inside another rounded clip of the same rect.
#[test]
fn a_clip_that_rounds_damages_its_mask() {
    let host = |ui: &mut Ui, mode: ClipMode, id: &str, body: &mut dyn FnMut(&mut Ui)| {
        Panel::zstack()
            .id(WidgetId::from_hash(id))
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .chrome(Chrome {
                corners: Corners::all(12.0),
                ..Chrome::new(RED)
            })
            .clip(mode)
            .show(ui, |ui| body(ui));
    };
    let build = |ui: &mut Ui, outer: Option<ClipMode>, mode: ClipMode| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let mut inner = |ui: &mut Ui| {
                host(ui, mode, "clip-host", &mut |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("inner"))
                        .size(SizeSpec::FILL)
                        .chrome(Chrome::new(BLUE))
                        .show(ui);
                });
            };
            match outer {
                Some(outer) => host(ui, outer, "outer-host", &mut inner),
                None => inner(ui),
            }
        });
    };
    for (outer, from, to) in [
        (None, ClipMode::Rect, ClipMode::Rounded),
        (None, ClipMode::Rounded, ClipMode::Rect),
        (Some(ClipMode::Rounded), ClipMode::Rect, ClipMode::Rounded),
    ] {
        let mut rig = Rig::mono(DISPLAY.physical);
        rig.frame(|ui| build(ui, outer, from));
        rig.frame(|ui| build(ui, outer, to));

        let rects: Vec<Rect> = rig.h.damage_region().iter_rects().collect();
        assert_eq!(
            rects,
            [Rect::new(0.0, 0.0, 100.0, 100.0)],
            "{outer:?}, {from:?} to {to:?}",
        );
    }
}

/// A panel that clips and paints nothing of its own, at the origin.
#[derive(Clone, Copy, Debug)]
struct ClipHost {
    side: f32,
    mode: ClipMode,
    radius: f32,
    padding: f32,
}

impl ClipHost {
    const BASE: Self = Self {
        side: 100.0,
        mode: ClipMode::Rounded,
        radius: 12.0,
        padding: 0.0,
    };

    fn show(self, ui: &mut Ui, mut body: impl FnMut(&mut Ui)) {
        Panel::zstack()
            .id(WidgetId::from_hash("clip-host"))
            .size((Sizing::fixed(self.side), Sizing::fixed(self.side)))
            .padding(self.padding)
            .chrome(Chrome {
                corners: Corners::all(self.radius),
                ..Chrome::NONE
            })
            .clip(self.mode)
            .show(ui, |ui| body(ui));
    }
}

/// What the change from `from` to `to` damages, over one `body`, in a 150x150 rect clip.
fn clip_change(from: ClipHost, to: ClipHost, body: impl Fn(&mut Ui)) -> Vec<Rect> {
    let mut rig = Rig::mono(DISPLAY.physical);
    for host in [from, to] {
        rig.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Panel::canvas()
                    .id(WidgetId::from_hash("window"))
                    .size((Sizing::fixed(150.0), Sizing::fixed(150.0)))
                    .clip(ClipMode::Rect)
                    .show(ui, |ui| host.show(ui, &body));
            });
        });
    }
    rig.h.damage_region().iter_rects().collect()
}

/// A clip's arcs move with no row of its subtree changing, and damage covers what they cut:
/// - a radius from 12 to 24, over a child that fills the 100x100 mask, the whole mask;
/// - a 200x200 box to a 300x300 one, radius 100, both past the 150x150 clip around them, so the
///   mask inside it holds: the first one's top right arc cuts x 100 to 150 of the fixed 150x40
///   child, the second one's starts at x 200, and the child is damaged whole.
#[test]
fn a_clip_whose_arcs_move_damages_the_children_it_cuts() {
    let child = |size: SizeSpec| {
        move |ui: &mut Ui| {
            Block::new()
                .id(WidgetId::from_hash("inner"))
                .size(size)
                .chrome(Chrome::new(BLUE))
                .show(ui);
        }
    };
    let radius = |radius: f32| ClipHost {
        radius,
        ..ClipHost::BASE
    };
    assert_eq!(
        clip_change(radius(12.0), radius(24.0), child(SizeSpec::FILL)),
        [Rect::new(0.0, 0.0, 100.0, 100.0)]
    );
    let side = |side: f32| ClipHost {
        side,
        ..radius(100.0)
    };
    let fixed = SizeSpec::from((Sizing::fixed(150.0), Sizing::fixed(40.0)));
    assert_eq!(
        clip_change(side(200.0), side(300.0), child(fixed)),
        [Rect::new(0.0, 0.0, 150.0, 40.0)]
    );
}

/// A shape drawn straight on the node that clips is cut by that node's own arcs, so it is damaged
/// where they move: a clip that turns between a rect and a rounded one, over a shape 20 px past
/// its right edge, the shape's part inside; a padding from 5 to 10, which moves the mask and leaves
/// arcs of radius 15 and then 10, over a shape inside both masks, the shape.
#[test]
fn a_clip_whose_arcs_move_damages_its_own_nodes_shapes() {
    let shape = |rect: Rect| {
        move |ui: &mut Ui| {
            ui.add_shape(Shape::rect().at(rect), BLUE);
        }
    };
    let mode = |mode: ClipMode| ClipHost {
        mode,
        radius: 20.0,
        ..ClipHost::BASE
    };
    for (from, to) in [
        (ClipMode::Rect, ClipMode::Rounded),
        (ClipMode::Rounded, ClipMode::Rect),
    ] {
        assert_eq!(
            clip_change(
                mode(from),
                mode(to),
                shape(Rect::new(0.0, 0.0, 120.0, 50.0))
            ),
            [Rect::new(0.0, 0.0, 100.0, 50.0)],
            "{from:?} to {to:?}"
        );
    }
    let padding = |padding: f32| ClipHost {
        padding,
        radius: 20.0,
        ..ClipHost::BASE
    };
    assert_eq!(
        clip_change(
            padding(5.0),
            padding(10.0),
            shape(Rect::new(10.0, 10.0, 80.0, 80.0))
        ),
        [Rect::new(10.0, 10.0, 80.0, 80.0)]
    );
}

/// A run wider than its clip on both sides keeps its clipped rect and its content while a new
/// padding moves it, and is damaged all the same: sixty glyphs of 7 px (14 px over 2) from x −50
/// reach past both sides of a clip 100 px wide.
#[test]
fn a_padding_moves_a_run_its_clip_cuts_on_both_sides() {
    const RUN: &str = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefgh";
    assert_eq!(RUN.len(), 60);
    let mut rig = Rig::mono(DISPLAY.physical);
    let mut frame = |padding: f32| {
        rig.frame(|ui| {
            Panel::canvas()
                .id(WidgetId::from_hash("viewport"))
                .size((100.0, 50.0))
                .clip(ClipMode::Rect)
                .show(ui, |ui| {
                    Text::new(RUN)
                        .id(WidgetId::from_hash("run"))
                        .font_size(14.0)
                        .text_wrap(TextWrap::SingleLine)
                        .at((-50.0, 10.0))
                        .size((480.0, 30.0))
                        .padding((padding, 0.0))
                        .show(ui);
                });
        })
    };
    let _warm = [frame(4.0), frame(4.0)];
    let Some(Damage::Partial(collapsed)) = frame(8.0) else {
        panic!("the run moved 4 px");
    };
    let damage: Vec<Rect> = collapsed.region.iter_rects().collect();
    assert_eq!(damage.len(), 1, "{damage:?}");
    assert_eq!((damage[0].min.x, damage[0].size.w), (0.0, 100.0));
    assert_eq!(frame(8.0), None, "an equal frame damages nothing");
}
