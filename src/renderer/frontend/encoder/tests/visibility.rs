//! Disabled and hidden subtrees, against the hit index that mirrors them.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::chrome::Chrome;
use crate::renderer::frontend::encoder::tests::support::{rect_with_fill, screen_rects_by_fill};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel};

#[test]
fn cascade_matches_hit_index_for_visible_disabled_and_hidden() {
    // Visible and disabled share a screen rect; hidden is skipped by the encoder but kept in the
    // hit index. Clicks land on visible only.
    let v_color = RgbaF32::srgb(1.0, 0.0, 0.0);
    let d_color = RgbaF32::srgb(0.0, 1.0, 0.0);
    let h_color = RgbaF32::srgb(0.0, 0.0, 1.0);
    let transform = TranslateScale::new(Vec2::new(5.0, 7.0), 2.0);

    let surface = UVec2::new(400, 400);
    let widgets = [
        ("V", 0.0, v_color, false, false),
        ("D", 40.0, d_color, true, false),
        ("H", 80.0, h_color, false, true),
    ];
    let build = |ui: &mut Ui<&'static str>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::canvas()
                .id(WidgetId::from_hash("mid"))
                .size(200.0)
                .clip(ClipMode::Rect)
                .transform(transform)
                .show(ui, |ui| {
                    for (name, x, color, disabled, hidden) in widgets {
                        let block = Block::new()
                            .id(WidgetId::from_hash(name))
                            .at((x, 0.0))
                            .size(30.0)
                            .chrome(Chrome::new(color))
                            .sense(Sense::CLICK)
                            .disabled(disabled);
                        let block = if hidden {
                            block.visibility(Visibility::Hidden)
                        } else {
                            block
                        };
                        block.show(ui).on_click(ui, move |_| name);
                    }
                });
        });
    };

    let mut h = Harness::acting(surface);
    h.frame(build);

    let cmds = h.encode_paint();
    let drawn = screen_rects_by_fill(&cmds);

    let v_id = WidgetId::from_hash("V");
    let v_screen = rect_with_fill(&drawn, v_color).expect("visible node should emit a rect quad");
    let v_hit = h.rect(v_id).expect("visible has hit rect");
    assert_eq!(v_screen, v_hit, "encoder vs hit-index rect for V");

    let d_id = WidgetId::from_hash("D");
    let d_screen = rect_with_fill(&drawn, d_color).expect("disabled node should still paint");
    let d_hit = h.rect(d_id).expect("disabled has rect");
    assert_eq!(d_screen, d_hit, "encoder vs hit-index rect for D");

    let h_id = WidgetId::from_hash("H");
    assert_eq!(
        rect_with_fill(&drawn, h_color),
        None,
        "hidden node must not emit a rect quad"
    );
    assert!(h.rect(h_id).is_some());

    let h_hit = h.rect(h_id).unwrap();
    for (target, expected, why) in [
        (v_hit, &["V"][..], "the visible widget clicks"),
        (
            d_hit,
            &[],
            "a disabled widget absorbs its press without clicking",
        ),
        (
            h_hit,
            &[],
            "a hidden widget does not click (visibility cascade)",
        ),
    ] {
        h.click(target.center());
        assert_eq!(h.acts(build), expected, "{why}");
    }
}

/// A disabled panel's child is disabled: its row absorbs the press over it, and it reads no click.
#[test]
fn disabled_ancestor_propagates_disabled_flag_to_descendants() {
    let id = WidgetId::from_hash("child");
    let mut h = Harness::acting(UVec2::new(100, 100));
    let build = |ui: &mut Ui<()>| {
        Panel::vstack().auto_id().disabled(true).show(ui, |ui| {
            Block::new()
                .id(id)
                .sense(Sense::CLICK)
                .size(Sizing::fixed(40.0))
                .show(ui)
                .on_click(ui, |_| ());
        });
    };
    h.frame(build);
    let cascade = h.ui().cascade();
    assert!(cascade.entry(cascade.endpoint(id).unwrap()).disabled);
    let at = Vec2::splat(20.0);
    assert_eq!(cascade.hit_test(at, |_| true), Some(id));
    h.click(at);
    assert_eq!(h.acts(build), []);
}
