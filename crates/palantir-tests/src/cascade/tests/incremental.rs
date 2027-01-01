//! The incremental walk against a full one, and the gates that bust reuse.

use glam::UVec2;
use glam::Vec2;

use palantir_core::internals::{CascadeCtx, CascadeInputHash, Ui};
use palantir_core::parts::Plane;
use palantir_core::suite_internals::INTER;
use palantir_core::{
    Chrome, ClipMode, Configure, Layer, LineCap, Recording, Rect, RgbaF32, Shape, Stroke,
    TranslateScale, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Canvas, Panel};

#[test]
fn cascade_input_hash_collapses_visual_zero_noise_of_lengths_alone() {
    use palantir_core::widget::domain::EPS;

    let hash = |transform, rect| {
        let prefix = CascadeCtx {
            transform,
            ..CascadeCtx::ROOT
        }
        .prefix();
        CascadeInputHash::finish(&prefix, rect, false)
    };
    let baseline = hash(TranslateScale::IDENTITY, Rect::ZERO);
    assert_eq!(
        baseline,
        hash(
            TranslateScale::from_translation(Vec2::splat(EPS * 0.5)),
            Rect::new(EPS * 0.5, -EPS * 0.5, EPS, -EPS),
        ),
    );
    assert_ne!(
        baseline,
        hash(
            TranslateScale::from_translation(Vec2::new(EPS * 2.0, 0.0)),
            Rect::ZERO,
        ),
    );
    assert_ne!(
        baseline,
        hash(TranslateScale::from_scale(1.0 + EPS * 0.5), Rect::ZERO),
        "a scale multiplies lengths of any size"
    );
}

