//! Which backdrops a frame's damage reaches from below.

use std::num::NonZeroU32;
use std::time::Duration;

use glam::Vec2;

use crate::damage::tests::support::{BLUE, DISPLAY, RED, Rig};
use palantir_core::internals::{Plane, Ui};
use palantir_core::parts::{BackdropKey, BlurPlan};
use palantir_core::{
    ClipMode, Configure, Layer, Material, PaintAnimation, PaintCurve, Recording, Rect, RectShape,
    RgbaF32, Shape, SizeSpec, WidgetId,
};
use palantir_widgets::{Canvas, Panel};

/// σ of every backdrop here: at scale 1 it stays at full resolution, reaching its radius, 16 px.
const SIGMA: f32 = 4.0;

/// A backdrop's rect and the screen its footprint covers: grown by the reach and a pixel.
fn footprint(rect: Rect) -> Rect {
    rect.inflated(BlurPlan::new(SIGMA).reach() as f32 + 1.0)
}

#[derive(Clone, Copy, Debug)]
struct Scene {
    /// A square painted before the backdrops, if any, and its color.
    under: Option<(Rect, RgbaF32)>,
    /// The backdrops, each on its own canvas in paint order.
    backdrops: &'static [Rect],
    /// The color of a square painted on the first backdrop's canvas, after its backdrop.
    over: RgbaF32,
    /// A blinking square on the first backdrop's canvas, after its backdrop.
    blink: bool,
}

const UNDER: Rect = Rect::new(30.0, 30.0, 10.0, 10.0);
const BACKDROP: Rect = Rect::new(40.0, 40.0, 40.0, 40.0);
const OVER: Rect = Rect::new(50.0, 50.0, 10.0, 10.0);

impl Scene {
    fn record(self, ui: &mut Ui) {
        Panel::zstack()
            .id(WidgetId::from_hash("scene"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Canvas::new()
                    .id(WidgetId::from_hash("under"))
                    .size(SizeSpec::FILL)
                    .show(ui, |canvas| {
                        if let Some((rect, color)) = self.under {
                            canvas.ui().add_shape(Shape::rect().at(rect), color);
                        }
                    });
                for (i, &rect) in self.backdrops.iter().enumerate() {
                    Canvas::new()
                        .id(WidgetId::from_hash(("backdrop", i)))
                        .size(SizeSpec::FILL)
                        .show(ui, |canvas| {
                            let ui = canvas.ui();
                            ui.add_shape(Shape::rect().at(rect), Material::blur(SIGMA));
                            if i == 0 {
                                ui.add_shape(Shape::rect().at(OVER), self.over);
                                if self.blink
                                    && let Some(shape) = ui.add_shape(blink_shape(), RgbaF32::WHITE)
                                {
                                    shape.animate(blink());
                                }
                            }
                        });
                }
            });
    }
}

/// A caret-like square inside [`BACKDROP`]'s footprint, which [`blink`] turns on and off.
fn blink_shape() -> RectShape {
    Shape::rect().at(Rect::new(60.0, 60.0, 2.0, 10.0))
}

/// A square-wave alpha that flips every 500 ms.
fn blink() -> PaintAnimation {
    PaintAnimation::alpha(0.0, 1.0)
        .with_period(Duration::from_millis(1000))
        .with_steps(NonZeroU32::new(2).unwrap())
        .with_curve(PaintCurve::SQUARE)
}

/// The key of backdrop `i`: the first row of its chromeless canvas.
fn key(i: usize) -> BackdropKey {
    BackdropKey {
        owner: WidgetId::from_hash(("backdrop", i)),
        shape: 0,
    }
}

/// Two frames of `before` then `after`; the backdrops the second found stale, and its raw rects.
fn second(before: Scene, after: Scene) -> (Vec<BackdropKey>, Vec<Rect>) {
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| before.record(ui));
    rig.frame(|ui| after.record(ui));
    let dirty = (0..after.backdrops.len())
        .map(key)
        .filter(|&k| rig.h.frames().damage().dirty_backdrops().contains(k))
        .collect();
    (dirty, rig.h.frames().damage().raw_rects().to_vec())
}

