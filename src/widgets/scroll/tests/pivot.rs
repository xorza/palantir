//! One sweep: the point under the cursor stays under it at every scale.

use glam::Vec2;

use crate::host::harness::Harness;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::scroll::tests::support::{SURFACE, fixed_block};
use crate::widgets::scroll::zoom_config::ZoomConfig;

/// The content point under the pointer holds still. The pointer sits `pointer - padding` past the
/// content origin, so a 1.5× step from offset 0 gives `(pointer - padding) × 1.5 - (pointer -
/// padding)`, half of it.
#[test]
fn pointer_zoom_pivot_is_scale_invariant() {
    let id = WidgetId::from_hash("scaled-scroll");
    let logical_pointer = Vec2::new(50.0, 70.0);

    for (scale, padding) in [(0.5, 0.0), (1.0, 0.0), (2.0, 0.0), (1.0, 10.0), (2.0, 10.0)] {
        let mut h = Harness::mono(SURFACE);
        let build = |ui: &mut Ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("scaled-scroll-parent"))
                .transform(TranslateScale::from_scale(scale))
                .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                .show(ui, |ui| {
                    Scroll::both()
                        .id(id)
                        .zoom_config(ZoomConfig::default())
                        .padding(padding)
                        .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                        .show(ui, |ui| {
                            fixed_block(
                                ui,
                                WidgetId::from_hash("scaled-scroll-content"),
                                400.0,
                                400.0,
                            );
                        });
                });
        };
        h.frame(build);

        let pointer = h.point_in(id, logical_pointer);
        h.pinch(pointer, ZoomFactor::new(1.5).unwrap());
        h.frame(build);

        let state = *h.state::<ScrollState>(id).unwrap();
        assert_eq!(state.zoom(), 1.5, "zoom at {scale}×, padding {padding}");
        assert_eq!(
            state.offset(),
            (logical_pointer - padding) * 0.5,
            "pointer pivot at {scale}×, padding {padding}",
        );
    }
}
