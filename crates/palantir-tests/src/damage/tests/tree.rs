//! What moving, adding and removing nodes damages.

use glam::Vec2;

use crate::damage::tests::support::{BLUE, DISPLAY, RED, Rig};
use palantir_core::internals::{Plane, Ui};
use palantir_core::parts::Damage;
use palantir_core::suite_internals::{content_hash, layer};
use palantir_core::{
    Chrome, ClipMode, Configure, ContentHash, Layer, LineCap, Recording, Rect, RgbaF32, Shape,
    SizeSpec, Stroke, Visibility, WidgetId,
};
use palantir_widgets::{Block, Button, Canvas, CanvasScope, Panel};

/// Removing a child of a fixed-size canvas must not re-damage the canvas's own direct shapes (child markers flip `node_hash`, but `cascade_input` and every own `Paint` are unchanged); only the vacated child's footprint is damage.
#[test]
fn removing_canvas_child_does_not_redamage_sibling_shapes() {
    const LINE_PROBE: Rect = Rect::new(140.0, 140.0, 20.0, 20.0);
    const REMOVED_CHILD: Rect = Rect::new(60.0, 10.0, 20.0, 20.0);

    let canvas = |ui: &mut Ui, child_count: usize| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                canvas.ui().add_shape(
                    Shape::line(Vec2::new(120.0, 120.0), Vec2::new(180.0, 180.0)),
                    Stroke::new(BLUE, 2.0).with_cap(LineCap::Round),
                );
                for i in 0..child_count {
                    canvas.at((10.0 + i as f32 * 50.0, 10.0), |ui| {
                        Block::new()
                            .id(WidgetId::from_hash(("child", i)))
                            .size(20.0)
                            .chrome(Chrome::new(RED))
                            .show(ui)
                    });
                }
            });
    };

    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, 2));
    rig.frame(|ui| canvas(ui, 1));

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(REMOVED_CHILD),
        "the vacated child's footprint must be damaged",
    );
    assert!(
        !region.any_intersects(LINE_PROBE),
        "the canvas's own line shape must not be re-damaged by a sibling \
         removal; region = {region:?}",
    );
}

/// Two panels each with an auto-id leaf from one call site; only draw order flips, so damage is empty. Auto ids are parent-scoped, so reordering can't churn identity.
#[test]
fn reordering_nodes_does_not_damage_unchanged_leaves() {
    fn node(canvas: &mut CanvasScope<'_, Ui>, key: &str, pos: (f32, f32)) {
        canvas.at(pos, |ui| {
            Panel::vstack()
                .id(WidgetId::from_hash(key))
                .size(30.0)
                .show(ui, |ui| {
                    Block::new().size(10.0).chrome(Chrome::new(RED)).show(ui);
                })
        });
    }
    let canvas = |ui: &mut Ui, order: [(&str, (f32, f32)); 2]| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                for (key, pos) in order {
                    node(canvas, key, pos);
                }
            });
    };

    let a = ("a", (10.0, 10.0));
    let b = ("b", (120.0, 120.0));
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, [a, b]));
    rig.frame(|ui| canvas(ui, [b, a]));

    assert!(
        rig.h.damage_region().is_empty(),
        "reordering nodes must not damage unchanged leaves; region = {:?}",
        rig.h.damage_region(),
    );
}

