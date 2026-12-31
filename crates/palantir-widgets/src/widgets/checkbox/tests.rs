use glam::{UVec2, Vec2};

use crate::theme::Theme;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::panel::Panel;
use crate::widgets::toggle_row;
use palantir_core::parts::StrokeGeometry;
use palantir_core::{Configure, WidgetId};
use palantir_host::Harness;

/// The tick is themed: `CheckboxTheme::check_points` holds it in unit space and `tick::paint`
/// scales it by the box's side, `box_size` held to a pixel, so the drawn polyline tracks both and
/// stays inside the box.
#[test]
fn checkmark_polyline_is_themed_and_scales_with_box_size() {
    use crate::theme::widgets_theme::WidgetsTheme;
    use crate::widgets::checkbox::checkbox_theme::CheckboxTheme;
    use crate::widgets::toggle_row::toggle_theme::ToggleTheme;
    use palantir_core::parts::ShapeRecord;
    use palantir_core::{ColorScheme, Layer};

    fn drawn(theme: CheckboxTheme) -> Vec<Vec2> {
        let mut h = Harness::mono(UVec2::new(200, 100));
        h.ui_mut().theme_part_mut::<WidgetsTheme>().checkbox = theme;
        h.frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Checkbox::new(true)
                    .id(WidgetId::from_hash("themed-cb"))
                    .show(ui);
            });
        });
        let tree = h.ui().tree(Layer::Main);
        let span = tree
            .shapes
            .iter()
            .find_map(|s| match s {
                ShapeRecord::Stroke {
                    geometry: StrokeGeometry::Polyline(polyline),
                    ..
                } => Some(polyline.points),
                _ => None,
            })
            .expect("a checked Checkbox records its tick as a polyline");
        // Points live in the shared record store, addressed by the span.
        let store = h.ui().record_store();
        store.polyline_points[span.range()].to_vec()
    }

    // Stock 16 px box: unit coords land on the hand-tuned pixels (3.5/16 * 16 = 3.5).
    let stock = Theme::stock(ColorScheme::Dark).widgets.checkbox;
    assert_eq!(stock.toggle.box_size, 16.0);
    assert_eq!(
        drawn(stock.clone()),
        vec![
            Vec2::new(3.5, 8.5),
            Vec2::new(7.0, 12.0),
            Vec2::new(12.5, 4.5),
        ],
    );

    // Double the box, double every coordinate: the tick keeps its proportions.
    let sized = |box_size| CheckboxTheme {
        toggle: ToggleTheme {
            box_size,
            ..stock.toggle.clone()
        },
        ..stock.clone()
    };
    let big = sized(32.0);
    assert_eq!(
        drawn(big),
        vec![
            Vec2::new(7.0, 17.0),
            Vec2::new(14.0, 24.0),
            Vec2::new(25.0, 9.0),
        ],
    );

    // A box below a pixel paints at a pixel, and the tick scales by that pixel, inside the box:
    // `3.5 / 16`, `7 / 16` and `12.5 / 16` of one px, not of the quarter px the theme asks.
    let tiny = sized(0.25);
    assert_eq!(toggle_row::box_side(&tiny.toggle), 1.0);
    assert_eq!(
        drawn(tiny),
        vec![
            Vec2::new(3.5 / 16.0, 8.5 / 16.0),
            Vec2::new(7.0 / 16.0, 12.0 / 16.0),
            Vec2::new(12.5 / 16.0, 4.5 / 16.0),
        ],
    );

    // Retheme the shape itself: a straight diagonal, not a tick.
    let diagonal = CheckboxTheme {
        check_points: [
            Vec2::new(0.0, 0.0),
            Vec2::new(0.5, 0.5),
            Vec2::new(1.0, 1.0),
        ],
        ..stock
    };
    assert_eq!(
        drawn(diagonal),
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(8.0, 8.0),
            Vec2::new(16.0, 16.0),
        ],
    );
}