const ONE: Scene = Scene {
    under: Some((UNDER, BLUE)),
    backdrops: &[BACKDROP],
    over: BLUE,
    blink: false,
};

/// A change painted before a backdrop, inside its footprint, makes it stale and damages its rect;
/// one after it, inside its rect, does not; one before it but outside its footprint does not.
#[test]
fn damage_before_a_backdrop_inside_its_footprint_makes_it_stale() {
    assert!(footprint(BACKDROP).intersects(UNDER));
    let (dirty, rects) = second(
        ONE,
        Scene {
            under: Some((UNDER, RED)),
            ..ONE
        },
    );
    assert_eq!(dirty, [key(0)]);
    assert!(
        rects.contains(&BACKDROP),
        "the backdrop's rect joins the damage"
    );

    let (dirty, rects) = second(ONE, Scene { over: RED, ..ONE });
    assert!(dirty.is_empty(), "a change above the backdrop leaves it");
    assert!(!rects.contains(&BACKDROP));

    let far = Rect::new(0.0, 0.0, 10.0, 10.0);
    assert!(!footprint(BACKDROP).intersects(far));
    let (dirty, _) = second(
        Scene {
            under: Some((far, BLUE)),
            ..ONE
        },
        Scene {
            under: Some((far, RED)),
            ..ONE
        },
    );
    assert!(dirty.is_empty(), "a change outside the footprint leaves it");
}

/// A widget removed from under a backdrop makes it stale: its rows no longer have a place.
#[test]
fn a_removed_widget_under_a_backdrop_makes_it_stale() {
    let (dirty, _) = second(ONE, Scene { under: None, ..ONE });
    assert_eq!(dirty, [key(0)]);
}

/// A backdrop over a backdrop: the lower one's stale rect lies in the upper one's footprint, so one
/// forward walk makes both stale, though the change is outside the upper footprint.
#[test]
fn stacked_backdrops_go_stale_in_one_walk() {
    const STACKED: &[Rect] = &[BACKDROP, Rect::new(70.0, 70.0, 30.0, 30.0)];
    let near = Rect::new(25.0, 25.0, 5.0, 5.0);
    assert!(footprint(BACKDROP).intersects(near));
    assert!(!footprint(STACKED[1]).intersects(near));
    let (dirty, _) = second(
        Scene {
            under: Some((near, BLUE)),
            backdrops: STACKED,
            ..ONE
        },
        Scene {
            under: Some((near, RED)),
            backdrops: STACKED,
            ..ONE
        },
    );
    assert_eq!(dirty, [key(0), key(1)]);
}

/// A caret-like blink after a backdrop, inside it, repaints without recording: the paint-only frame
/// damages the blink's rect and leaves the backdrop.
#[test]
fn a_blink_inside_a_backdrop_leaves_it() {
    let scene = Scene { blink: true, ..ONE };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(|ui| scene.record(ui));
    rig.h.advance(Duration::from_millis(600));
    let damage = rig.frame(|ui| scene.record(ui));
    assert!(damage.is_some(), "the blink flipped");
    assert!(!rig.h.frames().damage().dirty_backdrops().contains(key(0)));
}