/// Raising an overlapping painting node damages only the overlap; `c` and the rest of `a` stay clean. As canvas children, the reordered markers flip `node_hash` and the row matcher damages each inverted pair's overlap; as roots of one layer, `RootOrder` does the same.
#[test]
fn raising_an_overlapping_node_redamages_only_the_overlap() {
    type Record<'a> = &'a dyn Fn(&mut Ui, Order<'_>);

    const A: Rect = Rect::new(10.0, 10.0, 40.0, 40.0);
    const B: Rect = Rect::new(30.0, 30.0, 40.0, 40.0);
    const OVERLAP: Rect = Rect::new(32.0, 32.0, 4.0, 4.0);
    const A_ONLY: Rect = Rect::new(12.0, 12.0, 4.0, 4.0);
    const C: Rect = Rect::new(150.0, 150.0, 20.0, 20.0);

    fn block(key: &str, size: f32) -> Block {
        Block::new()
            .id(WidgetId::from_hash(key))
            .size(size)
            .chrome(Chrome::new(BLUE))
    }
    type Order<'a> = [(&'a str, Rect); 3];
    let canvas = |ui: &mut Ui, order: Order<'_>| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                for (key, r) in order {
                    canvas.at((r.min.x, r.min.y), |ui| block(key, r.size.w).show(ui));
                }
            });
    };
    let roots = |ui: &mut Ui, order: Order<'_>| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |_| {});
        for (key, r) in order {
            ui.layer(Layer::Popup).at(r.min).show(|ui| {
                block(key, r.size.w).show(ui);
            });
        }
    };

    let a = ("a", A);
    let b = ("b", B);
    let c = ("c", C);
    let arrangements: [(&str, Record<'_>); 2] =
        [("canvas children", &canvas), ("layer roots", &roots)];
    for (label, record) in arrangements {
        let mut rig = Rig::mono(DISPLAY.physical_size());
        rig.frame(|ui| record(ui, [a, b, c]));
        rig.frame(|ui| record(ui, [b, c, a]));

        let region = rig.h.damage_region();
        let rects = region.iter_rects().collect::<Vec<_>>();
        assert!(
            region.any_intersects(OVERLAP),
            "{label}: raising `a` over `b` must repaint their overlap; region = {rects:?}",
        );
        assert!(
            !region.any_intersects(A_ONLY),
            "{label}: `a` outside the overlap must stay clean; region = {rects:?}",
        );
        assert!(
            !region.any_intersects(C),
            "{label}: the non-overlapping node `c` must stay clean; region = {rects:?}",
        );

        rig.frame(|ui| record(ui, [b, c, a]));
        assert!(
            rig.h.damage_region().is_empty(),
            "{label}: a settled reorder must re-damage nothing; region = {:?}",
            rig.h.damage_region(),
        );
    }
}

/// Two text nodes scrolled fully off a clipped canvas, with only draw order flipping, cause zero damage: their clipped runs are empty, so inflation must not re-grow them into edge slivers.
#[test]
fn offscreen_text_nodes_reorder_cast_no_edge_shadow() {
    fn node(canvas: &mut CanvasScope<'_, Ui>, key: &str, y: f32) {
        canvas.at((-300.0, y), |ui| {
            Button::new()
                .id(WidgetId::from_hash(key))
                .label("Node label")
                .show(ui)
        });
    }
    let canvas = |ui: &mut Ui, order: [(&str, f32); 2]| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .clip(ClipMode::Rect)
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                for (key, y) in order {
                    node(canvas, key, y);
                }
            });
    };

    let a = ("a", 40.0);
    let b = ("b", 44.0);
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, [a, b]));
    rig.frame(|ui| canvas(ui, [b, a]));

    assert!(
        rig.h.damage_region().is_empty(),
        "off-screen text must not fabricate edge-of-window damage on \
         reorder; region = {:?}",
        rig.h.damage_region(),
    );
}

/// A sequential stack re-lays children by record order, so swapping two moves both; the position diff carries the damage.
#[test]
fn reordering_a_stack_is_damaged_by_the_position_diff() {
    fn child(ui: &mut Ui, key: &str, fill: RgbaF32) {
        Block::new()
            .id(WidgetId::from_hash(key))
            .size((40.0, 20.0))
            .chrome(Chrome::new(fill))
            .show(ui);
    }
    let stack = |ui: &mut Ui, order: [(&str, RgbaF32); 2]| {
        Panel::vstack()
            .id(WidgetId::from_hash("stack"))
            .show(ui, |ui| {
                for (key, fill) in order {
                    child(ui, key, fill);
                }
            });
    };

    let a = ("a", BLUE);
    let b = ("b", RED);
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| stack(ui, [a, b])); // a in the top slot, b below
    rig.frame(|ui| stack(ui, [b, a])); // swapped

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(Rect::new(0.0, 5.0, 40.0, 5.0))
            && region.any_intersects(Rect::new(0.0, 25.0, 40.0, 5.0)),
        "swapping stack children must damage both slots; region = {region:?}",
    );
}