#[test]
fn incremental_matches_full_across_cascade_input_classes() {
    use palantir_core::{Chrome, Visibility};
    use palantir_widgets::Block;

    fn colored_frame(ui: &mut Ui, color: RgbaF32) {
        Block::new()
            .id(WidgetId::from_hash("paint"))
            .size(50.0)
            .chrome(Chrome::new(color))
            .show(ui);
    }

    fn nested_paint(ui: &mut Ui, color: RgbaF32) {
        Canvas::new()
            .id(WidgetId::from_hash("paint-root"))
            .show(ui, |canvas| {
                Canvas::new()
                    .id(WidgetId::from_hash("paint-parent"))
                    .show(canvas.ui(), |canvas| colored_frame(canvas.ui(), color));
            });
    }

    fn reparented(ui: &mut Ui, nested: bool) {
        Canvas::new()
            .id(WidgetId::from_hash("reparent-root"))
            .size(100.0)
            .show(ui, |canvas| {
                let ui = canvas.ui();
                Canvas::new()
                    .id(WidgetId::from_hash("reparent-parent"))
                    .size(100.0)
                    .show(ui, |canvas| {
                        if nested {
                            colored_frame(canvas.ui(), RgbaF32::WHITE);
                        }
                    });
                if !nested {
                    colored_frame(ui, RgbaF32::WHITE);
                }
            });
    }

    fn shape_count(ui: &mut Ui, count: usize) {
        Canvas::new()
            .id(WidgetId::from_hash("shape-count"))
            .size(100.0)
            .show(ui, |canvas| {
                for idx in 0..count {
                    let offset = idx as f32 * 10.0;
                    canvas.ui().add_shape(
                        Shape::line(Vec2::splat(offset), Vec2::splat(offset + 20.0)),
                        Stroke::new(RgbaF32::WHITE, 2.0).with_cap(LineCap::Round),
                    );
                }
            });
    }

    fn transformed(ui: &mut Ui, transform: TranslateScale) {
        Canvas::new()
            .id(WidgetId::from_hash("transform"))
            .size(100.0)
            .transform(transform)
            .show(ui, |canvas| colored_frame(canvas.ui(), RgbaF32::WHITE));
    }

    fn clipped(ui: &mut Ui, clip: ClipMode) {
        Canvas::new()
            .id(WidgetId::from_hash("clip"))
            .size(100.0)
            .clip(clip)
            .show(ui, |canvas| {
                canvas.at((80.0, 0.0), |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("overflow"))
                        .size(50.0)
                        .show(ui)
                });
            });
    }

    fn visible(ui: &mut Ui, visibility: Visibility) {
        Block::new()
            .id(WidgetId::from_hash("visible"))
            .size(50.0)
            .visibility(visibility)
            .show(ui);
    }

    fn layered(ui: &mut Ui, layer: Layer) {
        ui.layer(layer).at(Vec2::splat(10.0)).show(|ui| {
            colored_frame(ui, RgbaF32::WHITE);
        });
    }

    fn ordered(ui: &mut Ui, swap: bool) {
        Panel::hstack()
            .id(WidgetId::from_hash("order"))
            .show(ui, |ui| {
                let paint = |ui: &mut Ui| colored_frame(ui, RgbaF32::srgb(0.2, 0.4, 0.8));
                let second = |ui: &mut Ui| {
                    Block::new()
                        .id(WidgetId::from_hash("second"))
                        .size(50.0)
                        .show(ui);
                };
                if swap {
                    second(ui);
                    paint(ui);
                } else {
                    paint(ui);
                    second(ui);
                }
            });
    }

    /// A popup holding a block, with a second popup nested in it, one plane up, at `x`.
    fn nested_overlay(ui: &mut Ui, x: f32, color: RgbaF32, nested: bool) {
        let inner = |ui: &mut Ui| {
            ui.layer(Layer::Popup)
                .at(Vec2::new(x, 10.0))
                .show(|ui| colored_frame(ui, color));
        };
        ui.layer(Layer::Popup).show(|ui| {
            Block::new()
                .id(WidgetId::from_hash("outer-overlay"))
                .size(80.0)
                .chrome(Chrome::new(RgbaF32::WHITE))
                .show(ui);
            if nested {
                inner(ui);
            }
        });
        if !nested {
            inner(ui);
        }
    }

    assert_incremental_case(
        "paint-only",
        |ui| colored_frame(ui, RgbaF32::srgb(0.2, 0.4, 0.8)),
        |ui| colored_frame(ui, RgbaF32::srgb(0.8, 0.2, 0.4)),
    );
    assert_incremental_case(
        "nested paint-only",
        |ui| nested_paint(ui, RgbaF32::srgb(0.2, 0.4, 0.8)),
        |ui| nested_paint(ui, RgbaF32::srgb(0.8, 0.2, 0.4)),
    );
    assert_incremental_case(
        "paint-row cardinality",
        |ui| shape_count(ui, 1),
        |ui| shape_count(ui, 2),
    );
    assert_incremental_case(
        "transform",
        |ui| transformed(ui, TranslateScale::IDENTITY),
        |ui| transformed(ui, TranslateScale::new(Vec2::new(20.0, 10.0), 1.5)),
    );
    assert_incremental_case(
        "clip",
        |ui| clipped(ui, ClipMode::None),
        |ui| clipped(ui, ClipMode::Rect),
    );
    assert_incremental_case(
        "visibility",
        |ui| visible(ui, Visibility::Visible),
        |ui| visible(ui, Visibility::Hidden),
    );
    assert_incremental_case(
        "reparent",
        |ui| reparented(ui, true),
        |ui| reparented(ui, false),
    );
    assert_incremental_case(
        "side-layer migration",
        |ui| layered(ui, Layer::Popup),
        |ui| layered(ui, Layer::Tooltip),
    );
    assert_incremental_case("reorder", |ui| ordered(ui, false), |ui| ordered(ui, true));

    let blue = RgbaF32::srgb(0.2, 0.4, 0.8);
    assert_incremental_case(
        "nested plane paint-only",
        |ui| nested_overlay(ui, 10.0, blue, true),
        |ui| nested_overlay(ui, 10.0, RgbaF32::srgb(0.8, 0.2, 0.4), true),
    );
    assert_incremental_case(
        "nested plane moves alone",
        |ui| nested_overlay(ui, 10.0, blue, true),
        |ui| nested_overlay(ui, 40.0, blue, true),
    );
    assert_incremental_case(
        "plane migration",
        |ui| nested_overlay(ui, 10.0, blue, false),
        |ui| nested_overlay(ui, 10.0, blue, true),
    );
}

