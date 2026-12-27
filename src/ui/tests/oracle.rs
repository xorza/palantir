//! Scenes driven through a mutation per frame, each retained result checked against a cold one
//! ([`Oracle`](crate::internals::oracle::Oracle)).

use glam::{UVec2, Vec2};

use crate::damage::Damage;
use crate::host::harness::Harness;
use crate::host::harness::harness_builder::HarnessDepth;
use crate::internals::oracle::Oracle;
use crate::internals::oracle_scene::{self, Knobs, SCRIPTS, SURFACE};
use crate::internals::recorded_app;
use crate::internals::seeded_rng::SeededRng;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::stroke::Stroke;
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::text::wrap::TextWrap;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, grid::Grid, panel::Panel, text::Text};

fn fill(c: RgbaF32) -> Chrome {
    Chrome::new(c)
}

#[test]
fn every_script_holds_after_each_frame() {
    for script in SCRIPTS {
        let mut h = Harness::mono(SURFACE);
        let picture = oracle_scene::picture(&mut h.assets());
        let mut oracle = Oracle::default();
        let frames = [Knobs::BASE; 2].iter().chain(script.steps).enumerate();
        for (frame, knobs) in frames {
            h.set_time(knobs.at);
            let label = format!("{} frame {frame}", script.name);
            oracle.step(
                &mut h,
                &label,
                &mut recorded_app(|ui: &mut Ui| {
                    oracle_scene::record(ui, *knobs, &picture);
                }),
            );
        }
    }
}

#[test]
fn resize_between_frames() {
    let mut h = Harness::mono(SURFACE);
    let picture = oracle_scene::picture(&mut h.assets());
    let mut oracle = Oracle::default();
    for surface in [
        SURFACE,
        SURFACE,
        UVec2::new(200, 300),
        UVec2::new(201, 170),
        SURFACE,
    ] {
        h.resize(surface);
        oracle.step(
            &mut h,
            &format!("at {surface}"),
            &mut recorded_app(|ui: &mut Ui| {
                oracle_scene::record(ui, Knobs::BASE, &picture);
            }),
        );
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
        oracle.check_frame(&h, &report, &format!("beside {side}"));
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
                let grid = Grid::new().cols(&cols).rows(&[Track::HUG; 2]).id(id);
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
                oracle.check_frame(&h, &report, &format!("{face} seed {seed} beside {side}"));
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

/// Content 50,000 px out follows a scale a hair off 1: `50000 · 1.00008 − 50000 = 4`, from no
/// transform's scale and from another's. Its screen rect and what a pointer finds move with it.
#[test]
fn a_hair_of_zoom_moves_far_content() {
    let block = WidgetId::from_hash("far-block");
    let mut h = Harness::mono(SURFACE);
    let mut oracle = Oracle::default();
    for (zoom, x) in [(1.0, 0.0), (1.0, 0.0), (1.00008, 4.0), (1.00016, 8.0)] {
        oracle.step(
            &mut h,
            &format!("zoom {zoom}"),
            &mut recorded_app(|ui: &mut Ui| {
                Panel::canvas()
                    .id(WidgetId::from_hash("far"))
                    .size(SizeSpec::FILL)
                    .transform(TranslateScale::new(Vec2::new(-50_000.0, 0.0), zoom))
                    .show(ui, |ui| {
                        Block::new()
                            .id(block)
                            .at((50_000.0, 0.0))
                            .size(20.0)
                            .chrome(fill(RgbaF32::WHITE))
                            .show(ui);
                    });
            }),
        );
        let rect = h.rect(block).unwrap();
        // One step of an f32 at 50,000 is 1/256.
        assert!((rect.min.x - x).abs() <= 1.0 / 128.0, "{zoom}: {rect:?}");
    }
}

/// A scale past what an `f32` holds once pivoted leaves the frame and its draw list standing.
#[test]
fn a_huge_scale_holds_the_frame() {
    let mut h = Harness::builder(SURFACE)
        .mono()
        .depth(HarnessDepth::Compose)
        .build();
    let mut oracle = Oracle::default();
    for scale in [1.0, 1e37, f32::MAX, 1.0] {
        oracle.step(
            &mut h,
            &format!("scale {scale}"),
            &mut recorded_app(|ui: &mut Ui| {
                let canvas = Panel::canvas().auto_id().size(SizeSpec::FILL);
                canvas
                    .padding(10.0)
                    .transform(TranslateScale::from_scale(scale))
                    .show(ui, |ui| {
                        let inner = Panel::canvas().auto_id().at((30.0, 5.0)).size(50.0);
                        inner
                            .transform(TranslateScale::from_scale(scale))
                            .show(ui, |ui| {
                                Text::new("far").auto_id().show(ui);
                                let block = Block::new().auto_id().at((5.0, 7.0)).size(20.0);
                                block.chrome(fill(RgbaF32::WHITE)).show(ui);
                            });
                    });
            }),
        );
    }
}

/// A point moves under a fit that scales it: a line across 4e-5, the owner's 100 px, whose middle
/// point goes from 2e-5 to 3e-5, 50 to 75 px, damages its node.
#[test]
fn a_fitted_point_that_moves_a_hair_repaints() {
    let node = WidgetId::from_hash("fitted");
    let mut h = Harness::mono(SURFACE);
    let mut oracle = Oracle::default();
    let mut frame = |x: f32| {
        let report = h.frame_recorded(|ui| {
            Panel::canvas().id(node).size(100.0).show(ui, |ui| {
                let points = [Vec2::ZERO, Vec2::new(x, 1e-5), Vec2::new(4e-5, 0.0)];
                let shape = Shape::polyline(&points).fit(Fit::Fill);
                ui.add_shape(shape, Stroke::new(RgbaF32::WHITE, 2.0));
            });
        });
        oracle.check_frame(&h, &report, &format!("at {x}"));
        report.plan.map(|plan| plan.damage)
    };
    let _warm = [frame(2e-5), frame(2e-5)];
    let Some(Damage::Partial(collapsed)) = frame(3e-5) else {
        panic!("the moved point repaints its node");
    };
    let damage: Vec<Rect> = collapsed.region.iter_rects().collect();
    assert_eq!(damage.len(), 1, "{damage:?}");
    assert!(
        damage[0].contains_rect(Rect::new(0.0, 0.0, 100.0, 100.0)),
        "{damage:?}"
    );
}
