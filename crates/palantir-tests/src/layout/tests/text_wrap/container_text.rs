//! Text owned by a container rather than a leaf: paint-only, ordered, and
//! cached alongside its children.

use crate::layout::tests::support::PARAGRAPH;
use glam::UVec2;

use palantir_core::internals::Ui;
use palantir_core::parts::NodeId;
use palantir_core::{
    Align, Configure, GlyphFont, Layer, RgbaF32, Shape, Size, SizeSpec, TextWrap, Visibility,
};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_widgets::{Block, Panel, Text};

#[test]
fn container_text_is_paint_only_and_wraps_to_final_inner_width() {
    let mut h = Harness::new(UVec2::new(400, 400));
    let scene = h.frame_value(build_wrapping_container_text);
    let layout = h.ui().plane_layout(Layer::Main);
    assert_eq!(layout.runs.len(), 1);
    let container_rect = layout.rect[scene.container.idx()];
    let child_rect = layout.rect[scene.child.idx()];

    assert_eq!(child_rect.size, Size::new(80.0, 20.0));
    assert_eq!(container_rect.size, Size::new(100.0, 40.0));

    let shaped = layout.runs[0].expect("the container's text is shaped");
    assert_eq!(shaped.extent.size, Size::new(73.0, 80.0));

    let draw_keys: Vec<_> = h
        .encode_paint()
        .calls
        .iter()
        .filter_map(|command| match command {
            PaintCall::Text(payload, _) => Some(payload.text.key),
            _ => None,
        })
        .collect();
    assert_eq!(draw_keys, [shaped.buffer_key()]);
    let leaf = h.frame_value(|ui| Text::new("leaf-only").show(ui).node(ui));
    assert_eq!(h.ui().plane_layout(Layer::Main).runs.len(), 1);
    assert_eq!(h.ui().node_texts(Layer::Main, leaf).len(), 1);
}

/// A container of a measure-hit subtree arranged at the width its runs were shaped at copies them
/// forward; arranged at another width, it shapes them again. At 400 the paragraph keeps one line;
/// at 150 it wraps, so the second shape is taller.
#[test]
fn container_text_replays_at_its_width_and_reshapes_at_another() {
    let mut h = Harness::new(UVec2::new(400, 400));
    let build = |ui: &mut Ui| {
        Panel::vstack()
            .id_salt("fill-container-text")
            .size(SizeSpec::FILL_W)
            .padding(10.0)
            .show(ui, |ui| {
                DirectText::PARAGRAPH.add(ui);
                Block::new()
                    .id_salt("fill-container-child")
                    .size(20.0)
                    .show(ui);
            })
            .response
            .node(ui)
    };
    let run_of = |h: &Harness, node: NodeId| {
        let texts = h.ui().node_texts(Layer::Main, node);
        let [shaped] = texts[..] else {
            panic!("the container owns one run, not {texts:?}");
        };
        (shaped.extent.size, shaped.buffer_key())
    };
    let replays = |h: &mut Harness| {
        h.frames()
            .layout()
            .scratch
            .counters
            .arrange_replays()
            .container_text
    };
    let node = h.frame_value(build);
    let first = run_of(&h, node);

    h.frames_mut().layout_mut().forget_last_run();
    let node = h.frame_value(build);
    assert_eq!(replays(&mut h), 1, "the same width replays the run");
    assert_eq!(run_of(&h, node), first);

    h.resize(UVec2::new(150, 400));
    let node = h.frame_value(build);
    assert_eq!(replays(&mut h), 0, "another width shapes the run again");
    let (narrow, _) = run_of(&h, node);
    assert!(
        narrow.h > first.0.h,
        "the narrow run wraps: {narrow:?} vs {:?}",
        first.0
    );
}

/// A container under a hidden ancestor shapes no runs, yet its subtree measures and is cached;
/// once the ancestor shows, the subtree hits the cache at the same width, and the container
/// shapes its run rather than replaying the none it had.
#[test]
fn container_text_under_a_shown_ancestor_shapes_what_it_did_not_replay() {
    let mut h = Harness::new(UVec2::new(400, 400));
    let build = |visibility: Visibility| {
        move |ui: &mut Ui| {
            let mut inner = None;
            Panel::vstack()
                .id_salt("hiding-ancestor")
                .visibility(visibility)
                .show(ui, |ui| {
                    inner = Some(
                        Panel::vstack()
                            .id_salt("shown-container")
                            .padding(10.0)
                            .show(ui, |ui| {
                                DirectText::PARAGRAPH.add(ui);
                                Block::new().id_salt("shown-child").size(20.0).show(ui);
                            })
                            .response
                            .node(ui),
                    );
                });
            inner.unwrap()
        }
    };
    let _ = h.frame_value(build(Visibility::Hidden));
    assert!(matches!(h.ui().plane_layout(Layer::Main).runs[..], [None]));
    let node = h.frame_value(build(Visibility::Visible));
    let container = h.ui().tree(Layer::Main).cur.nodes.widget_id()[node.idx()];
    assert!(
        h.frames().layout().cache_hits().contains(&container),
        "fixture: the container's subtree hits the cache"
    );
    assert_eq!(
        h.ui().node_texts(Layer::Main, node).len(),
        1,
        "the shown container shapes its run"
    );
}

