#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]

use std::cell::Cell;

use glam::{UVec2, Vec2};

use crate::internals::given::Given;
use crate::theme::Theme;
use crate::widgets::block::Block;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::color_picker::swatch_row::SwatchRow;
use crate::widgets::color_swatch;
use crate::widgets::edit::Edit;
use crate::widgets::popup::popup_theme::PopupTheme;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use palantir_core::internals::{BoxGeometry, BoxOutline, ClosedGeometry};
use palantir_core::parts::{RgbaF16, ShapeRecord};
use palantir_core::{
    Chrome, ColorScheme, Configure, Corners, Layer, PointerButton, RgbaF32, Spacing, Ui, WidgetId,
};
use palantir_host::Harness;

type ButtonHarness = Harness<Edit<RgbaF32>>;

fn harness() -> ButtonHarness {
    Harness::builder(UVec2::new(420, 560)).actions().build()
}

fn panel_nodes(h: &ButtonHarness) -> usize {
    h.ui().plane_layout(Layer::Popup).rect.len()
}

fn record(ui: &mut Ui<Edit<RgbaF32>>, id: WidgetId, color: RgbaF32) {
    let button = ColorButton::new(ColorPicker::new(color)).id(id);
    button.show(ui).on_event(ui, |edit| edit);
}

/// One click on a chip at the surface's corner; press and release take a frame each.
fn click_chip(h: &mut ButtonHarness, mut frame: impl FnMut(&mut ButtonHarness)) {
    h.press(Vec2::new(10.0, 10.0), PointerButton::Left);
    frame(h);
    h.release(PointerButton::Left);
    frame(h);
}

/// The chip opens on a click and closes on the next, keeping state itself.
#[test]
fn the_chip_toggles_its_panel() {
    let id = WidgetId::from_hash("color-button-toggle");
    let mut h = harness();
    let color = RgbaF32::hex(0x4cd3ff);
    let frame = |h: &mut ButtonHarness| {
        h.frame(|ui| {
            ColorButton::new(ColorPicker::new(color)).id(id).show(ui);
        });
    };
    frame(&mut h);
    assert_eq!(panel_nodes(&h), 0, "a chip starts closed");

    click_chip(&mut h, frame);
    assert!(
        h.rect(ColorButton::panel_id(id)).is_some(),
        "the click opened this chip's panel"
    );

    assert!(ColorButton::is_open(h.ui(), id));
    assert!(
        !PopupTrigger::is_open(h.ui(), id),
        "the button's row is its own, not a popup trigger's"
    );

    h.advance_past_double_click();
    click_chip(&mut h, frame);
    assert_eq!(panel_nodes(&h), 0, "the second click closed it");
    assert!(!ColorButton::is_open(h.ui(), id));

    h.command(|commands| ColorButton::open(commands, id));
    frame(&mut h);
    assert!(
        h.rect(ColorButton::panel_id(id)).is_some(),
        "open shows the panel"
    );
    h.command(|commands| ColorButton::close(commands, id));
    frame(&mut h);
    assert_eq!(panel_nodes(&h), 0, "close hides it");
}

/// A popup on the button's own chip and the button's panel are two floats, each under the id its
/// widget names, when both show.
#[test]
fn a_popup_on_the_chip_is_apart_from_its_panel() {
    let id = WidgetId::from_hash("color-button-with-popup");
    let mut h = harness();
    let shown = Cell::new(None);
    let frame = |h: &mut ButtonHarness| {
        h.frame(|ui| {
            let button = ColorButton::new(ColorPicker::new(RgbaF32::WHITE))
                .id(id)
                .show(ui);
            let popup = PopupTrigger::on(&button).show(ui, |ui| {
                Block::new().size(10.0).show(ui);
            });
            shown.set(popup.inner.map(|()| popup.id));
        });
    };
    frame(&mut h);
    h.command(|commands| {
        ColorButton::open(commands, id);
        PopupTrigger::open(commands, id);
    });
    frame(&mut h);
    assert!(ColorButton::is_open(h.ui(), id));
    assert!(h.rect(ColorButton::panel_id(id)).is_some());
    assert_eq!(shown.get(), Some(PopupTrigger::popup_id(id)));
}