/// A blink that a clip hides, painted before a backdrop, damages nothing when it flips and leaves
/// the backdrop, though the clip clamps its row to an empty rect that stays inside the footprint.
#[test]
fn a_clipped_blink_before_a_backdrop_leaves_it() {
    let record = |ui: &mut Ui| {
        Panel::zstack()
            .id(WidgetId::from_hash("scene"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Canvas::new()
                    .id(WidgetId::from_hash("clip"))
                    .size(20.0)
                    .clip(ClipMode::Rect)
                    .show(ui, |canvas| {
                        if let Some(shape) = canvas.ui().add_shape(blink_shape(), RgbaF32::WHITE) {
                            shape.animate(blink());
                        }
                    });
                Canvas::new()
                    .id(WidgetId::from_hash(("backdrop", 0)))
                    .size(SizeSpec::FILL)
                    .show(ui, |canvas| {
                        canvas
                            .ui()
                            .add_shape(Shape::rect().at(BACKDROP), Material::blur(SIGMA));
                    });
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(record);
    rig.h.advance(Duration::from_millis(600));
    let damage = rig.frame(record);
    assert_eq!(damage, None, "the hidden blink damages nothing");
    assert!(rig.h.frames().damage().raw_rects().is_empty());
    assert!(!rig.h.frames().damage().dirty_backdrops().contains(key(0)));
}

/// A row removed before a backdrop on its canvas, outside the backdrop's footprint, gives the
/// backdrop a new key, which no capture holds: the backdrop is stale and its rect joins the damage,
/// though the row matcher sees the same backdrop row. The frame after, which changes nothing,
/// leaves it.
#[test]
fn a_backdrop_whose_row_moves_is_stale() {
    let far = Rect::new(0.0, 0.0, 4.0, 4.0);
    assert!(!footprint(BACKDROP).intersects(far));
    let record = |lead: bool| {
        move |ui: &mut Ui| {
            Canvas::new()
                .id(WidgetId::from_hash("moved"))
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    if lead {
                        ui.add_shape(Shape::rect().at(far), BLUE);
                    }
                    ui.add_shape(Shape::rect().at(BACKDROP), Material::blur(SIGMA));
                });
        }
    };
    let moved = BackdropKey {
        owner: WidgetId::from_hash("moved"),
        shape: 0,
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(record(true));
    rig.frame(record(false));
    assert!(
        rig.h.frames().damage().dirty_backdrops().contains(moved),
        "moved"
    );
    assert!(rig.h.frames().damage().raw_rects().contains(&BACKDROP));
    rig.frame(record(false));
    assert!(
        !rig.h.frames().damage().dirty_backdrops().contains(moved),
        "still"
    );
}

/// The outer backdrop captures what the child canvas paints under it: a recolor of
/// the child's square, under the outer backdrop's footprint, stales the outer backdrop, which
/// paints after the square though its row comes first. The inner backdrop, painted before the
/// square, stays.
#[test]
fn a_child_canvas_change_under_a_later_ancestor_backdrop_stales_it() {
    const INNER: Rect = Rect::new(20.0, 20.0, 20.0, 20.0);
    const SQUARE: Rect = Rect::new(100.0, 100.0, 10.0, 10.0);
    const OUTER: Rect = Rect::new(90.0, 90.0, 40.0, 40.0);
    let record = |fill: RgbaF32| {
        move |ui: &mut Ui| {
            Canvas::new()
                .id(WidgetId::from_hash("outer"))
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    Canvas::new()
                        .id(WidgetId::from_hash("inner"))
                        .size(SizeSpec::FILL)
                        .show(ui, |canvas| {
                            let ui = canvas.ui();
                            ui.add_shape(Shape::rect().at(INNER), Material::blur(SIGMA));
                            ui.add_shape(Shape::rect().at(SQUARE), fill);
                        });
                    ui.add_shape(Shape::rect().at(OUTER), Material::blur(SIGMA));
                });
        }
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(record(BLUE));
    rig.frame(record(BLUE));
    let backdrops = &rig.h.ui().cascade().planes[Plane::MAIN].backdrops;
    let (inner, outer) = (backdrops[0].key, backdrops[1].key);
    rig.frame(record(RED));
    let dirty = rig.h.frames().damage().dirty_backdrops();
    assert!(
        dirty.contains(outer),
        "the square under the outer backdrop changed"
    );
    assert!(
        !dirty.contains(inner),
        "the inner backdrop paints before the square"
    );
}

/// A canvas paints a backdrop after a child canvas that paints its own backdrop: the outer backdrop
/// paints last, though its row comes before the child's rows. The walk meets the backdrops out of
/// position order and stays quiet on a frame that changes nothing.
#[test]
fn backdrops_out_of_row_order_walk_quietly() {
    const INNER: Rect = Rect::new(20.0, 20.0, 20.0, 20.0);
    const SQUARE: Rect = Rect::new(100.0, 100.0, 10.0, 10.0);
    const OUTER: Rect = Rect::new(90.0, 90.0, 40.0, 40.0);
    let record = |ui: &mut Ui| {
        Canvas::new()
            .id(WidgetId::from_hash("outer"))
            .size(SizeSpec::FILL)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                Canvas::new()
                    .id(WidgetId::from_hash("inner"))
                    .size(SizeSpec::FILL)
                    .show(ui, |canvas| {
                        let ui = canvas.ui();
                        ui.add_shape(Shape::rect().at(INNER), Material::blur(SIGMA));
                        ui.add_shape(Shape::rect().at(SQUARE), BLUE);
                    });
                ui.add_shape(Shape::rect().at(OUTER), Material::blur(SIGMA));
            });
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(record);
    let backdrops = &rig.h.ui().cascade().planes[Plane::MAIN].backdrops;
    let rows: Vec<u32> = backdrops.iter().map(|backdrop| backdrop.row).collect();
    assert_eq!(rows.len(), 2);
    assert!(
        rows[1] < rows[0],
        "the outer backdrop paints last at a lower row: {rows:?}"
    );
    let outer = backdrops[1].key;
    let inner = backdrops[0].key;

    rig.frame(record);
    assert!(
        !rig.h.frames().damage().dirty_backdrops().contains(outer),
        "still"
    );
    assert!(
        !rig.h.frames().damage().dirty_backdrops().contains(inner),
        "still"
    );
}