#[test]
fn incremental_scroll_matches_full() {
    use palantir_widgets::{Block, Scroll};

    let build = |ui: &mut Ui| {
        Scroll::vertical()
            .id(WidgetId::from_hash("scroll"))
            .size((200.0, 100.0))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("scroll-content"))
                    .size((200.0, 300.0))
                    .show(ui);
            });
    };
    let mut h = Harness::mono(UVec2::splat(300));
    h.frame(build);
    h.command(|commands| {
        Scroll::set_offset(
            commands,
            WidgetId::from_hash("scroll"),
            Vec2::new(0.0, 40.0),
        );
    });
    let rebuilds = h.frames().cascade().counters.full_rebuilds();
    h.frame(build);

    assert_eq!(
        h.frames().cascade().counters.full_rebuilds(),
        rebuilds,
        "a scroll must refresh the cascade in place",
    );
    assert_cascades_match_full(h.ui(), "scroll");
}

/// A widget that adds a shape without moving goes straight to a repack of its plane's paint
/// arena: the incremental walk only discovers a changed row count mid-tree, after duplicating
/// work, and the structural tables hold, so nothing is rebuilt. Only the counters tell the paths
/// apart.
#[test]
fn adding_a_shape_skips_the_doomed_incremental_walk() {
    fn build(ui: &mut Ui, extra_shape: bool) {
        Panel::vstack()
            .id(WidgetId::from_hash("host"))
            .size(100.0)
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 10.0, 10.0)),
                    RgbaF32::WHITE,
                );
                if extra_shape {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(20.0, 0.0, 10.0, 10.0)),
                        RgbaF32::WHITE,
                    );
                }
            });
    }

    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| build(ui, false));
    let counters = |h: &mut Harness| {
        let counters = &h.frames().cascade().counters;
        [
            counters.abandoned_incrementals(),
            counters.full_rebuilds(),
            counters.repacks(),
        ]
    };
    let [abandoned, rebuilds, repacks] = counters(&mut h);

    h.frame(|ui| build(ui, true));
    assert_eq!(
        counters(&mut h),
        [abandoned, rebuilds, repacks + 1],
        "a row-count change must be caught by `CascadeEngine::refresh` and repack the one plane",
    );

    let rows = h.ui().cascade().planes[Plane::MAIN]
        .paint_arena
        .node_spans
        .iter()
        .map(|span| span.len)
        .max()
        .expect("nodes recorded");
    assert_eq!(rows, 2, "the rebuilt cascade must carry both shape rows");
}

/// A shape that moves to another node leaves the plane's counts equal, so the patch runs and meets
/// a node with a row too few or too many. It gives up, and the repacked rows are a fresh cascade's.
#[test]
fn a_moving_row_repacks_the_plane_in_both_directions() {
    fn record(ui: &mut Ui, owner: usize) {
        for slot in 0..2 {
            Canvas::new().id_salt(slot).size(80.0).show(ui, |canvas| {
                let ui = canvas.ui();
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
                    RgbaF32::WHITE,
                );
                if slot == owner {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(8.0, 8.0, 8.0, 8.0)),
                        RgbaF32::BLACK,
                    );
                }
            });
        }
    }

    let mut h = Harness::mono(UVec2::splat(200));
    h.frame(|ui| record(ui, 0));
    let initial = h.frames().cascade().counters.abandoned_incrementals();
    for (owner, added) in [(1, 1), (0, 2)] {
        h.frame(|ui| record(ui, owner));
        assert_eq!(
            h.frames().cascade().counters.abandoned_incrementals(),
            initial + added
        );
        assert_cascades_match_full(h.ui(), "a paint row changed owners");
    }
}