/// The popup shows the picker as configured, under `id.with("picker")` unless the picker names
/// an id. The swatch row is off by default; `SwatchRow::History` and `SwatchRow::Fixed` add rows.
/// `texel_size` is one texel per `n` px, rounded up.
#[test]
fn panel_settings_reach_the_picker() {
    use palantir_core::widget::TexelSurface;
    use palantir_core::{ColorModel, Image};

    type Settings = fn(ColorPicker<'_>) -> ColorPicker<'_>;
    const OWN: [RgbaF32; 2] = [RgbaF32::WHITE, RgbaF32::BLACK];
    const OWN_ID: &str = "color-button-own-picker";
    let id = WidgetId::from_hash("color-button-settings");
    let rows: [(&str, Settings, bool, u32, WidgetId); 5] = [
        ("default", |c| c, false, 4, id.with("picker")),
        (
            "history on",
            |c| c.swatches(SwatchRow::History),
            true,
            4,
            id.with("picker"),
        ),
        (
            "own swatches",
            |c| c.swatches(SwatchRow::Fixed(&OWN)),
            true,
            4,
            id.with("picker"),
        ),
        (
            "texel size 1",
            |c| c.texel_size(1),
            false,
            1,
            id.with("picker"),
        ),
        (
            "own id",
            |c| c.id(WidgetId::from_hash(OWN_ID)),
            false,
            4,
            WidgetId::from_hash(OWN_ID),
        ),
    ];
    for (label, settings, swatch_row, texel, picker) in rows {
        let mut h = harness();
        let color = RgbaF32::hex(0x4cd3ff);
        let frame = |h: &mut ButtonHarness| {
            h.frame(|ui| {
                ColorButton::new(settings(ColorPicker::new(color)))
                    .id(id)
                    .show(ui);
            });
        };
        frame(&mut h);
        click_chip(&mut h, frame);
        assert!(
            h.rect(ColorButton::panel_id(id)).is_some(),
            "{label}: premise"
        );
        assert_eq!(
            h.node_of(picker.with("swatches")).is_some(),
            swatch_row,
            "{label}: the swatch row",
        );
        let field = h.rect(picker.with("field")).expect("the field").size;
        let built = h
            .ui()
            .state::<TexelSurface<(ColorModel, f32)>>(picker.with("field"))
            .and_then(TexelSurface::filled_image)
            .map(Image::size)
            .expect("the field built its texture");
        let want = UVec2::new(
            (field.w / texel as f32).ceil() as u32,
            (field.h / texel as f32).ceil() as u32,
        );
        assert_eq!(built, want, "{label}: field {field:?}");
    }
}

/// Opening the panel leaves the color alone; only a gesture inside changes it.
#[test]
fn opening_the_panel_is_not_an_edit() {
    let id = WidgetId::from_hash("color-button-no-edit");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    for round in 0..2 {
        let given = Given::live(&mut h, &mut color, |ui, &color| record(ui, id, color));
        assert_eq!(given.0, [], "round {round}");
        h.press(Vec2::new(10.0, 10.0), PointerButton::Left);
        h.release(PointerButton::Left);
    }
}

#[derive(Debug)]
struct Opened {
    corners: Corners,
    height: f32,
    preview: f32,
}

/// Open the chip under `button` with its picker under `picker`, and measure the popup.
fn open_with(button: Option<&ColorPickerTheme>, picker: Option<&ColorPickerTheme>) -> Opened {
    let id = WidgetId::from_hash("color-button-theme");
    let mut h = harness();
    let color = RgbaF32::hex(0x4cd3ff);
    let frame = |h: &mut ButtonHarness| {
        h.frame(|ui| {
            ColorButton::new(ColorPicker::new(color).style(picker))
                .style(button)
                .id(id)
                .show(ui);
        });
    };
    frame(&mut h);
    click_chip(&mut h, frame);

    let body_id = ColorButton::panel_id(id);
    let body = h.node_of(body_id).expect("popup body recorded");
    assert_eq!(body.plane.layer, Layer::Popup);
    // The panel paints as the body's chrome, or over its material as its frame's first shape.
    let tree = h.ui().tree(body.plane.layer);
    let corners = match h.node_of(body_id.with("frame")) {
        Some(frame) => {
            let first = tree.cur.nodes.shape_span()[frame.node.idx()].start;
            let ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        outline: BoxOutline::Rect(corners),
                        ..
                    }),
                ..
            } = tree.shapes[first as usize]
            else {
                panic!("the frame's first shape is the panel");
            };
            corners
        }
        None => {
            tree.chrome(body.node)
                .expect("the popup body paints chrome")
                .corners
        }
    };
    let rect = |id: WidgetId| h.rect(id).expect("arranged");
    Opened {
        corners,
        height: rect(body_id).size.h,
        preview: rect(id.with("picker").with("preview")).size.h,
    }
}

