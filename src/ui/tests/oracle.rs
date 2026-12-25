//! A scene driven through one mutation per frame, each retained result checked against a cold
//! one ([`Oracle`](crate::internals::oracle::Oracle)); one test per mutation.

use crate::damage::Damage;
use crate::host::harness::Harness;
use crate::image_registry::image_handle::ImageHandle;
use crate::internals::oracle::Oracle;
use crate::internals::seeded_rng::SeededRng;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::paint::stroke::Stroke;
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::shape::image_paint::ImagePaint;
use crate::shape::paint_animation::{PaintAnimation, PaintRepeat};
use crate::text::wrap::TextWrap;
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, grid::Grid, panel::Panel, text::Text};
use glam::{UVec2, Vec2};
use std::time::Duration;

const SURFACE: UVec2 = UVec2::new(480, 360);

#[derive(Clone, Copy, Debug)]
struct Knobs {
    fill: RgbaF32,
    label: &'static str,
    spin: bool,
    swap_roots: bool,
    fit_none: bool,
    nudge: f32,
    extra: bool,
    hidden: bool,
    nest_front: bool,
    front_shift: f32,
    dialog: bool,
}

impl Knobs {
    const BASE: Self = Self {
        fill: RgbaF32::srgb(0.2, 0.4, 0.8),
        label: "status: ok",
        spin: false,
        swap_roots: false,
        fit_none: false,
        nudge: 10.0,
        extra: false,
        hidden: false,
        nest_front: false,
        front_shift: 0.0,
        dialog: false,
    };
}

fn fill(c: RgbaF32) -> Chrome {
    Chrome::new(c)
}

fn scene(ui: &mut Ui, k: Knobs, picture: &ImageHandle) {
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .size(SizeSpec::FILL)
        .gap(4.0)
        .show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("swatch"))
                .size(40.0)
                .chrome(fill(k.fill))
                .show(ui);
            Text::new(k.label).id(WidgetId::from_hash("label")).show(ui);
            Panel::canvas()
                .id(WidgetId::from_hash("canvas"))
                .size((Sizing::fixed(200.0), Sizing::fixed(40.0)))
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("mover"))
                        .at((k.nudge, 5.0))
                        .size(20.0)
                        .chrome(fill(RgbaF32::srgb(0.9, 0.2, 0.2)))
                        .show(ui);
                });
            Panel::zstack()
                .id(WidgetId::from_hash("spinner"))
                .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                .show(ui, |ui| {
                    let line = Shape::line(Vec2::new(10.0, 20.0), Vec2::new(70.0, 20.0));
                    let stroke = Stroke::new(RgbaF32::WHITE, 2.0);
                    if k.spin {
                        if let Some(shape) = ui.add_shape(line, stroke) {
                            shape.animate(
                                PaintAnimation::turn(0.0, 1.0)
                                    .with_started_at(Duration::ZERO)
                                    .with_period(Duration::from_secs(4))
                                    .with_repeat(PaintRepeat::Forever),
                            );
                        }
                    } else {
                        ui.add_shape(line, stroke);
                    }
                });
            Panel::zstack()
                .id(WidgetId::from_hash("picture"))
                .size(40.0)
                .show(ui, |ui| {
                    let fit = if k.fit_none { Fit::Natural } else { Fit::Fill };
                    ui.add_shape(Shape::rect(), ImagePaint::new(picture.clone()).fit(fit));
                });
            if k.extra {
                Block::new()
                    .id(WidgetId::from_hash("extra"))
                    .size(30.0)
                    .chrome(fill(RgbaF32::srgb(0.3, 0.8, 0.3)))
                    .show(ui);
            }
            let mut maybe = Block::new()
                .id(WidgetId::from_hash("maybe-hidden"))
                .size(30.0)
                .chrome(fill(RgbaF32::srgb(0.8, 0.8, 0.3)));
            if k.hidden {
                maybe = maybe.hidden();
            }
            maybe.show(ui);
        });
    let order = if k.swap_roots {
        ["front", "back"]
    } else {
        ["back", "front"]
    };
    if k.nest_front {
        overlay(ui, "back", 0.0, |ui| {
            overlay(ui, "front", k.front_shift, |_| {});
        });
    } else {
        for name in order {
            let shift = if name == "front" { k.front_shift } else { 0.0 };
            overlay(ui, name, shift, |_| {});
        }
    }
    if k.dialog {
        ui.layer(Layer::Modal)
            .at(Vec2::new(40.0, 200.0))
            .show(|ui| {
                Block::new()
                    .id(WidgetId::from_hash("dialog"))
                    .size(80.0)
                    .chrome(fill(RgbaF32::srgb(0.4, 0.4, 0.4)))
                    .show(ui);
                ui.layer(Layer::Popup)
                    .at(Vec2::new(60.0, 220.0))
                    .show(|ui| {
                        Block::new()
                            .id(WidgetId::from_hash("dialog-popup"))
                            .size(50.0)
                            .chrome(fill(RgbaF32::srgb(0.9, 0.1, 0.6)))
                            .show(ui);
                    });
            });
    }
}