/// A direct shape moving from above a child subtree to below it changes composited pixels: the row matcher sees the shape/child-marker inversion and damages only their overlap, not the far end of the line.
#[test]
fn shape_crossing_child_boundary_is_redamaged() {
    const CHILD: Rect = Rect::new(20.0, 20.0, 40.0, 40.0);
    const PROBE: Rect = Rect::new(30.0, 39.0, 2.0, 2.0);
    const FAR_PROBE: Rect = Rect::new(64.0, 39.0, 2.0, 2.0);

    let line = |ui: &mut Ui| {
        ui.add_shape(
            Shape::line(Vec2::new(10.0, 40.0), Vec2::new(70.0, 40.0)),
            Stroke::new(BLUE, 4.0).with_cap(LineCap::Round),
        );
    };
    let child = |canvas: &mut CanvasScope<'_, Ui>| {
        canvas.at((CHILD.min.x, CHILD.min.y), |ui| {
            Block::new()
                .id(WidgetId::from_hash("child"))
                .size(CHILD.size.w)
                .chrome(Chrome::new(RED))
                .show(ui)
        });
    };
    let over = |ui: &mut Ui| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                child(canvas);
                line(canvas.ui());
            });
    };
    let under = |ui: &mut Ui| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                line(canvas.ui());
                child(canvas);
            });
    };

    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(over);
    rig.frame(under);

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(PROBE),
        "the shape's overlap with the child must be re-damaged when the \
         shape crosses the child z-boundary; region = {region:?}",
    );
    assert!(
        !region.any_intersects(FAR_PROBE),
        "the stretch of the line outside the child paints identically in \
         either order and must stay clean; region = {region:?}",
    );
}

/// Two overlapping direct shapes of one node swap record order: every content key survives, so only the span-local inversion check sees it.
#[test]
fn overlapping_direct_shape_swap_is_redamaged() {
    const PROBE: Rect = Rect::new(38.0, 29.0, 2.0, 2.0);
    let line = |ui: &mut Ui, color: RgbaF32| {
        ui.add_shape(
            Shape::line(Vec2::new(10.0, 30.0), Vec2::new(70.0, 30.0)),
            Stroke::new(color, 8.0).with_cap(LineCap::Round),
        );
    };
    let canvas = |ui: &mut Ui, first: RgbaF32, second: RgbaF32| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                line(ui, first);
                line(ui, second);
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, BLUE, RED));
    rig.frame(|ui| canvas(ui, RED, BLUE));

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(PROBE),
        "swapping two overlapping direct shapes must damage their \
         overlap; region = {region:?}",
    );
}

/// Inserting a child shifts later rows' positions but survivors keep their relative order, so an unchanged shape after the children contributes no damage.
#[test]
fn inserting_a_child_does_not_redamage_unmoved_later_shapes() {
    const CHILD_A: Rect = Rect::new(10.0, 10.0, 30.0, 30.0);
    const CHILD_B: Rect = Rect::new(120.0, 10.0, 30.0, 30.0);
    const LINE_PROBE: Rect = Rect::new(30.0, 99.0, 2.0, 2.0);

    fn node(canvas: &mut CanvasScope<'_, Ui>, key: &str, r: Rect) {
        canvas.at((r.min.x, r.min.y), |ui| {
            Block::new()
                .id(WidgetId::from_hash(key))
                .size(r.size.w)
                .chrome(Chrome::new(BLUE))
                .show(ui)
        });
    }
    let canvas = |ui: &mut Ui, with_b: bool| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                node(canvas, "a", CHILD_A);
                if with_b {
                    node(canvas, "b", CHILD_B);
                }
                canvas.ui().add_shape(
                    Shape::line(Vec2::new(10.0, 100.0), Vec2::new(70.0, 100.0)),
                    Stroke::new(RED, 4.0).with_cap(LineCap::Round),
                );
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, false));
    rig.frame(|ui| canvas(ui, true));

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(CHILD_B),
        "the inserted child must be damaged; region = {region:?}",
    );
    assert!(
        !region.any_intersects(LINE_PROBE),
        "an unchanged shape whose relative order is preserved must not \
         be re-damaged by a child insert; region = {region:?}",
    );
}