/// One node of a [`Stack`], painted in list order.
#[derive(Clone, Copy, Debug)]
enum Item {
    /// The canvas of the name, holding the items.
    Group(&'static str, &'static [Self]),
    /// A blue square, on a canvas of its own.
    Square(Rect),
    /// The backdrop of [`key`] 0, on a canvas of its own.
    Glass(Rect),
}

impl Item {
    fn record(self, ui: &mut Ui) {
        let canvas = |id| Canvas::new().id(id).size(SizeSpec::FILL);
        match self {
            Self::Group(name, items) => {
                canvas(WidgetId::from_hash(name)).show(ui, |canvas| {
                    for item in items {
                        item.record(canvas.ui());
                    }
                });
            }
            Self::Square(rect) => {
                canvas(WidgetId::from_hash("square")).show(ui, |canvas| {
                    canvas.ui().add_shape(Shape::rect().at(rect), BLUE);
                });
            }
            Self::Glass(rect) => {
                canvas(key(0).owner).show(ui, |canvas| {
                    canvas
                        .ui()
                        .add_shape(Shape::rect().at(rect), Material::blur(SIGMA));
                });
            }
        }
    }
}

/// How a frame records its items: as siblings under one canvas, or each as a popup root.
#[derive(Clone, Copy, Debug)]
enum Stack {
    Siblings,
    Roots,
}

/// Whether a frame of `after` past two of `before` finds the backdrop stale, and its raw rects.
fn restacked(stack: Stack, before: &[Item], after: &[Item]) -> (bool, Vec<Rect>) {
    let frame = |items: &[Item], ui: &mut Ui| match stack {
        Stack::Siblings => {
            Canvas::new()
                .id(WidgetId::from_hash("stack"))
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    for item in items {
                        item.record(canvas.ui());
                    }
                });
        }
        Stack::Roots => {
            for &item in items {
                ui.layer(Layer::Popup)
                    .at(Vec2::ZERO)
                    .show(|ui| item.record(ui));
            }
        }
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    for items in [before, before, after] {
        rig.frame(|ui| frame(items, ui));
    }
    let damage = rig.h.frames().damage();
    (
        damage.dirty_backdrops().contains(key(0)),
        damage.raw_rects().to_vec(),
    )
}

