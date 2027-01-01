//! The width a bar reserves from the viewport, and the padding it lands in.

use crate::tests_kit::harness_kit::{self, Ui};
use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::tests::bars::support::{boxed, record_two_frames, theme, thumb_rects};
use crate::widgets::scroll::tests::support::{scroll_content, scroll_viewport};
use palantir_core::{Configure, Size, Sizing, WidgetId};
use palantir_host::Harness;

/// The gutter is 12 wide, so the viewport is 188 × 200 and the padding leaves 156 × 168 of it, to
/// a block that fills its width and is scrolled down by the 632 that its 800 run past the 168.
#[test]
fn user_padding_is_preserved_when_bar_reserves() {
    let surface = UVec2::new(400, 600);
    let id = WidgetId::from_hash("scroll");
    let content = WidgetId::from_hash("content");
    let mut h = harness_kit::mono(surface);
    let build = |ui: &mut Ui| {
        let scroll = Scroll::vertical().id(id).padding(16.0).size(200.0);
        scroll.show(ui, |ui| {
            Block::new()
                .id(content)
                .size((Sizing::FILL, 800.0))
                .show(ui);
        });
    };
    h.prime(2, build);
    assert_eq!(scroll_viewport(&h, id), Size::new(188.0, 200.0));
    let outer = h.layout_rect(id).unwrap();
    let inner = h.layout_rect(content).unwrap();
    assert_eq!(inner.min - outer.min, Vec2::splat(16.0));
    assert_eq!(inner.size, Size::new(156.0, 800.0));
    h.command(|commands| Scroll::set_offset(commands, id, Vec2::new(0.0, 9999.0)));
    h.prime(2, build);
    assert_eq!(Scroll::offset(h.window(), id), Vec2::new(0.0, 632.0));
}

/// The V bar's rect sits flush at `outer.w - theme.thickness`, not inside user padding.
#[test]
fn vertical_bar_overlay_rect_lands_in_right_padding_strip() {
    let ui = record_two_frames(UVec2::new(400, 600), |ui| {
        boxed(
            ui,
            Scroll::vertical().padding(16.0),
            Size::new(100.0, 800.0),
        );
    });
    let theme = theme();
    let expected_x = 200.0 - theme.thickness;
    let overlays = thumb_rects(&ui, "scroll");
    assert_eq!(overlays.len(), 1, "one vertical thumb");
    for r in &overlays {
        assert_eq!(
            r.min.x, expected_x,
            "V bar must sit at outer.w - theme.thickness (= reserved strip), \
             not inside user padding"
        );
        assert_eq!(
            r.size.w, theme.thickness,
            "V bar thickness = theme.thickness"
        );
    }
}

/// The reservation is constant across the overflow toggle, so Hug ancestors (e.g. a `Popup`
/// body) don't shift; only bar visibility toggles.
#[test]
fn bar_reservation_stays_constant_across_overflow_toggle() {
    let surface = UVec2::new(400, 600);
    let scroll_id = WidgetId::from_hash("scroll");
    let read_viewport = |h: &Harness| scroll_viewport(h, scroll_id);

    let build = |ui: &mut Ui, content_h: f32| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, content_h));
    };

    let mut h = harness_kit::mono(surface);
    h.prime(2, |ui| build(ui, 800.0));
    assert_eq!(
        read_viewport(&h),
        Size::new(188.0, 200.0),
        "viewport = 200 - (width + gap) when content overflows",
    );

    h.prime(2, |ui| build(ui, 50.0));
    assert_eq!(
        read_viewport(&h),
        Size::new(188.0, 200.0),
        "viewport stays the same when content fits — gutter is constant",
    );
}

/// `BarMode::Overlay` reserves no gutter; the bar paints over the content's far edge.
#[test]
fn overlay_mode_skips_gutter_reservation() {
    use crate::widgets::scroll::bars::BarMode;
    let surface = UVec2::new(400, 600);
    let mut h = harness_kit::mono(surface);
    let scroll_id = WidgetId::from_hash("scroll");
    let scene = |ui: &mut Ui| {
        boxed(
            ui,
            Scroll::vertical().bar_mode(BarMode::Overlay),
            Size::new(180.0, 800.0),
        );
    };
    h.prime(2, scene);
    assert_eq!(
        scroll_viewport(&h, scroll_id),
        Size::new(200.0, 200.0),
        "Overlay: viewport = full outer (no gutter reservation), \
         even when content overflows and the bar is drawn",
    );
    assert_eq!(
        scroll_content(&h, scroll_id),
        Size::new(180.0, 800.0),
        "the content overflows the viewport on Y, so the bar is drawn"
    );
}