/// Re-keying a child (same content, new `WidgetId`) flips its parent's hash into the changed-paints arm, which must emit nothing for the parent; the child's pixels are damaged by its old id's eviction plus its new id's insert.
#[test]
fn rekeying_a_child_damages_only_the_child() {
    const CHILD: Rect = Rect::new(10.0, 10.0, 30.0, 30.0);
    const LINE_PROBE: Rect = Rect::new(30.0, 99.0, 2.0, 2.0);

    let canvas = |ui: &mut Ui, key: &str| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                canvas.at((CHILD.min.x, CHILD.min.y), |ui| {
                    Block::new()
                        .id(WidgetId::from_hash(key))
                        .size(CHILD.size.w)
                        .chrome(Chrome::new(BLUE))
                        .show(ui)
                });
                canvas.ui().add_shape(
                    Shape::line(Vec2::new(10.0, 100.0), Vec2::new(70.0, 100.0)),
                    Stroke::new(RED, 4.0).with_cap(LineCap::Round),
                );
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| canvas(ui, "k1"));
    rig.frame(|ui| canvas(ui, "k2"));

    let region = rig.h.damage_region();
    assert!(
        region.any_intersects(CHILD),
        "a re-keyed child must be damaged (evict + re-add); region = {region:?}",
    );
    assert!(
        !region.any_intersects(LINE_PROBE),
        "the parent's unchanged sibling shape must not be re-damaged by \
         a child re-key; region = {region:?}",
    );
}

/// Removing a middle shape shifts trailing ordinals; damage covers the removed pixels plus shifted shapes' old and new positions.
#[test]
fn shape_removed_from_middle_evicts_trailing_ordinals() {
    use palantir_core::Shape;

    let mut rig = Rig::mono(DISPLAY.physical_size());
    let build = |include_middle: bool, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("canvas"))
            .size((180.0, 60.0))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 20.0, 20.0)),
                    RgbaF32::srgb(1.0, 0.0, 0.0),
                );
                if include_middle {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(60.0, 0.0, 20.0, 20.0)),
                        RgbaF32::srgb(0.0, 1.0, 0.0),
                    );
                }
                ui.add_shape(
                    Shape::rect().at(Rect::new(120.0, 0.0, 20.0, 20.0)),
                    RgbaF32::srgb(0.0, 0.0, 1.0),
                );
            });
    };

    rig.frame(|ui| build(true, ui));
    rig.frame(|ui| build(true, ui)); // settle

    let prev_shapes = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("canvas"));
    assert_eq!(prev_shapes.len(), 3);
    let prev_middle_rect = prev_shapes[1].screen;
    let prev_blue_rect = prev_shapes[2].screen;

    rig.frame(|ui| build(false, ui));

    let post = rig.h.frames().damage().prev()[&WidgetId::from_hash("canvas")];
    assert_eq!(
        post.paint_span.len, 2,
        "snapshot tail must be trimmed to the new paint count",
    );

    let region = rig.h.damage_region();
    let rects: Vec<_> = region.iter_rects().collect();
    let intersects = |r: Rect| rects.iter().any(|d| d.intersects(r));

    assert!(
        intersects(prev_middle_rect),
        "deleted shape's prev rect must enter damage; \
         prev_middle = {prev_middle_rect:?}, region = {rects:?}",
    );
    assert!(
        !intersects(prev_blue_rect),
        "unmoved blue shape must not enter damage; \
         prev_blue = {prev_blue_rect:?}, region = {rects:?}",
    );
}