/// A 60 px popup block named `name` at (300 + `shift`, 40), with `body` recorded in its layer
/// scope after the block.
fn overlay(ui: &mut Ui, name: &'static str, shift: f32, body: impl FnOnce(&mut Ui)) {
    let color = if name == "front" {
        RgbaF32::srgb(1.0, 0.5, 0.0)
    } else {
        RgbaF32::srgb(0.0, 0.5, 1.0)
    };
    ui.layer(Layer::Popup)
        .at(Vec2::new(300.0 + shift, 40.0))
        .show(|ui| {
            Block::new()
                .id(WidgetId::from_hash(name))
                .size(60.0)
                .chrome(fill(color))
                .show(ui);
            body(ui);
        });
}

/// Run `script`, one knob set per frame, with every oracle after each; two primed frames warm the
/// baselines.
fn run(script: &[Knobs]) {
    let mut h = Harness::mono(SURFACE);
    let picture = h
        .ui()
        .load_image(&Image::from_srgba8(UVec2::new(100, 100), vec![200; 100 * 100 * 4]).unwrap())
        .expect("a 100x100 image loads");
    let mut oracle = Oracle::default();
    for knobs in [Knobs::BASE, Knobs::BASE].iter().chain(script) {
        let report = h.frame_recorded(|ui| scene(ui, *knobs, &picture));
        oracle.check_frame(&h, &report);
    }
}

#[test]
fn color_change() {
    run(&[Knobs {
        fill: RgbaF32::srgb(0.9, 0.9, 0.1),
        ..Knobs::BASE
    }]);
}

#[test]
fn text_change() {
    run(&[Knobs {
        label: "status: degraded since this morning",
        ..Knobs::BASE
    }]);
}

#[test]
fn move_in_canvas() {
    run(&[
        Knobs {
            nudge: 90.0,
            ..Knobs::BASE
        },
        Knobs {
            nudge: 30.0,
            ..Knobs::BASE
        },
    ]);
}