/// Paint that leaves from under a backdrop with the row order, or with its parent, has a place
/// above the backdrop now, and the capture holds it still: the backdrop is stale. So is one that
/// itself moves over or under paint that stays.
#[test]
fn paint_reordered_out_from_under_a_backdrop_makes_it_stale() {
    use Item::{Glass, Group, Square};
    const PAINT: Item = Square(OVER);
    const MOVED: Item = Square(Rect::new(140.0, 40.0, 10.0, 10.0));
    const GLASS: Item = Glass(BACKDROP);
    for (label, stack, before, after) in [
        (
            "two roots swap",
            Stack::Roots,
            &[PAINT, GLASS][..],
            &[GLASS, PAINT][..],
        ),
        (
            "siblings swap and one moves",
            Stack::Siblings,
            &[PAINT, GLASS],
            &[GLASS, MOVED],
        ),
        (
            "a block changes parent",
            Stack::Siblings,
            &[Group("low", &[PAINT]), GLASS, Group("high", &[])],
            &[Group("low", &[]), GLASS, Group("high", &[PAINT])],
        ),
        (
            "a block changes parent and moves",
            Stack::Siblings,
            &[Group("low", &[PAINT]), GLASS, Group("high", &[])],
            &[Group("low", &[]), GLASS, Group("high", &[MOVED])],
        ),
        (
            "the backdrop changes parent",
            Stack::Siblings,
            &[Group("low", &[]), PAINT, Group("high", &[GLASS])],
            &[Group("low", &[GLASS]), PAINT, Group("high", &[])],
        ),
    ] {
        assert!(restacked(stack, before, after).0, "{label}");
    }
}

/// The rows `[square, x, backdrop]` become `[w, v, backdrop, square]`: the backdrop keeps its row
/// and the square leaves from under it.
#[test]
fn a_row_moved_past_a_backdrop_of_its_node_makes_it_stale() {
    let far = |x: f32| Rect::new(x, 0.0, 4.0, 4.0);
    let owner = WidgetId::from_hash("rows");
    let record = |after: bool| {
        move |ui: &mut Ui| {
            Canvas::new()
                .id(owner)
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    if after {
                        ui.add_shape(Shape::rect().at(far(0.0)), RED);
                        ui.add_shape(Shape::rect().at(far(6.0)), RED);
                    } else {
                        ui.add_shape(Shape::rect().at(OVER), BLUE);
                        ui.add_shape(Shape::rect().at(far(12.0)), RED);
                    }
                    ui.add_shape(Shape::rect().at(BACKDROP), Material::blur(SIGMA));
                    if after {
                        ui.add_shape(Shape::rect().at(OVER), BLUE);
                    }
                });
        }
    };
    let mut rig = Rig::mono(DISPLAY.physical_size());
    rig.frame(record(false));
    rig.frame(record(true));
    let shape = BackdropKey { owner, shape: 2 };
    assert!(rig.h.frames().damage().dirty_backdrops().contains(shape));
}

/// A blur reads past its rect, so a swap with paint beside it, inside its reach, damages both; one
/// past the reach damages nothing. The square ends where the backdrop starts, so the two rects
/// share no area, and 18 px off it is outside the footprint, 16 of reach and 1.
#[test]
fn a_swap_inside_a_backdrops_reach_damages_both() {
    use Item::{Glass, Square};
    const GLASS: Item = Glass(BACKDROP);
    const NEAR: Item = Square(UNDER);
    const FAR: Item = Square(Rect::new(12.0, 40.0, 10.0, 10.0));
    for stack in [Stack::Roots, Stack::Siblings] {
        assert_eq!(
            restacked(stack, &[NEAR, GLASS], &[GLASS, NEAR]),
            (true, vec![UNDER, BACKDROP]),
            "{stack:?}"
        );
        let (stale, rects) = restacked(stack, &[GLASS, NEAR], &[NEAR, GLASS]);
        assert!(stale, "{stack:?}");
        assert_eq!(rects.last(), Some(&BACKDROP), "{stack:?}");
        for order in [[FAR, GLASS], [GLASS, FAR]] {
            let [first, second] = order;
            assert_eq!(
                restacked(stack, &order, &[second, first]),
                (false, Vec::new()),
                "{stack:?}"
            );
        }
    }
}