/// Inserting a shape between two shifts trailing ordinals, but content-keyed matching pairs the existing shapes, so only the new one damages.
#[test]
fn shape_added_in_middle_damages_only_new() {
    use palantir_core::Shape;

    let mut rig = Rig::mono(DISPLAY.physical_size());
    let red_rect = Rect::new(0.0, 0.0, 20.0, 20.0);
    let green_rect = Rect::new(60.0, 0.0, 20.0, 20.0);
    let blue_rect = Rect::new(120.0, 0.0, 20.0, 20.0);
    let build = |include_middle: bool, ui: &mut Ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("canvas"))
            .size((180.0, 60.0))
            .show(ui, |ui| {
                ui.add_shape(Shape::rect().at(red_rect), RgbaF32::srgb(1.0, 0.0, 0.0));
                if include_middle {
                    ui.add_shape(Shape::rect().at(green_rect), RgbaF32::srgb(0.0, 1.0, 0.0));
                }
                ui.add_shape(Shape::rect().at(blue_rect), RgbaF32::srgb(0.0, 0.0, 1.0));
            });
    };

    rig.frame(|ui| build(false, ui)); // red + blue
    rig.frame(|ui| build(false, ui)); // settle

    let prev_shapes: Vec<_> = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("canvas"))
        .to_vec();
    assert_eq!(prev_shapes.len(), 2);
    let prev_red_screen = prev_shapes[0].screen;
    let prev_blue_screen = prev_shapes[1].screen;

    rig.frame(|ui| build(true, ui)); // insert green between

    let post = rig.h.frames().damage().prev()[&WidgetId::from_hash("canvas")];
    assert_eq!(post.paint_span.len, 3);

    let cur_shapes: Vec<_> = rig
        .h
        .frames()
        .damage()
        .prev_paint_rows(WidgetId::from_hash("canvas"))
        .to_vec();
    let region = rig.h.damage_region();
    let rects: Vec<_> = region.iter_rects().collect();
    let intersects = |r: Rect| rects.iter().any(|d| d.intersects(r));

    let green_screen = cur_shapes
        .iter()
        .find(|p| !prev_shapes.iter().any(|prev| prev == *p))
        .expect("inserted paint must appear in current span")
        .screen;
    assert!(
        intersects(green_screen),
        "newly inserted shape must enter damage; \
         green = {green_screen:?}, region = {rects:?}",
    );
    assert!(
        !intersects(prev_red_screen),
        "unmoved red shape must not enter damage; region = {rects:?}",
    );
    assert!(
        !intersects(prev_blue_screen),
        "ordinal-shifted-but-unchanged blue shape must not enter damage; \
         region = {rects:?}",
    );
}

/// One leaf of identical content and rect under `A` or `B` (chromeless full-surface ZStacks); only its compositing position changes (`NodeSnapshot::parent_key`). `hidden` hides both parents.
fn reparent_fixture(ui: &mut Ui, under_b: bool, hidden: bool) {
    let leaf = |ui: &mut Ui| {
        Block::new()
            .id(WidgetId::from_hash("L"))
            .size(30.0)
            .chrome(Chrome::new(BLUE))
            .show(ui);
    };
    let parent = |ui: &mut Ui, id: &'static str, holds_leaf: bool| {
        let mut panel = Panel::zstack()
            .id(WidgetId::from_hash(id))
            .size(SizeSpec::FILL);
        if hidden {
            panel = panel.visibility(Visibility::Hidden);
        }
        panel.show(ui, |ui| {
            if holds_leaf {
                leaf(ui);
            }
        });
    };
    Panel::zstack()
        .id(WidgetId::from_hash("root"))
        .show(ui, |ui| {
            parent(ui, "A", !under_b);
            parent(ui, "B", under_b);
        });
}

/// Reparenting a widget at an identical rect and content must damage its painted extent, since its z-order against outside content flips.
#[test]
fn reparent_at_same_rect_damages_moved_subtree() {
    const LEAF_PROBE: Rect = Rect::new(10.0, 10.0, 2.0, 2.0);
    let build = |ui: &mut Ui, under_b: bool| reparent_fixture(ui, under_b, false);
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| build(ui, false));
    let damage = rig.frame(|ui| build(ui, true));
    let region = Damage::expect_partial(damage);
    assert!(
        region.any_intersects(LEAF_PROBE),
        "moved leaf's extent must be damaged; region = {region:?}",
    );
    let settled = rig.frame(|ui| build(ui, true));
    assert_eq!(settled, None, "reparent damage must not repeat");
}

