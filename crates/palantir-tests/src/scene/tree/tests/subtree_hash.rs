//! The rollup: what a subtree hash covers, and where its span ends.

use crate::scene::tree::tests::support::{self, SURFACE};
use palantir_core::internals::Ui;
use palantir_core::parts::NodeId;
use palantir_core::widget::domain::EPS;
use palantir_core::{
    Chrome, Configure, GlyphFont, Layer, Rect, RgbaF32, Shape, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Canvas, Panel};

#[test]
fn subtree_hash_stable_across_frames() {
    let build = |ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size(50.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("b"))
                    .size(30.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.9, 0.1, 0.1)))
                    .show(ui);
            })
            .response
            .node(ui)
    };
    assert_eq!(
        support::record(build).subtree,
        support::record(build).subtree
    );
}

#[test]
fn subtree_hash_changes_when_descendant_changes() {
    fn build(ui: &mut Ui, fill: RgbaF32) -> NodeId {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size(50.0)
                    .chrome(Chrome::new(fill))
                    .show(ui);
            })
            .response
            .node(ui)
    }
    let h1 = support::record(|ui| build(ui, RgbaF32::srgb(0.2, 0.4, 0.8)));
    let h2 = support::record(|ui| build(ui, RgbaF32::srgb(0.9, 0.4, 0.8)));
    assert_ne!(
        h1.subtree, h2.subtree,
        "leaf change must invalidate every ancestor"
    );
    assert_eq!(
        h1.node, h2.node,
        "a node's own hash covers its fields alone"
    );
}

/// A window that recorded other values before holds the hashes a fresh one computes: over a shape
/// that changes its color, its kind and its text, recorded by a parent after a child closed, one of
/// them after the last node of the tree, and over a leaf's chrome.
#[test]
fn changed_values_roll_up_as_a_fresh_tree() {
    #[derive(Clone, Copy)]
    enum Content {
        Box(RgbaF32),
        Text(&'static str),
    }
    impl Content {
        fn record(self, ui: &mut Ui) {
            match self {
                Self::Box(fill) => {
                    ui.add_shape(Shape::rect().at(Rect::new(1.0, 2.0, 10.0, 8.0)), fill);
                }
                Self::Text(text) => {
                    ui.add_shape(Shape::text(text, GlyphFont::new(14.0)), RgbaF32::WHITE);
                }
            }
        }
    }

    let dark = Content::Box(RgbaF32::BLACK);
    let light = Content::Box(RgbaF32::WHITE);
    let label = Content::Text("hi");
    let long = Content::Text("hello");
    for visibility in [Visibility::Visible, Visibility::Hidden] {
        let mut kept = Harness::mono(SURFACE);
        for (first, last, chrome) in [
            (dark, dark, RgbaF32::BLACK),
            (light, dark, RgbaF32::BLACK),
            (light, label, RgbaF32::BLACK),
            (label, long, RgbaF32::WHITE),
            (dark, dark, RgbaF32::WHITE),
            (dark, dark, RgbaF32::BLACK),
        ] {
            let record = |ui: &mut Ui| {
                Canvas::new()
                    .id_salt("root")
                    .visibility(visibility)
                    .size(200.0)
                    .show(ui, |canvas| {
                        let ui = canvas.ui();
                        Canvas::new()
                            .id_salt("inner")
                            .size(100.0)
                            .show(ui, |canvas| {
                                let ui = canvas.ui();
                                Block::new()
                                    .id_salt("first")
                                    .size(20.0)
                                    .chrome(Chrome::new(chrome))
                                    .show(ui);
                                first.record(ui);
                                Block::new().id_salt("last").size(20.0).show(ui);
                            });
                        last.record(ui);
                    });
            };
            kept.frame(record);
            let mut fresh = Harness::mono(SURFACE);
            fresh.frame(record);
            let [kept, fresh] = [&kept, &fresh].map(|h| h.ui().tree(Layer::Main));
            assert_eq!(kept.rollups.node, fresh.rollups.node);
            assert_eq!(kept.rollups.subtree, fresh.rollups.subtree);
            assert_eq!(kept.rollups.layout_subtree, fresh.rollups.layout_subtree);
            assert_eq!(
                kept.fingerprint.cascade_static,
                fresh.fingerprint.cascade_static
            );
        }
    }
}

#[test]
fn subtree_hash_changes_on_sibling_reorder() {
    fn build(ui: &mut Ui, swap: bool) -> NodeId {
        let a = |ui: &mut Ui| {
            Block::new()
                .id(WidgetId::from_hash("a"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                .show(ui);
        };
        let b = |ui: &mut Ui| {
            Block::new()
                .id(WidgetId::from_hash("b"))
                .size(30.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.9, 0.1, 0.1)))
                .show(ui);
        };
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                if swap {
                    b(ui);
                    a(ui);
                } else {
                    a(ui);
                    b(ui);
                }
            })
            .response
            .node(ui)
    }
    let h_ab = support::record(|ui| build(ui, false)).subtree;
    let h_ba = support::record(|ui| build(ui, true)).subtree;
    assert_ne!(h_ab, h_ba);
}

