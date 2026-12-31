//! What a record pass puts in the arena, and in what order.

use crate::scene::tree::tests::support::SURFACE;
use palantir_core::internals::{BoxGeometry, ClosedGeometry};
use palantir_core::parts::{ClosedPaint, LoweredPaint, NodeId, ShapeRecord};
use palantir_core::{Chrome, Configure, Layer, Rect, RectShape, RgbaF32, Shape, WidgetId};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_widgets::{Block, Button, CanvasLayout, Panel};

#[test]
fn shapes_attached_to_button_node() {
    let mut h = Harness::mono(SURFACE);
    let mut button_node = None;
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            button_node = Some(Button::new().auto_id().label("X").show(ui).node(ui));
        });
    });

    let shapes: Vec<&ShapeRecord> = h
        .ui()
        .tree(Layer::Main)
        .shapes_of(button_node.unwrap())
        .collect();
    assert_eq!(shapes.len(), 1);
    assert!(matches!(shapes[0], ShapeRecord::Text { .. }));
    assert!(
        h.ui()
            .tree(Layer::Main)
            .chrome(button_node.unwrap())
            .is_some(),
    );
}

/// Shapes interleaved with child nodes surface as `shapes.start` values between parent shape
/// indices; the encoder paints in that order.
#[test]
fn interleaved_shapes_record_correct_order() {
    fn pos_rect(slot: u16) -> RectShape {
        let s = f32::from(slot + 1) * 10.0;
        Shape::rect().at(Rect::new(0.0, 0.0, s, s))
    }
    let mut h = Harness::mono(SURFACE);
    let p = h.frame_value(|ui| {
        Panel::vstack()
            .auto_id()
            .size(200.0)
            .show(ui, |ui| {
                ui.add_shape(pos_rect(0), RgbaF32::srgb(1.0, 0.0, 0.0));
                Block::new()
                    .id(WidgetId::from_hash("c0"))
                    .chrome(Chrome::new(RgbaF32::srgb(0.0, 1.0, 0.0)))
                    .size(20.0)
                    .show(ui);
                ui.add_shape(pos_rect(1), RgbaF32::srgb(1.0, 0.0, 0.0));
                Block::new()
                    .id(WidgetId::from_hash("c1"))
                    .chrome(Chrome::new(RgbaF32::srgb(0.0, 0.0, 1.0)))
                    .size(20.0)
                    .show(ui);
                ui.add_shape(pos_rect(2), RgbaF32::srgb(1.0, 0.0, 0.0));
            })
            .response
            .node(ui)
    });
    let p_idx = p.idx();
    let p_shapes = h.ui().tree(Layer::Main).cur.nodes.shape_span()[p_idx];
    assert_eq!(p_shapes.len, 3);
    let children: Vec<_> = h.main_child_ids(p);
    assert_eq!(children.len(), 2);
    let c0_shapes = h.ui().tree(Layer::Main).cur.nodes.shape_span()[children[0].idx()];
    let c1_shapes = h.ui().tree(Layer::Main).cur.nodes.shape_span()[children[1].idx()];
    assert_eq!(c0_shapes.start, p_shapes.start + 1);
    assert_eq!(c1_shapes.start, p_shapes.start + 2);
    assert_eq!(
        p_shapes.start + p_shapes.len,
        c1_shapes.start + c1_shapes.len + 1
    );
    let sizes: Vec<f32> = h
        .ui()
        .tree(Layer::Main)
        .shapes_of(p)
        .map(|s| match s {
            ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        local_rect: Some(rect),
                        ..
                    }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } => rect.size.w,
            _ => panic!("unexpected shape variant"),
        })
        .collect();
    assert_eq!(sizes, vec![10.0, 20.0, 30.0]);

    let cmds = h.encode_paint();
    let draw_rect_count = cmds
        .calls
        .iter()
        .filter(|command| matches!(command, PaintCall::Fill(_, _) | PaintCall::Shadow(_, _)))
        .count();
    assert_eq!(
        draw_rect_count, 5,
        "3 parent shapes interleaved with 2 child chromes",
    );
}