/// A container hidden while its width changes shapes nothing, and its subtree is put back with the
/// run of the old width; shown again at the new width, it shapes the run and does not take that one
/// for its own.
#[test]
fn container_text_hidden_through_a_resize_is_shaped_when_shown() {
    let build = |visibility: Visibility| {
        move |ui: &mut Ui| {
            Panel::vstack()
                .id_salt("hiding-ancestor")
                .size(SizeSpec::FILL_W)
                .visibility(visibility)
                .show(ui, |ui| {
                    Panel::vstack()
                        .id_salt("resized-container")
                        .size(SizeSpec::FILL_W)
                        .show(ui, |ui| {
                            DirectText::PARAGRAPH.add(ui);
                            Block::new().id_salt("resized-child").size(20.0).show(ui);
                        })
                        .response
                        .node(ui)
                })
                .inner
        }
    };
    let extent = |h: &Harness, node: NodeId| h.ui().node_texts(Layer::Main, node)[0].extent.size;
    let mut h = Harness::new(UVec2::new(400, 400));
    let node = h.frame_value(build(Visibility::Visible));
    let wide = extent(&h, node);
    h.resize(UVec2::new(150, 400));
    for visibility in [Visibility::Hidden, Visibility::Visible] {
        let node = h.frame_value(build(visibility));
        let container = h.ui().tree(Layer::Main).cur.nodes.widget_id()[node.idx()];
        assert!(
            h.frames().layout().cache_hits().contains(&container),
            "fixture: the container's subtree hits the cache, {visibility:?}"
        );
    }
    let mut cold = Harness::new(UVec2::new(150, 400));
    let cold_node = cold.frame_value(build(Visibility::Visible));
    let narrow = extent(&cold, cold_node);
    assert!(narrow.h > wide.h, "fixture: {narrow:?} wraps, {wide:?}");
    assert_eq!(extent(&h, node), narrow);
}

#[test]
fn container_text_visibility_distinguishes_hidden_from_collapsed() {
    let surface = UVec2::new(400, 400);
    let mut h = Harness::new(surface);
    let hidden_node =
        h.frame_value(|ui| build_container_text_with_visibility(ui, Visibility::Hidden));
    let hidden_layout = h.ui().plane_layout(Layer::Main);
    assert_eq!(
        hidden_layout.rect[hidden_node.idx()].size,
        Size::new(100.0, 100.0),
    );
    assert!(matches!(hidden_layout.runs[..], [None]));

    let collapsed_node =
        h.frame_value(|ui| build_container_text_with_visibility(ui, Visibility::Collapsed));
    let collapsed_layout = h.ui().plane_layout(Layer::Main);
    assert_eq!(collapsed_layout.rect[collapsed_node.idx()].size, Size::ZERO);
    assert!(matches!(collapsed_layout.runs[..], [None]));

    let visible_node =
        h.frame_value(|ui| build_container_text_with_visibility(ui, Visibility::Visible));
    let visible_layout = h.ui().plane_layout(Layer::Main);
    assert_eq!(
        visible_layout.rect[visible_node.idx()].size,
        Size::new(100.0, 100.0),
    );
    let [Some(shaped)] = visible_layout.runs[..] else {
        panic!("one run, shaped: {:?}", visible_layout.runs);
    };
    assert_eq!(shaped.extent.size, Size::new(73.0, 80.0));

    // The same two states one level up: a `Visible` owner under them
    // shapes nothing either, because the worklist carries the cascade.
    for (ancestor, owner_size) in [
        (Visibility::Hidden, Size::new(100.0, 100.0)),
        (Visibility::Collapsed, Size::ZERO),
    ] {
        let owner = h.frame_value(|ui| {
            Panel::vstack()
                .id_salt("container-text-ancestor")
                .size(200.0)
                .visibility(ancestor)
                .show(ui, |ui| {
                    build_container_text_with_visibility(ui, Visibility::Visible)
                })
                .inner
        });
        let layout = h.ui().plane_layout(Layer::Main);
        assert_eq!(
            layout.rect[owner.idx()].size,
            owner_size,
            "{ancestor:?} ancestor decides whether the owner keeps a slot",
        );
        assert!(
            matches!(layout.runs[..], [None]),
            "a {ancestor:?} ancestor leaves the paint-only run unshaped",
        );
    }
}