/// A panel's own `Panel::transform` changing flips both `node_hash` and `subtree_hash`. The
/// `node_hash` change is load-bearing: the transform applies to the panel's direct shapes, and
/// `DamageEngine::compute` keys self-paint damage off `node_hash`.
#[test]
fn self_transform_change_flips_node_hash() {
    use glam::Vec2;
    use palantir_core::TranslateScale;
    fn build(ui: &mut Ui, t: TranslateScale) -> NodeId {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .transform(t)
            .show(ui, |_| {})
            .response
            .node(ui)
    }
    // Both transforms are non-identity: identity is the noop sentinel and
    // would carry no row.
    let t_a = TranslateScale::from_translation(Vec2::new(1.0, 0.0));
    let t_b = TranslateScale::from_translation(Vec2::new(10.0, 0.0));
    let (a, b) = (
        support::record(|ui| build(ui, t_a)),
        support::record(|ui| build(ui, t_b)),
    );
    assert_ne!(a.node, b.node, "self transform MUST change node hash");
    assert_ne!(
        a.subtree, b.subtree,
        "self transform MUST change subtree hash"
    );
    // A transform moves no rect, so neither the measure cache nor cascade structural tables may see it.
    assert_eq!(
        a.layout_subtree, b.layout_subtree,
        "self transform must not change the layout half"
    );
    assert_eq!(
        a.cascade_static, b.cascade_static,
        "self transform must not change the cascade-static hash"
    );

    // As a scroll leaves its start: the node gains a row, and layout reads none of it.
    let identity = support::record(|ui| build(ui, TranslateScale::IDENTITY));
    assert_ne!(identity.node, a.node);
    assert_eq!(identity.layout_subtree, a.layout_subtree);
    let visual_noop = TranslateScale::from_translation(Vec2::splat(EPS * 0.5));
    assert_eq!(
        identity.node,
        support::record(|ui| build(ui, visual_noop)).node,
    );
}

/// A Tab key moves no rect: a node that gains one keeps the layout half, its bounds row or none,
/// and moves the cascade-static hash, which the Tab order is built from. A least size moves both.
#[test]
fn a_tab_key_leaves_the_layout_half() {
    let build = |x: f32, tab_idx: i16| {
        support::record(|ui| {
            Block::new()
                .id(WidgetId::from_hash("root"))
                .min_size((x, 0.0))
                .tab_idx(tab_idx)
                .show(ui)
                .node(ui)
        })
    };
    for x in [0.0, 5.0] {
        let (plain, keyed) = (build(x, 0), build(x, 3));
        assert_eq!(plain.layout_subtree, keyed.layout_subtree, "x {x}");
        assert_ne!(plain.cascade_static, keyed.cascade_static, "x {x}");
    }
    assert_ne!(build(0.0, 0).layout_subtree, build(5.0, 0).layout_subtree);
}

/// A stored layout is known by a slot of its frame; the node hash must depend only on its
/// contents, so the same grid in different positions hashes alike.
#[test]
fn grid_per_node_hash_independent_of_arena_slot() {
    use palantir_widgets::{Grid, Track};

    let cols = [Track::FILL, Track::FILL];
    let rows = [Track::FILL];

    let mut ui1 = Harness::mono(SURFACE);
    let mut g1 = None;
    ui1.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                g1 = Some(
                    Grid::new()
                        .id(WidgetId::from_hash("target"))
                        .cols(&cols)
                        .rows(&rows)
                        .show(ui, |_| {})
                        .response
                        .node(ui),
                );
                Grid::new()
                    .id(WidgetId::from_hash("other"))
                    .cols(&cols)
                    .rows(&rows)
                    .show(ui, |_| {});
            });
    });
    let mut ui2 = Harness::mono(SURFACE);
    let mut g2 = None;
    ui2.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Grid::new()
                    .id(WidgetId::from_hash("other"))
                    .cols(&cols)
                    .rows(&rows)
                    .show(ui, |_| {});
                g2 = Some(
                    Grid::new()
                        .id(WidgetId::from_hash("target"))
                        .cols(&cols)
                        .rows(&rows)
                        .show(ui, |_| {})
                        .response
                        .node(ui),
                );
            });
    });
    assert_eq!(
        ui1.ui().tree(Layer::Main).rollups.node[g1.unwrap().idx()],
        ui2.ui().tree(Layer::Main).rollups.node[g2.unwrap().idx()],
    );
}