/// Every cascade input moves the key and takes the path its kind calls for. An equal key keeps
/// last frame's `Cascade`; a key equal in structure refreshes in place. Both fail silently. The
/// control case keeps this from passing vacuously.
#[test]
fn every_cascade_input_moves_the_key_and_takes_its_path() {
    #[derive(Clone, Copy, Debug)]
    struct Scene {
        size: f32,
        transformed: bool,
        disabled: bool,
        tab_idx: i16,
        /// The layer a root inside a modal asks for: `Modal` records on the plane one above the
        /// modal's, `Tooltip` on a plane of its own layer.
        nested: Layer,
    }
    const BASE: Scene = Scene {
        size: 100.0,
        transformed: false,
        disabled: false,
        tab_idx: 0,
        nested: Layer::Modal,
    };
    fn scene(ui: &mut Ui, s: Scene) {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .transform(if s.transformed {
                TranslateScale::from_translation(Vec2::new(7.0, 0.0))
            } else {
                TranslateScale::IDENTITY
            })
            .show(ui, |ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("body"))
                    .size((s.size, 40.0))
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
                    .focusable(true)
                    .tab_idx(s.tab_idx)
                    .disabled(s.disabled)
                    .show(ui, |_| {});
            });
        ui.layer(Layer::Modal).show(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("modal"))
                .show(ui, |ui| {
                    ui.layer(s.nested).show(|ui| {
                        Panel::vstack()
                            .id(WidgetId::from_hash("nested"))
                            .size(20.0)
                            .show(ui, |_| {});
                    });
                });
        });
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Path {
        /// A structural table changed: everything is rebuilt.
        Rebuild,
        /// The structural tables hold, but what the walk cannot foresee moved: every node is
        /// walked again and the paint arenas laid out afresh.
        Repack,
        /// Only geometry or paint changed: rows are rewritten in place.
        Refresh,
    }
    /// `(label, the path it must take, mutation applied to the base scene)`.
    type Mutation = (&'static str, Path, fn(&mut Harness));
    const RESIZED: Scene = Scene {
        size: 120.0,
        ..BASE
    };
    const TRANSFORMED: Scene = Scene {
        transformed: true,
        ..BASE
    };
    const DISABLED: Scene = Scene {
        disabled: true,
        ..BASE
    };
    const TAB_INDEXED: Scene = Scene { tab_idx: 3, ..BASE };
    const RE_LAYERED: Scene = Scene {
        nested: Layer::Tooltip,
        ..BASE
    };
    let mutations: &[Mutation] = &[
        ("resized child", Path::Refresh, |h| {
            h.frame(|ui| scene(ui, RESIZED));
        }),
        ("root transform", Path::Refresh, |h| {
            h.frame(|ui| scene(ui, TRANSFORMED));
        }),
        ("surface resize", Path::Refresh, |h| {
            h.resize(UVec2::new(260, 200));
            h.frame(|ui| scene(ui, BASE));
        }),
        ("disabled", Path::Rebuild, |h| {
            h.frame(|ui| scene(ui, DISABLED));
        }),
        ("tab index", Path::Rebuild, |h| {
            h.frame(|ui| scene(ui, TAB_INDEXED));
        }),
        ("root plane", Path::Rebuild, |h| {
            h.frame(|ui| scene(ui, RE_LAYERED));
        }),
        ("font load", Path::Repack, |h| {
            h.assets()
                .load_font(INTER)
                .expect("the bundled Inter loads");
            h.frame(|ui| scene(ui, BASE));
        }),
    ];

    for &(label, path, mutate) in mutations {
        let mut h = Harness::mono(UVec2::new(200, 200));
        h.frame(|ui| scene(ui, BASE));
        let base_key = h.ui().cascade().key;
        let rebuilds = h.frames().cascade().counters.full_rebuilds();
        let repacks = h.frames().cascade().counters.repacks();
        let abandoned = h.frames().cascade().counters.abandoned_incrementals();

        mutate(&mut h);

        assert_ne!(
            base_key,
            h.ui().cascade().key,
            "`{label}` left the key unmoved — the frame would reuse a stale cascade",
        );
        let counters = &h.frames().cascade().counters;
        let taken = if counters.full_rebuilds() > rebuilds {
            Path::Rebuild
        } else if counters.repacks() > repacks {
            Path::Repack
        } else {
            Path::Refresh
        };
        assert_eq!(taken, path, "`{label}` took the wrong path");
        assert_eq!(
            counters.abandoned_incrementals(),
            abandoned,
            "`{label}` should be caught by `CascadeEngine::refresh`, not discovered mid-walk",
        );
        assert_cascades_match_full(h.ui(), label);
    }

    let mut h = Harness::mono(UVec2::new(200, 200));
    h.frame(|ui| scene(ui, BASE));
    let base_key = h.ui().cascade().key;
    let rebuilds = h.frames().cascade().counters.full_rebuilds();
    h.frame(|ui| scene(ui, BASE));
    assert_eq!(
        base_key,
        h.ui().cascade().key,
        "an unchanged frame must keep its key",
    );
    assert!(
        !h.frames().cascade().counters.ran(),
        "an unchanged key skips"
    );
    assert_eq!(
        h.frames().cascade().counters.full_rebuilds(),
        rebuilds,
        "an unchanged frame must not rebuild",
    );
}