/// The rows of a canvas that shift take no capture along: each backdrop from the first of them on is
/// stale, one on the row another had too, though the matcher sees the same rows and damages nothing
/// of theirs. A backdrop below the shift stays, and one whose content is new goes stale when a row
/// that stays leaves from under its key.
#[test]
fn a_backdrop_past_a_shifted_row_of_its_node_is_stale() {
    const WIDE: Rect = Rect::new(30.0, 30.0, 60.0, 60.0);
    let owner = WidgetId::from_hash("rows");
    let far = |x: f32| (Rect::new(x, 0.0, 4.0, 4.0), false);
    let small = (BACKDROP, true);
    let wide = (WIDE, true);
    let square = (OVER, false);
    let stale_after = |before: &[(Rect, bool)], after: &[(Rect, bool)]| {
        let mut rig = Rig::mono(DISPLAY.physical_size());
        for rows in [before, before, after] {
            rig.frame(|ui| {
                Canvas::new()
                    .id(owner)
                    .size(SizeSpec::FILL)
                    .show(ui, |canvas| {
                        let ui = canvas.ui();
                        for &(at, glass) in rows {
                            let shape = Shape::rect().at(at);
                            if glass {
                                ui.add_shape(shape, Material::blur(SIGMA));
                            } else {
                                ui.add_shape(shape, BLUE);
                            }
                        }
                    });
            });
        }
        let damage = rig.h.frames().damage();
        let stale: Vec<u32> = (0..after.len() as u32)
            .filter(|&shape| {
                damage
                    .dirty_backdrops()
                    .contains(BackdropKey { owner, shape })
            })
            .collect();
        (stale, damage.raw_rects().to_vec())
    };

    let (stale, rects) = stale_after(&[small, square, wide], &[far(0.0), far(6.0), small]);
    assert_eq!(stale, [2]);
    assert!(rects.contains(&BACKDROP));

    let (stale, _) = stale_after(&[small, wide], &[far(0.0), small, wide]);
    assert_eq!(stale, [1, 2]);

    let (stale, _) = stale_after(&[small, far(0.0)], &[small, far(6.0), far(0.0)]);
    assert!(stale.is_empty(), "below the shift");

    let grown = (Rect::new(40.0, 40.0, 42.0, 40.0), true);
    let (stale, _) = stale_after(&[square, small], &[far(0.0), grown, square]);
    assert_eq!(stale, [1], "the square left from under row 1");

    let (stale, rects) = stale_after(&[small, wide], &[small, wide]);
    assert!(stale.is_empty());
    assert!(rects.is_empty());
}

/// Two backdrops after a child stand at one place in the marks' order, the first row past the
/// child's, and so do one after a child and the first of the next sibling: the lower one's stale
/// rect still counts as under the upper.
#[test]
fn a_stale_backdrop_stales_the_one_over_it_at_the_same_place() {
    const UPPER: Rect = Rect::new(70.0, 70.0, 30.0, 30.0);
    let near = Rect::new(25.0, 25.0, 5.0, 5.0);
    assert!(!footprint(UPPER).intersects(near));
    let canvas = |id| {
        Canvas::new()
            .id(WidgetId::from_hash(id))
            .size(SizeSpec::FILL)
    };
    for upper_beside in [false, true] {
        let mut rig = Rig::mono(DISPLAY.physical_size());
        for color in [BLUE, BLUE, RED] {
            rig.frame(|ui| {
                canvas("root").show(ui, |root| {
                    let ui = root.ui();
                    canvas("lower").show(ui, |lower| {
                        let ui = lower.ui();
                        canvas("child").show(ui, |canvas| {
                            canvas.ui().add_shape(Shape::rect().at(near), color);
                        });
                        ui.add_shape(Shape::rect().at(BACKDROP), Material::blur(SIGMA));
                        if !upper_beside {
                            ui.add_shape(Shape::rect().at(UPPER), Material::blur(SIGMA));
                        }
                    });
                    if upper_beside {
                        canvas("beside").show(ui, |canvas| {
                            canvas
                                .ui()
                                .add_shape(Shape::rect().at(UPPER), Material::blur(SIGMA));
                        });
                    }
                });
            });
        }
        let backdrops = &rig.h.ui().cascade().planes[Plane::MAIN].backdrops;
        assert_eq!(backdrops.len(), 2);
        assert_eq!(backdrops[0].paint_row, backdrops[1].paint_row);
        for backdrop in backdrops {
            assert!(
                rig.h
                    .frames()
                    .damage()
                    .dirty_backdrops()
                    .contains(backdrop.key),
                "{:?}, beside: {upper_beside}",
                backdrop.rect
            );
        }
    }
}