#[test]
fn subtree_end_rolls_up_during_recording() {
    let mut h = Harness::mono(SURFACE);
    let root = h.frame_value(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a"))
                    .size(10.0)
                    .show(ui);
                Panel::hstack()
                    .id(WidgetId::from_hash("inner"))
                    .show(ui, |ui| {
                        Block::new()
                            .id(WidgetId::from_hash("b"))
                            .size(10.0)
                            .show(ui);
                        Block::new()
                            .id(WidgetId::from_hash("c"))
                            .size(10.0)
                            .show(ui);
                    });
                Block::new()
                    .id(WidgetId::from_hash("d"))
                    .size(10.0)
                    .show(ui);
            })
            .response
            .node(ui)
    });
    // Pre-order: 0=viewport 1=root 2=a 3=inner 4=b 5=c 6=d
    assert_eq!(h.ui().tree(Layer::Main).cur.nodes.len(), 7);
    let ends = h.ui().tree(Layer::Main).cur.nodes.subtree_end();
    assert_eq!(ends[0].end(), 7, "synthetic viewport spans everything");
    assert_eq!(ends[root.idx()].end(), 7, "root");
    assert_eq!(ends[2].end(), 3, "leaf a");
    assert_eq!(ends[3].end(), 6, "inner spans b,c");
    assert_eq!(ends[4].end(), 5, "leaf b");
    assert_eq!(ends[5].end(), 6, "leaf c");
    assert_eq!(ends[6].end(), 7, "leaf d");
}

#[test]
fn subtree_end_handles_deep_nesting() {
    fn nest(ui: &mut Ui, depth: usize) {
        if depth == 0 {
            Block::new()
                .id(WidgetId::from_hash(("leaf", depth)))
                .size(10.0)
                .show(ui);
            return;
        }
        Panel::vstack()
            .id(WidgetId::from_hash(("nest", depth)))
            .show(ui, |ui| nest(ui, depth - 1));
    }
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| nest(ui, 16));
    let n = h.ui().tree(Layer::Main).cur.nodes.len() as u32;
    // Synthetic viewport + 16 nested vstacks + 1 leaf frame.
    assert_eq!(n, 18);
    for i in 0..(n - 1) {
        assert_eq!(
            h.ui().tree(Layer::Main).cur.nodes.subtree_end()[i as usize].end(),
            n,
            "every ancestor on the chain points past the leaf",
        );
    }
    assert_eq!(
        h.ui().tree(Layer::Main).cur.nodes.subtree_end()[(n - 1) as usize].end(),
        n,
    );
}

/// The `subtree_hash` rollup is root-local: a second top-level subtree recorded back-to-back
/// hashes independently of the first.
#[test]
fn subtree_hash_rollup_root_local_across_two_roots() {
    fn build(ui: &mut Ui, root_a_color: RgbaF32) -> u32 {
        Panel::vstack()
            .id(WidgetId::from_hash("root-a"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("a-leaf"))
                    .size(50.0)
                    .chrome(Chrome::new(root_a_color))
                    .show(ui);
            });
        let b_first = ui.tree(Layer::Main).cur.nodes.len() as u32;
        Panel::vstack()
            .id(WidgetId::from_hash("root-b"))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("b-leaf"))
                    .size(30.0)
                    .show(ui);
            });
        b_first
    }
    let mut ui1 = Harness::mono(SURFACE);
    let mut b_first1 = 0;
    ui1.frame(|ui| {
        b_first1 = build(ui, RgbaF32::srgb(1.0, 0.0, 0.0));
    });
    let h_b1 = ui1.ui().tree(Layer::Main).rollups.subtree[b_first1 as usize];

    let mut ui2 = Harness::mono(SURFACE);
    let mut b_first2 = 0;
    ui2.frame(|ui| {
        b_first2 = build(ui, RgbaF32::srgb(0.0, 1.0, 0.0));
    });
    let h_b2 = ui2.ui().tree(Layer::Main).rollups.subtree[b_first2 as usize];
    assert_eq!(b_first1, b_first2);
    assert_eq!(h_b1, h_b2, "root B's subtree_hash must not fold root A");
}
