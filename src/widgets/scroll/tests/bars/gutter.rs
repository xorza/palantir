//! The width a bar reserves from the viewport, and the padding it lands in.

use glam::UVec2;

use crate::host::harness::Harness;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::tests::bars::support::{boxed, record_two_frames, theme, thumb_rects};
use crate::widgets::scroll::tests::support::{scroll_content, scroll_viewport};

#[test]
fn user_padding_is_preserved_when_bar_reserves() {
    let surface = UVec2::new(400, 600);
    let mut h = Harness::mono(surface);
    let build = |ui: &mut Ui| {
        boxed(
            ui,
            Scroll::vertical().padding(16.0),
            Size::new(100.0, 800.0),
        );
    };
    h.prime(2, build);
    assert_eq!(
        scroll_viewport(h.ui(), WidgetId::from_hash("scroll")),
        Size::new(156.0, 168.0)
    );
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
    let overlays = thumb_rects(ui.ui(), "scroll");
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
    let read_viewport = |ui: &Ui| scroll_viewport(ui, scroll_id);

    let build = |ui: &mut Ui, content_h: f32| {
        boxed(ui, Scroll::vertical(), Size::new(180.0, content_h));
    };

    let mut h = Harness::mono(surface);
    h.prime(2, |ui| build(ui, 800.0));
    assert_eq!(
        read_viewport(h.ui()),
        Size::new(188.0, 200.0),
        "viewport = 200 - (width + gap) when content overflows",
    );

    h.prime(2, |ui| build(ui, 50.0));
    assert_eq!(
        read_viewport(h.ui()),
        Size::new(188.0, 200.0),
        "viewport stays the same when content fits — gutter is constant",
    );
}

/// `BarMode::Overlay` reserves no gutter; the bar paints over the content's far edge.
#[test]
fn overlay_mode_skips_gutter_reservation() {
    use crate::widgets::scroll::bars::BarMode;
    let surface = UVec2::new(400, 600);
    let mut h = Harness::mono(surface);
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
        scroll_viewport(h.ui(), scroll_id),
        Size::new(200.0, 200.0),
        "Overlay: viewport = full outer (no gutter reservation), \
         even when content overflows and the bar is drawn",
    );
    assert_eq!(
        scroll_content(h.ui(), scroll_id),
        Size::new(180.0, 800.0),
        "the content overflows the viewport on Y, so the bar is drawn"
    );
}
