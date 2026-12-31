//! What moves a single node's hash, and what deliberately does not.

use glam::Vec2;
use palantir_core::widget::{Leaf, Widget, WidgetLayout};

use crate::scene::tree::tests::support::{self, SURFACE};
use palantir_core::internals::Ui;
use palantir_core::parts::{NodeId, RgbaF16};
use palantir_core::widget::domain::EPS;
use palantir_core::{
    Align, Chrome, ClipMode, Configure, ContentHash, Layer, Layers, RgbaF32, Shape, Stroke,
    WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{
    Block, Canvas, CanvasLayout, GridLayout, Justify, Panel, Stack, Track, WrapStack,
};

#[test]
fn empty_tree_has_no_hashes() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|_| {});
    assert_eq!(h.ui().tree(Layer::Main).cur.nodes.len(), 1);
    assert_eq!(h.ui().tree(Layer::Main).rollups.node.len(), 1);
    assert_eq!(h.ui().tree(Layer::Main).rollups.subtree.len(), 1);
}

#[test]
fn same_authoring_produces_same_hash() {
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size(50.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .show(ui);
            })
            .response
            .node(ui)
    };
    assert_eq!(support::record(build).node, support::record(build).node);
    let padded = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .padding(4.0)
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size(50.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .show(ui);
            })
            .response
            .node(ui)
    };
    assert_ne!(
        support::record(build).node,
        support::record(padded).node,
        "other authoring, other hash"
    );
}

#[test]
fn polyline_hash_uses_exact_points_and_lowered_colors() {
    fn build(ui: &mut Ui, points: &[Vec2], color: RgbaF32) -> NodeId {
        Canvas::new()
            .id(WidgetId::from_hash("polyline"))
            .show(ui, |canvas| {
                canvas
                    .ui()
                    .add_shape(Shape::polyline(points), Stroke::new(color, 2.0));
            })
            .response
            .node(ui)
    }

    let base_points = [Vec2::ZERO, Vec2::new(10.0, 0.0)];
    let signed_points = [Vec2::new(-0.0, 0.0), Vec2::new(10.0, 0.0)];
    let color_a = RgbaF32::new(0.5, 0.25, 0.75, 1.0);
    let color_b = RgbaF32::new(0.5001, 0.2501, 0.7501, 1.0);
    assert_ne!(color_a, color_b);
    assert_eq!(RgbaF16::of(color_a), RgbaF16::of(color_b));

    let baseline = support::record(|ui| build(ui, &base_points, color_a)).node;
    assert_eq!(
        baseline,
        support::record(|ui| build(ui, &signed_points, color_a)).node,
    );
    assert_eq!(
        baseline,
        support::record(|ui| build(ui, &base_points, color_b)).node
    );
    // The same comparison does see a move of any size, which a fit may scale to one that shows,
    // and a color change it can show.
    for moved in [
        [Vec2::ZERO, Vec2::new(11.0, 0.0)],
        [Vec2::new(EPS * 0.5, 0.0), Vec2::new(10.0, 0.0)],
    ] {
        assert_ne!(
            baseline,
            support::record(|ui| build(ui, &moved, color_a)).node,
            "{moved:?}"
        );
    }
    let recolored = RgbaF32::new(0.6, 0.25, 0.75, 1.0);
    assert_ne!(
        baseline,
        support::record(|ui| build(ui, &base_points, recolored)).node
    );
}

#[test]
fn changing_fill_color_changes_hash() {
    fn build_child(ui: &mut Ui, fill: RgbaF32) -> NodeId {
        let mut child = None;
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                child = Some(
                    Block::new()
                        .id(WidgetId::from_hash("a"))
                        .size(50.0)
                        .chrome(Chrome::new(fill))
                        .show(ui)
                        .node(ui),
                );
            });
        child.unwrap()
    }
    let blue = support::record(|ui| build_child(ui, RgbaF32::srgb(0.2, 0.4, 0.8)));
    let red = support::record(|ui| build_child(ui, RgbaF32::srgb(0.9, 0.4, 0.8)));
    assert_ne!(blue.node, red.node);
    assert_eq!(
        blue.cascade_static, red.cascade_static,
        "paint-only changes must remain eligible for incremental cascade"
    );
}