/// A refresh recomputes exactly the nodes whose inputs moved. Two sibling
/// canvases of three blocks under a fixed root:
/// - Transforming `a` moves no rect: viewport, root, `a` and its 3 blocks
///   recompute (6); `b` is skipped.
/// - Growing `a0` moves a rect: all are visited but only viewport, root, `a`
///   and `a0` recompute (4).
#[test]
fn refresh_recomputes_only_what_moved() {
    use palantir_widgets::Block;

    fn scene(ui: &mut Ui, transformed: bool, a0_size: f32) {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .size(200.0)
            .show(ui, |ui| {
                for name in ["a", "b"] {
                    let transform = if transformed && name == "a" {
                        TranslateScale::from_translation(Vec2::new(5.0, 3.0))
                    } else {
                        TranslateScale::IDENTITY
                    };
                    Canvas::new()
                        .id(WidgetId::from_hash(name))
                        .size(100.0)
                        .transform(transform)
                        .show(ui, |canvas| {
                            for k in 0..3u8 {
                                let size = if name == "a" && k == 0 { a0_size } else { 10.0 };
                                canvas.at((f32::from(k) * 30.0, 0.0), |ui| {
                                    Block::new()
                                        .id_salt((name, k))
                                        .size(size)
                                        .chrome(Chrome::new(RgbaF32::WHITE))
                                        .show(ui)
                                });
                            }
                        });
                }
            });
    }

    for (label, transformed, a0_size, refreshed) in
        [("transform", true, 10.0, 6), ("resize", false, 20.0, 4)]
    {
        let mut h = Harness::mono(UVec2::splat(300));
        h.frame(|ui| scene(ui, false, 10.0));
        let rebuilds = h.frames().cascade().counters.full_rebuilds();
        let before = h.frames().cascade().counters.refreshed_nodes();

        h.frame(|ui| scene(ui, transformed, a0_size));

        assert_eq!(
            h.frames().cascade().counters.full_rebuilds(),
            rebuilds,
            "{label}: rebuilt",
        );
        assert_eq!(
            h.frames().cascade().counters.refreshed_nodes() - before,
            refreshed,
            "{label}: recomputed nodes",
        );
        assert_cascades_match_full(h.ui(), label);
    }
}

fn assert_cascades_match_full(ui: &Ui, label: &str) {
    use palantir_core::parts::{Cascade, CascadeEngine, CascadeSource};

    let mut full = Cascade::default();
    CascadeEngine::default().run_full(
        CascadeSource {
            forest: ui.forest(),
            layout: ui.layout(),
            display: ui.display(),
            font_epoch: ui.font_epoch(),
        },
        &mut full,
    );
    ui.cascade().assert_same_as(&full, ui.forest(), label);
    assert_eq!(
        *ui.cascade().by_id(),
        ui.forest().ids.last_frame(),
        "{label}: id lookup"
    );
}

fn assert_incremental_case(label: &str, base: impl Fn(&mut Ui), changed: impl Fn(&mut Ui)) {
    let mut h = Harness::mono(UVec2::splat(300));
    h.frame(base);
    h.frame(changed);
    assert_cascades_match_full(h.ui(), label);
}
