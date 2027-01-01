//! What a widget paints of the widest and the worst values it takes, down to the renderer's rows.

use glam::UVec2;
use palantir_core::internals::Ui;
use palantir_core::suite_internals::layer;
use palantir_core::{
    Border, Chrome, ColorCoords, ColorModel, Configure, Gradient, Rect, RgbaF32, Shape, Sizing,
    Stop, TextShaper, WidgetId,
};
use palantir_host::{Harness, HarnessDepth};
use palantir_widgets::{
    Block, ColorField, ComboBox, DragValue, Grid, Panel, ProgressBar, Slider, SplitSize, Splitter,
    TabItem, TabKey, TabStrip, TabbedView, Text, Track,
};

/// A border wider than an f16 lane is a valid length, and the frame draws it: the padding it grows
/// saturates, as do the inner corners and the cover the renderer derives from it.
#[test]
fn a_border_past_an_f16_lane_draws() {
    let mut h = Harness::builder(UVec2::new(64, 48))
        .shaper(TextShaper::mono())
        .depth(HarnessDepth::Compose)
        .build();
    h.frame(|ui| {
        Panel::vstack()
            .chrome(
                Chrome::rounded(RgbaF32::WHITE, 4.0)
                    .with_border(Border::new(RgbaF32::BLACK, 70000.0)),
            )
            .show(ui, |_| {});
    });
    assert_eq!(h.render_buffer().quads.len(), 1);
}

/// At worst-case input (NaN/infinite fractions, stale indices and values no option equals, empty
/// lists, reversed ranges) each coercing widget still lays out and paints, and no NaN reaches a
/// rect or paint call (the capture's `Debug` text shows a NaN in any field).
#[test]
fn coercing_inputs_at_their_worst_paint_no_nan() {
    const OPTIONS: [&str; 2] = ["a", "b"];
    let mut h = Harness::mono(UVec2::new(800, 1200));
    let gone = "gone";
    let dragged = f64::NAN;
    let coords = ColorCoords::new(ColorModel::Okhsv, f32::NAN, f32::INFINITY, f32::NAN);
    let gradient = Gradient::horizontal([
        Stop::new(f32::NAN, RgbaF32::WHITE),
        Stop::new(f32::INFINITY, RgbaF32::BLACK),
    ]);
    let mut scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("worst"))
            .size(Sizing::FILL)
            .show(ui, |ui| {
                ProgressBar::new(f32::NAN).show(ui);
                ProgressBar::new(f32::INFINITY).show(ui);
                Splitter::row(SplitSize::Ratio(f32::NAN))
                    .size((200.0, 40.0))
                    .show(ui, |_, _| {});
                ComboBox::new(&gone, OPTIONS, |text| *text).show(ui);
                ComboBox::new(&gone, [], |text| *text).show(ui);
                TabbedView::new(9, &OPTIONS, |name| name)
                    .size((200.0, 60.0))
                    .show(ui, |ui, i| {
                        Text::new(OPTIONS[i]).show(ui);
                    });
                let no_tabs: [&str; 0] = [];
                TabbedView::new(0, &no_tabs, |name| name)
                    .size((200.0, 60.0))
                    .show(ui, |_, _| {});
                let items = [TabItem::new(TabKey::from_hash(1), ui.intern("one"))];
                TabStrip::new(&items)
                    .selected_idx(5)
                    .show(ui, |ui, chip| chip.show_label(ui));
                Slider::new(f64::NAN, 10.0..=0.0).show(ui);
                DragValue::new(dragged).range(5.0..=-5.0).show(ui);
                ColorField::new(coords).show(ui);
                Grid::new()
                    .cols(&[Track::fixed(10.0).with_min(30.0).with_max(20.0)])
                    .rows(&[Track::HUG])
                    .show(ui, |grid| {
                        Block::new()
                            .min_size((50.0, 10.0))
                            .max_size((20.0, 5.0))
                            .show(grid.ui());
                    });
                Block::new().size((40.0, 10.0)).show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 40.0, 10.0)),
                    gradient.clone(),
                );
            });
    };
    h.frame(&mut scene);
    h.frame(&mut scene);

    for layer in layer::PAINT_ORDER {
        for rect in &h.ui().plane_layout(layer).rect {
            assert!(
                rect.min.is_finite() && rect.size.w.is_finite() && rect.size.h.is_finite(),
                "{layer:?}: {rect:?}",
            );
        }
    }
    let paint = format!("{:?}", h.encode_paint());
    assert!(!paint.contains("NaN"), "a NaN reached paint");
}