#[test]
fn widget_id_only_affects_cascade_static_hash() {
    let build = |id: &'static str| {
        support::record(move |ui| {
            Panel::hstack()
                .id(WidgetId::from_hash(id))
                .show(ui, |_| {})
                .response
                .node(ui)
        })
    };
    let (a, b) = (build("a"), build("b"));
    assert_eq!(a.node, b.node);
    assert_ne!(
        a.cascade_static, b.cascade_static,
        "identity changes must rebuild cascade hit IDs and its by-id snapshot",
    );
}

#[test]
fn each_setting_of_a_node_moves_the_hashes_of_its_readers() {
    use palantir_core::Visibility;
    type Build = fn(&mut Ui) -> NodeId;
    /// Which of the two hashes past the node's own a setting moves.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Moves {
        /// The layout half: rects alone, which the cascade refreshes in place.
        Rects,
        /// `cascade_static`: what the cascade's structural tables are built from.
        Tables,
        Both,
    }
    let cases: &[(&str, Moves, Build, Build)] = &[
        (
            "size",
            Moves::Rects,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .size((100.0, 50.0))
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .size((101.0, 50.0))
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "padding",
            Moves::Rects,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .padding(8.0)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .padding(12.0)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "visibility",
            Moves::Both,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .visibility(Visibility::Visible)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .visibility(Visibility::Hidden)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "justify",
            Moves::Rects,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .justify(Justify::Start)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .justify(Justify::Center)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "focusable",
            Moves::Tables,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .focusable(false)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .focusable(true)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "disabled",
            Moves::Tables,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .disabled(false)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .disabled(true)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
        (
            "clip",
            Moves::Tables,
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .clip(ClipMode::None)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
            |ui| {
                Panel::hstack()
                    .id(WidgetId::from_hash("root"))
                    .clip(ClipMode::Rect)
                    .show(ui, |_| {})
                    .response
                    .node(ui)
            },
        ),
    ];
    for &(label, moves, a, b) in cases {
        let (a, b) = (support::record(a), support::record(b));
        assert_ne!(a.node, b.node, "case: {label}");
        assert_eq!(
            a.layout_subtree != b.layout_subtree,
            moves != Moves::Tables,
            "layout half, case: {label}"
        );
        assert_eq!(
            a.cascade_static != b.cascade_static,
            moves != Moves::Rects,
            "cascade-static hash, case: {label}"
        );
    }
}

/// Every layout a widget records with hashes apart from every other, the axis and the gap of a
/// stack included, as the measure cache replays what hashes alike.
#[test]
fn every_layout_hashes_apart() {
    fn hash<L: WidgetLayout>(layout: impl Fn() -> L) -> ContentHash {
        let hashes = support::record(|ui| {
            let root = Widget::new().id(WidgetId::from_hash("root"));
            root.show(ui, None, layout(), |_| {}).response.node(ui)
        });
        hashes.layout_subtree
    }
    let hashes = [
        ("leaf", hash(|| Leaf)),
        ("layers", hash(Layers::new)),
        (
            "layers, centered",
            hash(|| Layers::new().child_align(Align::CENTER)),
        ),
        ("row", hash(Stack::row)),
        ("column", hash(Stack::col)),
        ("row with a gap", hash(|| Stack::row().gap(1.0))),
        (
            "row at the end",
            hash(|| Stack::row().justify(Justify::End)),
        ),
        (
            "row, centered",
            hash(|| Stack::row().child_align(Align::CENTER)),
        ),
        ("wrapping row", hash(WrapStack::row)),
        ("wrapping column", hash(WrapStack::col)),
        (
            "wrapping row, line gap",
            hash(|| WrapStack::row().line_gap(1.0)),
        ),
        (
            "wrapping row, centered",
            hash(|| WrapStack::row().child_align(Align::CENTER)),
        ),
        ("canvas", hash(|| CanvasLayout)),
        (
            "grid",
            hash(|| GridLayout::new().tracks(&[Track::HUG], &[Track::HUG])),
        ),
        (
            "grid, centered",
            hash(|| {
                let grid = GridLayout::new().child_align(Align::CENTER);
                grid.tracks(&[Track::HUG], &[Track::HUG])
            }),
        ),
        (
            "grid of a filling column",
            hash(|| GridLayout::new().tracks(&[Track::HUG], &[Track::FILL])),
        ),
        (
            "grid of a filling row",
            hash(|| GridLayout::new().tracks(&[Track::FILL], &[Track::HUG])),
        ),
    ];
    for (i, (a, hash_a)) in hashes.iter().enumerate() {
        for (b, hash_b) in &hashes[i + 1..] {
            assert_ne!(hash_a, hash_b, "{a} and {b}");
        }
    }
}

