//! What a panel leaves in the tree: its clip, its chrome, and the children a layout of the app's own
//! places.

use glam::UVec2;
use palantir_core::internals::Waterfall;
use palantir_core::parts::NodeId;
use palantir_core::{Chrome, ClipMode, Configure, Layer, Rect, RgbaF32, Sizing, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Block, Panel, WidgetsTheme};

/// `Panel::show` writes the clip bit and records chrome in `Recorded::chrome`. One fixture
/// sweeps: no surface, paint-only `From<Chrome>`, `scissor`, `clipped`, `rounded` with radius,
/// `rounded` with zero-radius downgrade.
#[test]
fn surface_apply_to_sets_clip_bit_and_chrome() {
    let mut h = Harness::mono(UVec2::new(200, 200));
    let mut cases: Vec<(&str, NodeId, ClipMode, bool)> = Vec::new();
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let n = Panel::zstack()
                .id(WidgetId::from_hash("none"))
                .size(50.0)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("none", n, ClipMode::None, false));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("paint-only"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.5, 0.5, 0.5)))
                .show(ui, |_| {})
                .node(ui);
            cases.push(("paint-only", n, ClipMode::None, true));

            // Chrome is dropped at install (`Tree::open_node` filters invisible paint); only the
            // clip flag survives.
            let n = Panel::zstack()
                .id(WidgetId::from_hash("scissor"))
                .size(50.0)
                .clip(ClipMode::Rect)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("scissor", n, ClipMode::Rect, false));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("clipped"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.2)))
                .clip(ClipMode::Rect)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("clipped", n, ClipMode::Rect, true));

            let n = Panel::zstack()
                .id(WidgetId::from_hash("rounded"))
                .size(50.0)
                .chrome(
                    Chrome::NONE
                        .with_corners(4.0)
                        .with_fill(RgbaF32::srgb(0.2, 0.2, 0.2)),
                )
                .clip(ClipMode::Rounded)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("rounded", n, ClipMode::Rounded, true));

            // Zero radius: open_node downgrades.
            let n = Panel::zstack()
                .id(WidgetId::from_hash("rounded-zero"))
                .size(50.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.2)))
                .clip(ClipMode::Rounded)
                .show(ui, |_| {})
                .node(ui);
            cases.push(("rounded-zero", n, ClipMode::Rect, true));
        });
    });
    for (name, id, expected_clip, expects_chrome) in &cases {
        let clip = h.ui().tree(Layer::Main).cur.nodes.attrs()[id.idx()].clip_mode();
        assert_eq!(clip, *expected_clip, "[{name}] clip mode");
        let chrome = h.ui().tree(Layer::Main).chrome(*id);
        assert_eq!(
            chrome.is_some(),
            *expects_chrome,
            "[{name}] chrome stamping"
        );
    }
}

/// A layout of the app's own places the children, under the theme's chrome and clip as a built-in
/// one. Two columns 50 wide, 10 apart, in 110: the third child goes under the first, at 20 + 10, as
/// the second ends at 40.
#[test]
fn a_panel_takes_a_layout_of_its_own() {
    let mut h = Harness::mono(UVec2::new(200, 120));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_chrome = Some(Chrome::new(RgbaF32::WHITE));
    h.ui_mut().theme_part_mut::<WidgetsTheme>().panel_clip = ClipMode::Rect;
    let own = WidgetId::named("own");
    let columns = Waterfall {
        columns: 2,
        gap: 10.0,
    };
    let panel = h.frame_value(|ui| {
        Panel::new(columns)
            .id(own)
            .size((110.0, 100.0))
            .show(ui, |ui| {
                for (idx, height) in [20.0, 40.0, 15.0].into_iter().enumerate() {
                    let block = Block::new().id(own.with(idx));
                    block.size((Sizing::FILL, height)).show(ui);
                }
            })
            .node(ui)
    });
    let rects = [0_usize, 1, 2].map(|idx| h.rect(own.with(idx)).unwrap());
    assert_eq!(
        rects,
        [
            Rect::new(0.0, 0.0, 50.0, 20.0),
            Rect::new(60.0, 0.0, 50.0, 40.0),
            Rect::new(0.0, 30.0, 50.0, 15.0),
        ]
    );
    let tree = h.ui().tree(Layer::Main);
    assert_eq!(
        tree.cur.nodes.attrs()[panel.idx()].clip_mode(),
        ClipMode::Rect
    );
    assert!(tree.chrome(panel).is_some());
}