#[test]
fn add_and_remove_widget() {
    run(&[
        Knobs {
            extra: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
    ]);
}

#[test]
fn hide_and_show() {
    run(&[
        Knobs {
            hidden: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
    ]);
}

#[test]
fn shape_becomes_animated() {
    run(&[
        Knobs {
            spin: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
    ]);
}

/// A 100 px image in a 40 px node switches to `Fit::Natural` and back: damage covers the overflow
/// both ways.
#[test]
fn image_fit_overflows_its_node() {
    run(&[
        Knobs {
            fit_none: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
    ]);
}

#[test]
fn roots_swap_order() {
    run(&[
        Knobs {
            swap_roots: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
    ]);
}

#[test]
fn resize_between_frames() {
    let mut h = Harness::mono(SURFACE);
    let picture = h
        .ui()
        .load_image(&Image::from_srgba8(UVec2::new(100, 100), vec![200; 100 * 100 * 4]).unwrap())
        .expect("a 100x100 image loads");
    let mut oracle = Oracle::default();
    for surface in [
        SURFACE,
        SURFACE,
        UVec2::new(300, 360),
        UVec2::new(301, 200),
        SURFACE,
    ] {
        h.resize(surface);
        let report = h.frame_recorded(|ui| scene(ui, Knobs::BASE, &picture));
        oracle.check_frame(&h, &report);
    }
}

/// A subtree's inner rects follow from its offer too. In a row of 400, a Hug column holds a 250 px
/// block over a Fill row of two wrapping texts, beside a block of 100, 130 and 100 px: the column
/// stays 250 wide, but at an offer of 300 the row breaks `A` to 144 px and at 270 to 104, so `B`
/// stands at 144, 104 and 144, and each change repaints.
#[test]
fn an_offer_moves_what_is_inside_an_unmoved_box() {
    let (column, b) = (WidgetId::from_hash("column"), WidgetId::from_hash("b"));
    let mut h = Harness::mono(UVec2::new(400, 200));
    let mut oracle = Oracle::default();
    let mut frame = |side: f32| {
        let report = h.frame_recorded(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Panel::vstack().id(column).show(ui, |ui| {
                    Block::new().auto_id().size((250.0, 10.0)).show(ui);
                    let row = Panel::hstack().auto_id().size(SizeSpec::FILL_W);
                    row.show(ui, |ui| {
                        let text = |text| Text::new(text).text_wrap(TextWrap::Wrap);
                        text("aaaaaaaa bbbbbbbbb ccc").auto_id().show(ui);
                        text("aaaaaaaaaaaa bbbbbbbbb").id(b).show(ui);
                    });
                });
                Block::new().auto_id().size((side, 10.0)).show(ui);
            });
        });
        oracle.check_frame(&h, &report);
        assert_eq!(h.rect(column).unwrap().size.w, 250.0, "beside {side}");
        (h.rect(b).unwrap().min.x, report.plan.is_some())
    };
    frame(100.0);
    assert_eq!(frame(100.0), (144.0, false));
    assert_eq!(frame(130.0), (104.0, true));
    assert_eq!(frame(100.0), (144.0, true));
}

/// A Hug box holds from what its content takes, so a new label moves the class of each box around
/// it, whose own paint it leaves as it was: `a` to `bb` repaints the 16 px of the label alone, and
/// the 2 px a glyph's ink may pass it by.
#[test]
fn a_new_label_repaints_itself_alone() {
    let label = WidgetId::from_hash("label");
    let mut h = Harness::mono(UVec2::new(400, 200));
    let mut frame = |text: &'static str| {
        let report = h.frame_recorded(|ui| {
            let around = Panel::vstack().auto_id().padding(12.0).size(SizeSpec::FILL);
            around.chrome(fill(RgbaF32::BLACK)).show(ui, |ui| {
                let hug = Panel::vstack().auto_id().min_size((80.0, 40.0));
                hug.chrome(fill(RgbaF32::WHITE)).show(ui, |ui| {
                    Text::new(text).id(label).show(ui);
                });
            });
        });
        (h.rect(label).unwrap(), report.plan.map(|plan| plan.damage))
    };
    let _warm = [frame("a"), frame("a")];
    let (rect, damage) = frame("bb");
    assert_eq!((rect.min, rect.size.w), (Vec2::splat(12.0), 16.0));
    let Some(Damage::Partial(collapsed)) = damage else {
        panic!("{damage:?}");
    };
    let damage: Vec<Rect> = collapsed.region.iter_rects().collect();
    assert_eq!(damage.len(), 1, "{damage:?}");
    assert!(damage[0].contains_rect(rect), "{damage:?}");
    assert!(rect.inflated(2.0).contains_rect(damage[0]), "{damage:?}");
}

/// Trees of stacks, wrap rows, grids and wrapping text, each beside a block that takes two widths,
/// so a box that holds its rect under another offer holds what it kept inside it, in the mono face and
/// the bundled ones.
#[test]
fn random_trees_hold_under_two_offers() {
    fn node(ui: &mut Ui, rng: &mut SeededRng, depth: u32) {
        let id = WidgetId::from_hash(("node", rng.next()));
        let size = SizeSpec::new(
            [Sizing::HUG, Sizing::FILL][rng.below(2) as usize],
            Sizing::HUG,
        );
        let kind = if depth == 0 { 0 } else { rng.below(6) };
        let children = 1 + rng.below(3);
        let body = |ui: &mut Ui, rng: &mut SeededRng| {
            for _ in 0..children {
                node(ui, rng, depth - 1);
            }
        };
        match kind {
            0 => {
                let words = ["aaaa", "bbbbbbb", "cc", "ddddddddddd", "eeeee"];
                let count = 1 + rng.below(5) as usize;
                let wrap = [TextWrap::Wrap, TextWrap::Ellipsis][rng.below(2) as usize];
                let text = Text::new(words[..count].join(" ")).text_wrap(wrap);
                text.id(id).size(size).show(ui);
            }
            1 => {
                let block = Block::new().id(id).chrome(fill(RgbaF32::WHITE));
                block.size((f32::from(rng.within(5, 200)), 10.0)).show(ui);
            }
            2 => {
                let track = [Track::HUG, Track::FILL];
                let cols = [track[rng.below(2) as usize], track[rng.below(2) as usize]];
                let grid = Grid::new().cols(cols).rows([Track::HUG; 2]).id(id);
                grid.size(size).show(ui, |ui| {
                    for cell in 0..=children as u16 {
                        let panel = Panel::vstack().id(id.with(cell));
                        panel
                            .grid_cell((cell / 2, cell % 2))
                            .show(ui, |ui| node(ui, rng, depth - 1));
                    }
                });
            }
            _ => {
                let panel = match kind {
                    3 => Panel::wrap_hstack(),
                    4 => Panel::vstack(),
                    _ => Panel::hstack(),
                };
                let panel = panel.id(id).gap(3.0).size(size);
                panel.show(ui, |ui| body(ui, rng));
            }
        }
    }

    for face in ["mono", "bundled"] {
        let mut h = match face {
            "mono" => Harness::mono(SURFACE),
            _ => Harness::new(SURFACE),
        };
        let mut oracle = Oracle::default();
        let mut unmoved = 0;
        for seed in 1..=300_u64 {
            let [first, second] = {
                let mut rng = SeededRng::new(seed);
                [(); 2].map(|()| f32::from(rng.within(20, 300)))
            };
            let tree = WidgetId::from_hash("tree");
            let mut prev = None;
            for side in [first, second, first] {
                let report = h.frame_recorded(|ui| {
                    Panel::hstack().auto_id().show(ui, |ui| {
                        Panel::vstack().id(tree).show(ui, |ui| {
                            node(ui, &mut SeededRng::new(seed), 3);
                        });
                        Block::new().auto_id().size((side, 10.0)).show(ui);
                    });
                });
                oracle.check_frame(&h, &report);
                let rect = h.rect(tree);
                unmoved += u32::from(prev == Some(rect));
                prev = Some(rect);
            }
        }
        assert!(
            unmoved >= 100,
            "premise: {unmoved} {face} frames held the tree's rect"
        );
    }
}

/// A label cut in its middle can cut elsewhere at the same width, which repaints. In a row of 300
/// beside a block going from 210 to 150 px, a pixel a frame, each step offers the label another
/// width.
#[test]
fn a_label_cut_elsewhere_at_one_width_repaints() {
    let label = WidgetId::from_hash("label");
    let mut h = Harness::new(UVec2::new(300, 100));
    let mut prev = None;
    let mut recut = 0;
    for side in (150..=210).rev() {
        let report = h.frame_recorded(|ui| {
            let row = Panel::hstack().auto_id();
            row.size((Sizing::fixed(300.0), Sizing::HUG))
                .show(ui, |ui| {
                    let text = Text::new("integration_300s_L.xisf").id(label);
                    text.text_wrap(TextWrap::EllipsisMiddle).show(ui);
                    let block = Block::new().auto_id().chrome(fill(RgbaF32::WHITE));
                    block.size((side as f32, 10.0)).show(ui);
                });
        });
        let rect = h.rect(label).unwrap();
        let key = h.ui().plane_layout(Layer::Main).text_shapes[0].buffer_key();
        if let Some((prev_rect, prev_key)) = prev
            && prev_key != key
        {
            recut += u32::from(prev_rect == rect);
            let damage = match report.plan.map(|plan| plan.damage) {
                None => Vec::new(),
                Some(Damage::Full) => vec![h.ui().display().logical_rect()],
                Some(Damage::Partial(collapsed)) => collapsed.region.iter_rects().collect(),
            };
            assert!(
                damage.iter().any(|damage| damage.contains_rect(rect)),
                "beside {side}: {rect:?} outside {damage:?}"
            );
        }
        prev = Some((rect, key));
    }
    assert!(recut > 0, "premise: a cut moved at one width");
}

/// `front` moves from beside `back` into its body, one plane up, and back out: same content and
/// rects, so only the plane change tells the retained results apart.
#[test]
fn an_overlay_nests_inside_another_and_back() {
    let nested = Knobs {
        nest_front: true,
        ..Knobs::BASE
    };
    run(&[nested, Knobs::BASE, nested]);
}

#[test]
fn a_nested_overlay_moves() {
    let nested = Knobs {
        nest_front: true,
        ..Knobs::BASE
    };
    run(&[
        nested,
        Knobs {
            front_shift: 30.0,
            ..nested
        },
        nested,
    ]);
}

/// A dialog opens with a popup nested in it, which records on the plane above, and closes again.
#[test]
fn a_dialog_with_a_nested_popup_opens_and_closes() {
    run(&[
        Knobs {
            dialog: true,
            ..Knobs::BASE
        },
        Knobs::BASE,
        Knobs {
            dialog: true,
            ..Knobs::BASE
        },
    ]);
}

/// `front` paints under `back` as a sibling, then opens inside `back`, one plane up and over it:
/// the order of the overlap flips through the plane change alone, and the damage covers it.
#[test]
fn an_overlay_rises_a_plane_over_its_sibling() {
    run(&[
        Knobs {
            swap_roots: true,
            ..Knobs::BASE
        },
        Knobs {
            nest_front: true,
            ..Knobs::BASE
        },
        Knobs {
            swap_roots: true,
            ..Knobs::BASE
        },
    ]);
}