/// A root that moves to another plane keeps its id, rect and content, but its compositing order flips, so its extent is damaged, as a reparent's is (`NodeSnapshot::parent_key`).
#[test]
fn a_root_moved_to_another_plane_damages_its_extent() {
    const PROBE: Rect = Rect::new(45.0, 45.0, 2.0, 2.0);
    let build = |ui: &mut Ui, layer: Layer| {
        ui.layer(layer).at(Vec2::new(40.0, 40.0)).show(|ui| {
            Block::new()
                .id(WidgetId::from_hash("moved"))
                .size(30.0)
                .chrome(Chrome::new(BLUE))
                .show(ui);
        });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| build(ui, Layer::Popup));
    assert_eq!(
        rig.frame(|ui| build(ui, Layer::Popup)),
        None,
        "a root that stays damages nothing",
    );
    let damage = rig.frame(|ui| build(ui, Layer::Tooltip));
    let region = Damage::expect_partial(damage);
    assert!(
        region.any_intersects(PROBE),
        "the moved root's extent must be damaged; region = {region:?}",
    );
    assert_eq!(
        rig.frame(|ui| build(ui, Layer::Tooltip)),
        None,
        "the move must not damage again",
    );

    // 7 layers x 256 depths = 1792 planes, so no plane move can read as staying by chance.
    let mut keys: Vec<ContentHash> = layer::PAINT_ORDER
        .into_iter()
        .flat_map(|layer| (0..=u8::MAX).map(move |depth| content_hash::of(Plane { layer, depth })))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 1792);
}

/// The same move under a hidden ancestor damages nothing: the cascade reads inherited visibility, so the subtree owns no paint rows.
#[test]
fn reparenting_a_hidden_subtree_damages_nothing() {
    let build = |ui: &mut Ui, under_b: bool| reparent_fixture(ui, under_b, true);
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| build(ui, false));
    assert_eq!(
        rig.frame(|ui| build(ui, true)),
        None,
        "a subtree that paints nothing costs nothing to move",
    );
}