/// `subtree_shape_count` stays correct when a parent pushes shapes after its only child closes (as
/// `Scroll` does for bars); otherwise the encoder cursor overshoots.
#[test]
fn parent_post_child_shapes_dont_inflate_child_subtree_count() {
    fn pos_rect() -> RectShape {
        Shape::rect().at(Rect::new(0.0, 0.0, 10.0, 10.0))
    }
    let mut h = Harness::mono(SURFACE);
    let mut child_id = None;
    let mut parent_id = None;
    h.frame(|ui| {
        parent_id = Some(
            Panel::vstack()
                .auto_id()
                .size(100.0)
                .show(ui, |ui| {
                    child_id = Some(
                        Block::new()
                            .id(WidgetId::from_hash("only-child"))
                            .chrome(Chrome::new(RgbaF32::srgb(0.0, 1.0, 0.0)))
                            .size(20.0)
                            .show(ui)
                            .node(ui),
                    );
                    ui.add_shape(pos_rect(), RgbaF32::srgb(1.0, 0.0, 0.0));
                    ui.add_shape(pos_rect(), RgbaF32::srgb(1.0, 0.0, 0.0));
                })
                .response
                .node(ui),
        );
    });
    let parent = parent_id.unwrap().idx();
    let child = child_id.unwrap().idx();

    assert_eq!(
        h.ui().tree(Layer::Main).cur.nodes.subtree_end()[parent],
        h.ui().tree(Layer::Main).cur.nodes.subtree_end()[child],
        "test setup: parent's only child shares the parent's end NodeId"
    );
    assert_eq!(
        h.ui().tree(Layer::Main).cur.nodes.shape_span()[parent].len,
        2
    );
    assert_eq!(
        h.ui().tree(Layer::Main).cur.nodes.shape_span()[child].len,
        0,
        "child's subtree must NOT include parent's slot-N shapes"
    );

    let _cmds = h.encode_paint();
}

/// `.transform(...)` populates `transforms` alone, and `.min_size(...)` `bounds`.
#[test]
fn extras_columns_split_by_field_kind() {
    use palantir_core::{Size, TranslateScale};

    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("panel-with-transform"))
            .transform(TranslateScale::from_scale(2.0))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("leaf-with-min"))
                    .min_size(Size::new(20.0, 20.0))
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("plain-leaf"))
                    .size(10.0)
                    .show(ui);
            });
    });
    assert_eq!(h.ui().tree(Layer::Main).cur.transforms.len(), 1);
    assert_eq!(h.ui().tree(Layer::Main).cur.bounds.len(), 1);
}

#[test]
fn child_iter_traverses_correctly_after_finalize() {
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
                    });
                Block::new()
                    .id(WidgetId::from_hash("c"))
                    .size(10.0)
                    .show(ui);
            })
            .response
            .node(ui)
    });
    let kids: Vec<u32> = h
        .ui()
        .tree(Layer::Main)
        .children(root)
        .map(|c| c.id.0)
        .collect();
    assert_eq!(kids, vec![2, 3, 5], "root's direct children: a, inner, c");
    let inner_kids: Vec<u32> = h
        .ui()
        .tree(Layer::Main)
        .children(NodeId(3))
        .map(|c| c.id.0)
        .collect();
    assert_eq!(inner_kids, vec![4], "inner's direct child: b");
}

/// A plane holds more side-table rows than a 16-bit index names: 65 536 nodes with a Tab index
/// each take 65 536 `bounds` rows, one past the 65 535 a 16-bit index held, and the last
/// reads back its own row.
#[test]
fn a_plane_holds_more_side_rows_than_a_16_bit_index_names() {
    use palantir_core::Size;
    use palantir_core::suite_internals::LayoutRig;
    use palantir_core::widget::Widget;

    const NODES: i16 = i16::MAX;
    let mut rig = LayoutRig::new();
    rig.run(Size::new(100.0, 100.0), |rec| {
        rec.node("root", Widget::new(), CanvasLayout, |rec| {
            for pass in 0..2 {
                for tab in 1..=NODES {
                    let id = format!("{pass}.{tab}");
                    rec.leaf(&id, Widget::new().tab_idx(tab));
                }
            }
            rec.leaf("second last", Widget::new().tab_idx(1));
            rec.leaf("last", Widget::new().tab_idx(7));
        });
    });
    let tree = rig.tree(Layer::Main);
    let last = rig.node("last");
    let row = tree.cur.nodes.extras()[last.idx()]
        .bounds
        .expect("a Tab index takes a bounds row");
    assert_eq!(row.idx(), 2 * NODES as usize + 1);
    assert_eq!(tree.cur.bounds[row.idx()].tab_idx, 7);
}