/// The button's style dresses the popup, its chrome and padding, and leaves the picker handed in
/// as the caller styled it; the picker's own style reaches the panel alone. Differential against
/// stock: the button's style adds the gained padding, the picker's the chip growth.
#[test]
fn the_button_styles_the_popup_and_the_picker_keeps_its_own() {
    let stock = Theme::stock(ColorScheme::Dark).widgets.color_picker;
    let custom = ColorPickerTheme {
        // Same stroke as stock, so the folded band matches on both sides.
        popup: PopupTheme {
            panel: Chrome {
                corners: Corners::all(9.0),
                ..stock.popup.panel.clone()
            },
            material: stock.popup.material.clone(),
            padding: Spacing::all(19.0),
        },
        chip_size: stock.chip_size + 30.0,
        ..stock.clone()
    };
    assert_ne!(custom.popup.panel.corners, stock.popup.panel.corners);

    let plain = open_with(None, None);
    let button = open_with(Some(&custom), None);
    let picker = open_with(None, Some(&custom));

    assert_eq!(plain.corners, stock.popup.panel.corners, "stock chrome");
    assert_eq!(
        button.corners, custom.popup.panel.corners,
        "the button's chrome"
    );
    assert_eq!(
        picker.corners, stock.popup.panel.corners,
        "the picker's own"
    );
    assert_eq!(plain.preview, stock.chip_size, "stock preview");
    assert_eq!(button.preview, stock.chip_size, "the picker kept its own");
    assert_eq!(picker.preview, custom.chip_size, "the picker's style");

    // Two edges of padding (19 - 8) * 2 = 22; the bars row grows by the preview's 30.
    let padding = custom.popup.padding.sums().h - stock.popup.padding.sums().h;
    assert_eq!(button.height - plain.height, padding);
    assert_eq!(picker.height - plain.height, 30.0);
}

/// The chip records before the panel, and shows the color a press inside made in the press's frame,
/// for a caller that adopts each color and one that adopts on the commit; the panel closed, it shows
/// the bound one.
#[test]
fn the_chip_shows_what_the_panel_picks() {
    let id = WidgetId::from_hash("color-button-chip");
    let start = RgbaF32::hex(0x4cd3ff);
    for deferred in [false, true] {
        let mut h = harness();
        let mut color = start;
        let mut frame = |h: &mut ButtonHarness| {
            let show = |ui: &mut Ui<Edit<RgbaF32>>, &color: &RgbaF32| record(ui, id, color);
            if deferred {
                Given::deferred(h, &mut color, show)
            } else {
                Given::live(h, &mut color, show)
            }
        };
        let chip = |h: &ButtonHarness| color_swatch::test_internals::color_of(h, id);
        frame(&mut h);
        click_chip(&mut h, |h| {
            frame(h);
        });
        assert_eq!(chip(&h), RgbaF16::of(start), "{deferred}: premise");

        h.press(id.with("picker").with("hue"), PointerButton::Left);
        let given = frame(&mut h);
        let [Edit::Changed(pressed)] = given.0[..] else {
            panic!("{deferred}: {given:?}");
        };
        assert_ne!(pressed, start, "{deferred}: premise");
        assert_eq!(chip(&h), RgbaF16::of(pressed), "{deferred}");

        h.command(|commands| ColorButton::close(commands, id));
        frame(&mut h);
        let bound = if deferred { start } else { pressed };
        assert_eq!(chip(&h), RgbaF16::of(bound), "{deferred}: closed");
    }
}