#[test]
fn container_and_child_text_keep_independent_order_across_cache_hit() {
    let mut h = Harness::new(UVec2::new(400, 400));
    let first_scene = h.frame_value(build_interleaved_container_text);
    let keys = |h: &Harness, scene: &ContainerTextScene| {
        let of = |node| h.ui().node_texts(Layer::Main, node);
        let (parent, child) = (of(scene.container), of(scene.child));
        let ([above, below], [child]) = (&*parent, &*child) else {
            panic!("two runs around one: {parent:?}, {child:?}");
        };
        ([above.buffer_key(), below.buffer_key()], child.buffer_key())
    };
    let (first_parent_keys, first_child_key) = keys(&h, &first_scene);
    assert_ne!(first_parent_keys[0], first_child_key);
    assert_ne!(first_parent_keys[1], first_child_key);
    let first_draw_keys: Vec<_> = h
        .encode_paint()
        .calls
        .iter()
        .filter_map(|command| match command {
            PaintCall::Text(payload, _) => Some(payload.text.key),
            _ => None,
        })
        .collect();
    assert_eq!(
        first_draw_keys,
        [first_parent_keys[0], first_child_key, first_parent_keys[1]],
    );
    h.frames_mut().layout_mut().forget_last_run();
    let second_scene = h.frame_value(build_interleaved_container_text);
    assert!(
        !h.frames().layout().scratch.counters.cache_hits().is_empty(),
        "second identical frame should exercise measure-cache replay",
    );
    let (second_parent_keys, second_child_key) = keys(&h, &second_scene);
    assert_eq!(second_parent_keys, first_parent_keys);
    assert_eq!(second_child_key, first_child_key);
    let second_draw_keys: Vec<_> = h
        .encode_paint()
        .calls
        .iter()
        .filter_map(|command| match command {
            PaintCall::Text(payload, _) => Some(payload.text.key),
            _ => None,
        })
        .collect();
    assert_eq!(
        second_draw_keys,
        [
            second_parent_keys[0],
            second_child_key,
            second_parent_keys[1],
        ],
    );
}

fn build_wrapping_container_text(ui: &mut Ui) -> ContainerTextScene {
    let mut child = None;
    let container = Panel::vstack()
        .id_salt("wrapping-container-text")
        .size(SizeSpec::HUG)
        .padding(10.0)
        .show(ui, |ui| {
            DirectText::PARAGRAPH.add(ui);
            child = Some(
                Block::new()
                    .id_salt("container-size-driver")
                    .size((80.0, 20.0))
                    .show(ui)
                    .node(ui),
            );
        })
        .response
        .node(ui);
    ContainerTextScene {
        container,
        child: child.unwrap(),
    }
}

fn build_interleaved_container_text(ui: &mut Ui) -> ContainerTextScene {
    let mut child = None;
    let container = Panel::vstack()
        .id_salt("interleaved-container-text")
        .size((240.0, 100.0))
        .show(ui, |ui| {
            DirectText {
                text: "parent-before",
                font_size: 12.0,
                line_height: 14.0,
                wrap: TextWrap::SingleLine,
                local_origin: Some(glam::Vec2::new(0.0, 0.0)),
            }
            .add(ui);
            child = Some(
                Text::new("child-between")
                    .id_salt("interleaved-child")
                    .font_size(18.0)
                    .show(ui)
                    .node(ui),
            );
            DirectText {
                text: "parent-after-is-longer",
                font_size: 14.0,
                line_height: 16.0,
                wrap: TextWrap::SingleLine,
                local_origin: Some(glam::Vec2::new(0.0, 60.0)),
            }
            .add(ui);
        })
        .response
        .node(ui);
    ContainerTextScene {
        container,
        child: child.unwrap(),
    }
}

fn build_container_text_with_visibility(ui: &mut Ui, visibility: Visibility) -> NodeId {
    Panel::vstack()
        .id_salt("container-text-visibility")
        .size(100.0)
        .padding(10.0)
        .visibility(visibility)
        .show(ui, |ui| {
            DirectText::PARAGRAPH.add(ui);
        })
        .response
        .node(ui)
}

/// One text shape recorded straight on the open node, at `local_origin` or the default.
#[derive(Clone, Copy, Debug)]
struct DirectText {
    text: &'static str,
    font_size: f32,
    line_height: f32,
    wrap: TextWrap,
    local_origin: Option<glam::Vec2>,
}

impl DirectText {
    /// A wrapping paragraph at 14 px over 16 px lines, at the default origin.
    const PARAGRAPH: Self = Self {
        text: PARAGRAPH,
        font_size: 14.0,
        line_height: 16.0,
        wrap: TextWrap::Wrap,
        local_origin: None,
    };

    fn add(self, ui: &mut Ui) {
        let text = ui.intern(self.text);
        let shape = Shape::text(
            text,
            GlyphFont {
                line_height: self.line_height,
                ..GlyphFont::new(self.font_size)
            },
        )
        .wrap(self.wrap)
        .align(Align::default());
        let shape = match self.local_origin {
            Some(origin) => shape.at_origin(origin),
            None => shape,
        };
        ui.add_shape(shape, RgbaF32::WHITE);
    }
}

#[derive(Debug)]
struct ContainerTextScene {
    container: NodeId,
    child: NodeId,
}