#[test]
fn changing_text_content_changes_hash() {
    use palantir_widgets::Text;
    fn build(ui: &mut Ui, label: &'static str) -> NodeId {
        let mut n = None;
        Panel::hstack().auto_id().show(ui, |ui| {
            n = Some(
                Text::new(label)
                    .id(WidgetId::from_hash("t"))
                    .show(ui)
                    .node(ui),
            );
        });
        n.unwrap()
    }
    let h1 = support::record(|ui| build(ui, "Hello")).node;
    let h2 = support::record(|ui| build(ui, "World")).node;
    assert_ne!(h1, h2);
}

/// `Recorded.shape_hashes` is parallel to `Tree.shapes` after `post_record`.
#[test]
fn shape_hashes_column_sized_to_shape_records() {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("f"))
            .size(50.0)
            .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::line(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0)),
                    Stroke::new(RgbaF32::srgb(1.0, 0.0, 0.0), 1.0),
                );
                ui.add_shape(
                    Shape::line(Vec2::new(10.0, 10.0), Vec2::new(20.0, 20.0)),
                    Stroke::new(RgbaF32::srgb(0.0, 1.0, 0.0), 1.0),
                );
            });
    });
    let tree = h.ui().tree(Layer::Main);
    assert_eq!(
        tree.cur.shape_hashes.len(),
        tree.shapes.len(),
        "shape_hashes column must be parallel to records",
    );
    // Two distinct shapes give two distinct hashes.
    assert_ne!(
        tree.cur.shape_hashes[0], tree.cur.shape_hashes[1],
        "distinct shapes must produce distinct per-shape hashes",
    );
    // No shape hash is the zero default.
    for (i, h) in tree.cur.shape_hashes.iter().enumerate() {
        assert_ne!(
            *h,
            ContentHash::default(),
            "shape_hashes[{i}] left at default — compute_rollups missed a record",
        );
    }
}

/// Per-shape hashes are deterministic across identical-authoring frames; the damage diff depends
/// on it.
#[test]
fn shape_hash_stable_across_frames() {
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("f"))
            .size(50.0)
            .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::line(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0)),
                    Stroke::new(RgbaF32::srgb(1.0, 0.0, 0.0), 1.0),
                );
            });
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(build);
    let h0 = h.ui().tree(Layer::Main).cur.shape_hashes[0];
    h.frame(build);
    let h1 = h.ui().tree(Layer::Main).cur.shape_hashes[0];
    assert_eq!(
        h0, h1,
        "same shape authoring must hash identically across frames",
    );
}

/// Changing one shape's authoring inputs flips that shape's hash alone, the per-shape damage
/// diff's precondition.
#[test]
fn one_shape_change_only_flips_its_own_hash() {
    let build = |b_endpoint: Vec2, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("f"))
            .size(50.0)
            .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::line(Vec2::new(0.0, 0.0), Vec2::new(10.0, 10.0)),
                    Stroke::new(RgbaF32::srgb(1.0, 0.0, 0.0), 1.0),
                );
                ui.add_shape(
                    Shape::line(Vec2::new(5.0, 5.0), b_endpoint),
                    Stroke::new(RgbaF32::srgb(0.0, 1.0, 0.0), 1.0),
                );
            });
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| build(Vec2::new(20.0, 20.0), ui));
    let h0_a = h.ui().tree(Layer::Main).cur.shape_hashes[0];
    let h0_b = h.ui().tree(Layer::Main).cur.shape_hashes[1];
    h.frame(|ui| build(Vec2::new(30.0, 30.0), ui));
    let h1_a = h.ui().tree(Layer::Main).cur.shape_hashes[0];
    let h1_b = h.ui().tree(Layer::Main).cur.shape_hashes[1];
    assert_eq!(h0_a, h1_a, "unchanged shape 0 must keep its hash");
    assert_ne!(h0_b, h1_b, "changed shape 1 must flip its hash");
}