/// Inserting a shape at the front of a node's record stream damages only the new shape; shifted rows match by content and keep their relative order.
#[test]
fn front_insert_damages_only_the_new_shape() {
    const NEW_PROBE: Rect = Rect::new(150.0, 149.0, 2.0, 2.0);
    const OLD_PROBE: Rect = Rect::new(30.0, 19.0, 2.0, 2.0);
    let line = |ui: &mut Ui, y: f32| {
        ui.add_shape(
            Shape::line(Vec2::new(10.0, y), Vec2::new(70.0, y)),
            Stroke::new(BLUE, 2.0).with_cap(LineCap::Round),
        );
    };
    let build = |ui: &mut Ui, with_front: bool| {
        Canvas::new()
            .id(WidgetId::from_hash("canvas"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                if with_front {
                    ui.add_shape(
                        Shape::line(Vec2::new(140.0, 150.0), Vec2::new(170.0, 150.0)),
                        Stroke::new(RED, 2.0).with_cap(LineCap::Round),
                    );
                }
                line(ui, 20.0);
                line(ui, 30.0);
                line(ui, 40.0);
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| build(ui, false));
    let damage = rig.frame(|ui| build(ui, true));
    let region = Damage::expect_partial(damage);
    assert!(
        region.any_intersects(NEW_PROBE),
        "inserted shape must be damaged; region = {region:?}",
    );
    assert!(
        !region.any_intersects(OLD_PROBE),
        "shifted-but-identical rows must not re-damage; region = {region:?}",
    );
}

/// A hidden container and everything under it have empty paint spans, so none may enter the snapshot map. The child has its own chrome and `Visible`, separating the cascaded reading from its own; the visible sibling is the control.
#[test]
fn a_hidden_container_takes_no_snapshot() {
    let hidden = WidgetId::from_hash("hidden-box");
    let hidden_child = WidgetId::from_hash("hidden-child");
    let shown = WidgetId::from_hash("shown-box");
    let mut rig = Rig::cold(DISPLAY.physical_size());
    rig.frame(|ui| {
        Panel::hstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |ui| {
                Panel::hstack()
                    .id(hidden)
                    .visibility(Visibility::Hidden)
                    .show(ui, |ui| {
                        Block::new()
                            .id(hidden_child)
                            .size(20.0)
                            .chrome(Chrome::new(BLUE))
                            .show(ui);
                    });
                Block::new()
                    .id(shown)
                    .size(20.0)
                    .chrome(Chrome::new(RED))
                    .show(ui);
            });
    });
    assert!(
        rig.h.frames().damage().prev().contains_key(&shown),
        "a painting sibling is in the map, so the frame filled it",
    );
    assert!(
        !rig.h.frames().damage().prev().contains_key(&hidden),
        "a rowless container must not take a snapshot",
    );
    assert!(
        !rig.h.frames().damage().prev().contains_key(&hidden_child),
        "a `Visible` child under it is rowless for the same reason",
    );
}

/// A chromeless container that stops painting takes its painted descendants' pixels with it (the moved-subtree leg must evict them); showing it again repaints both.
#[test]
fn hiding_a_chromeless_container_evicts_its_painted_descendants() {
    const CHILD_PROBE: Rect = Rect::new(45.0, 45.0, 2.0, 2.0);
    const GRANDCHILD_PROBE: Rect = Rect::new(12.0, 12.0, 2.0, 2.0);
    let child = WidgetId::from_hash("child");
    let grandchild = WidgetId::from_hash("grandchild");
    let build = |ui: &mut Ui, vis: Visibility| {
        Panel::zstack()
            .id(WidgetId::from_hash("root"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("container"))
                    .visibility(vis)
                    .show(ui, |ui| {
                        Panel::zstack()
                            .id(child)
                            .size(50.0)
                            .chrome(Chrome::new(BLUE))
                            .show(ui, |ui| {
                                Block::new()
                                    .id(grandchild)
                                    .size(20.0)
                                    .chrome(Chrome::new(RED))
                                    .show(ui);
                            });
                    });
            });
    };
    for vis in [Visibility::Hidden, Visibility::Collapsed] {
        let mut rig = Rig::mono(DISPLAY.physical_size());
        rig.frame(|ui| build(ui, Visibility::Visible));
        let hide = Damage::expect_partial(rig.frame(|ui| build(ui, vis)));
        for (probe, what) in [(CHILD_PROBE, "child"), (GRANDCHILD_PROBE, "grandchild")] {
            assert!(
                hide.any_intersects(probe),
                "{vis:?}: the {what}'s old pixels must be damaged; region = {hide:?}",
            );
        }
        for (widget_id, what) in [(child, "child"), (grandchild, "grandchild")] {
            assert!(
                !rig.h.frames().damage().prev().contains_key(&widget_id),
                "{vis:?}: the {what} paints nothing now, so its snapshot must go",
            );
        }
        let show = Damage::expect_partial(rig.frame(|ui| build(ui, Visibility::Visible)));
        for (probe, what) in [(CHILD_PROBE, "child"), (GRANDCHILD_PROBE, "grandchild")] {
            assert!(
                show.any_intersects(probe),
                "{vis:?}: the {what}'s new pixels must be damaged; region = {show:?}",
            );
        }
    }
}

/// Reversing a deck of 200 equal cards at one rect costs one damage rect per card, not one per inverted pair (19 900).
#[test]
fn reversing_a_deck_pushes_one_rect_per_card() {
    const CARD: Rect = Rect::new(10.0, 10.0, 40.0, 40.0);
    let deck = |ui: &mut Ui, reversed: bool| {
        Canvas::new()
            .id(WidgetId::from_hash("deck"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                for i in 0..200u32 {
                    let card = if reversed { 199 - i } else { i };
                    canvas.at((CARD.min.x, CARD.min.y), |ui| {
                        Block::new()
                            .id(WidgetId::from_hash(("card", card)))
                            .size(CARD.size.w)
                            .chrome(Chrome::new(BLUE))
                            .show(ui)
                    });
                }
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| deck(ui, false));
    rig.frame(|ui| deck(ui, true));
    let raw = rig.h.frames().damage().raw_rects();
    assert_eq!(raw.len(), 199, "{raw:?}");
    assert!(raw.iter().all(|&r| r == CARD));
}