/// Nesting reaches `cascade_static`, so re-parenting alone invalidates a retained cascade: same
/// ids, per-node configuration and node count, only two siblings versus one nested, so nothing but
/// `subtree_end` differs. The fold spares `CascadeKey::reuse` an O(nodes) `subtree_ends`
/// comparison.
#[test]
fn nesting_alone_changes_cascade_static() {
    let leaf = |ui: &mut Ui, name: &'static str| {
        Panel::hstack()
            .id(WidgetId::from_hash(name))
            .show(ui, |_| {})
            .response
            .node(ui)
    };

    let siblings = support::record(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                leaf(ui, "a");
                leaf(ui, "b");
            })
            .response
            .node(ui)
    })
    .cascade_static;
    let nested = support::record(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Panel::hstack().id(WidgetId::from_hash("a")).show(ui, |ui| {
                    leaf(ui, "b");
                });
            })
            .response
            .node(ui)
    })
    .cascade_static;

    assert_ne!(
        siblings, nested,
        "re-parenting must invalidate the retained cascade; without \
         `subtree_end` in the fold these two hash the same",
    );
}

/// A paint animation is part of what a shape paints, so it moves the node hash: adding, dropping
/// or changing it reads as a change, the same animation twice does not.
#[test]
fn a_paint_animation_moves_the_node_hash() {
    use palantir_core::PaintAnimation;
    use std::time::Duration;

    fn build(ui: &mut Ui, animation: Option<PaintAnimation>) -> NodeId {
        Canvas::new()
            .id(WidgetId::from_hash("spinner"))
            .show(ui, |canvas| {
                let line = Shape::line(Vec2::new(0.0, 10.0), Vec2::new(40.0, 10.0));
                let stroke = Stroke::new(RgbaF32::WHITE, 2.0);
                let ui = canvas.ui();
                match animation {
                    Some(animation) => {
                        if let Some(shape) = ui.add_shape(line, stroke) {
                            shape.animate(animation);
                        }
                    }
                    None => {
                        ui.add_shape(line, stroke);
                    }
                }
            })
            .response
            .node(ui)
    }
    let turn = PaintAnimation::turn(0.0, 1.0).with_period(Duration::from_secs(2));
    let still = support::record(|ui| build(ui, None)).node;
    let spun = support::record(|ui| build(ui, Some(turn))).node;
    let spun_again = support::record(|ui| build(ui, Some(turn))).node;
    let faster =
        support::record(|ui| build(ui, Some(turn.with_period(Duration::from_secs(1))))).node;
    let fading = support::record(|ui| build(ui, Some(PaintAnimation::alpha(1.0, 0.0)))).node;
    assert_ne!(still, spun, "adding an animation");
    assert_eq!(spun, spun_again, "the same animation");
    assert_ne!(spun, faster, "a different period");
    assert_ne!(spun, fading, "a different channel");
}

/// Which half of the rollup each edit moves: paint-only edits move the full subtree hash and leave
/// the layout half the measure cache keys on; layout edits move both. A child's text reaches both
/// of the parent's rollups.
#[test]
fn each_edit_moves_the_half_it_belongs_to() {
    use palantir_widgets::Text;

    #[derive(Clone, Copy, Debug)]
    struct Edit {
        fill: RgbaF32,
        label: &'static str,
        padding: f32,
    }
    let base = Edit {
        fill: RgbaF32::srgb(0.2, 0.4, 0.8),
        label: "hello",
        padding: 4.0,
    };
    let hashes = |edit: Edit| {
        let mut h = Harness::mono(SURFACE);
        let node = h.frame_value(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .padding(edit.padding)
                .chrome(Chrome::new(edit.fill))
                .show(ui, |ui| {
                    Text::new(edit.label)
                        .id(WidgetId::from_hash("label"))
                        .show(ui);
                })
                .response
                .node(ui)
        });
        let rollups = &h.ui().tree(Layer::Main).rollups;
        (
            rollups.subtree[node.idx()],
            rollups.layout_subtree[node.idx()],
        )
    };
    let (full, layout) = hashes(base);
    let rows: [(&str, Edit, bool, bool); 3] = [
        (
            "recolor",
            Edit {
                fill: RgbaF32::srgb(0.9, 0.1, 0.1),
                ..base
            },
            true,
            false,
        ),
        (
            "padding",
            Edit {
                padding: 8.0,
                ..base
            },
            true,
            true,
        ),
        (
            "child text",
            Edit {
                label: "goodbye",
                ..base
            },
            true,
            true,
        ),
    ];
    for (label, edit, full_moves, layout_moves) in rows {
        let (f, l) = hashes(edit);
        assert_eq!(f != full, full_moves, "{label}: full subtree hash");
        assert_eq!(l != layout, layout_moves, "{label}: layout subtree hash");
    }
}
