use crate::host::harness::Harness;
use crate::internals::panic_probe;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::color::{self, RgbaF32};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::math::domain::test_internals::assert_close;
use crate::theme::Theme;
use crate::theme::color_picker::ColorPickerTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_picker::picker_state::PickerState;
use crate::widgets::color_picker::swatch_row::SwatchRow;
use crate::widgets::color_surface::ColorSurface;
use crate::widgets::color_swatch;
use crate::widgets::drag_value::DragValue;
use crate::widgets::radio_group::option_id;
use crate::widgets::text_edit::TextEdit;
use glam::{UVec2, Vec2};

fn harness() -> Harness {
    Harness::new(UVec2::new(320, 460))
}

fn frame(h: &mut Harness, id: WidgetId, color: &mut RgbaF32) -> ValueResponse {
    h.frame_value(|ui| ColorPicker::new(color).alpha(true).id(id).show(ui))
}

/// A bound color that is not finite is refused where the app passes it.
#[test]
fn a_bound_color_that_is_not_finite_is_refused() {
    let mut color = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
    let rule = color::CHANNEL_RULE;
    let line = line!() + 1;
    let site = panic_probe::panic_site(rule, || drop(ColorPicker::new(&mut color)));
    assert_eq!(site, format!("{}:{line}", file!()));
}

/// Black has no hue; dragging the value to the bottom and back must return to the starting hue.
#[test]
fn the_hue_survives_black() {
    let id = WidgetId::from_hash("picker-hue-survives-black");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    frame(&mut h, id, &mut color);
    let start = color;

    h.press(Vec2::new(100.0, 80.0), PointerButton::Left);
    frame(&mut h, id, &mut color);
    h.drag_to(Vec2::new(1.0, 300.0));
    frame(&mut h, id, &mut color);
    assert_eq!(color.to_srgba8().r, 0, "dragged past the bottom is black");
    assert_eq!(color.to_srgba8().b, 0);

    h.drag_to(Vec2::new(190.0, 4.0));
    frame(&mut h, id, &mut color);
    h.release(PointerButton::Left);
    frame(&mut h, id, &mut color);
    let started = ColorCoords::from_color(start, ColorModel::Okhsv, 0.0).hue();
    let ended = ColorCoords::from_color(color, ColorModel::Okhsv, 0.0).hue();
    assert_close(
        ended,
        started,
        1e-6,
        "the hue goes through an f32 Okhsv round trip, an ulp at 0.62",
    );
}

#[test]
fn an_outside_edit_re_seeds_the_axes() {
    let id = WidgetId::from_hash("picker-outside-edit");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    frame(&mut h, id, &mut color);

    color = RgbaF32::hex(0xff8800);
    let edges = frame(&mut h, id, &mut color);
    assert!(
        !edges.changed,
        "the picker does not rewrite what it was handed"
    );
    assert_eq!(color.to_srgba8().r, 0xff, "and it keeps the color intact");

    h.press(Vec2::new(206.0, 1.0), PointerButton::Left);
    frame(&mut h, id, &mut color);
    let picked = color.to_srgba8();
    assert!(
        picked.r > picked.g && picked.g > picked.b,
        "an orange: {picked:?}"
    );
}

/// Opacity leaves the color channels untouched (pure blue is outside the Okhsv cube).
#[test]
fn opacity_leaves_the_color_alone() {
    let id = WidgetId::from_hash("picker-alpha-only");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x0000ff);
    frame(&mut h, id, &mut color);
    let before = color.to_srgba8();

    h.press(
        Vec2::new(120.0, 160.0 + 6.0 + 14.0 + 6.0 + 7.0),
        PointerButton::Left,
    );
    frame(&mut h, id, &mut color);
    let after = color.to_srgba8();
    assert_eq!(
        (after.r, after.g, after.b),
        (before.r, before.g, before.b),
        "pure blue must survive an opacity drag",
    );
}

#[test]
fn the_model_switch_keeps_the_color() {
    let id = WidgetId::from_hash("picker-model-switch");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    h.frame(|ui| {
        ColorPicker::new(&mut color)
            .model(ColorModel::Hsv)
            .id(id)
            .show(ui);
    });
    let pinned = color;
    h.frame(|ui| {
        ColorPicker::new(&mut color)
            .model(ColorModel::Okhsv)
            .id(id)
            .show(ui);
    });
    assert_eq!(color, pinned, "a pinned model change is not an edit");
}

/// The other model reads its axes from the color, not from the axes the first one clamped it to:
/// (2, 0.5, 0) is out of sRGB, and its Okhsv axes give a color of another hue. By the switch and by
/// a pin alike, as the settled axes too.
#[test]
fn the_model_switch_reads_the_color_itself() {
    let id = WidgetId::from_hash("picker-model-wide");
    let wide = RgbaF32::new(2.0, 0.5, 0.0, 1.0);
    let okhsv = ColorCoords::from_color(wide, ColorModel::Okhsv, 0.0);
    let want = ColorCoords::from_color(wide, ColorModel::Hsv, okhsv.hue());
    assert_ne!(okhsv.with_model(ColorModel::Hsv).hue(), want.hue());
    for pinned in [false, true] {
        let mut h = harness();
        let mut color = wide;
        frame(&mut h, id, &mut color);
        assert_eq!(h.state::<PickerState>(id).unwrap().coords, okhsv);
        if pinned {
            h.frame(|ui| {
                let picker = ColorPicker::new(&mut color).alpha(true).id(id);
                picker.model(ColorModel::Hsv).show(ui);
            });
        } else {
            h.click(option_id(id.with("models"), 1));
            frame(&mut h, id, &mut color);
        }
        let state = h.state::<PickerState>(id).unwrap();
        assert_eq!(state.coords, want, "pinned {pinned}");
        assert_eq!(state.settled_coords(), want, "pinned {pinned}");
        assert_eq!(color, wide, "pinned {pinned}");
    }
}

/// The channel boxes share one width regardless of digits.
#[test]
fn the_channel_boxes_are_one_fixed_width() {
    let id = WidgetId::from_hash("picker-fixed-values");
    let mut h = harness();
    let mut color = RgbaF32::from_srgba8(SrgbaU8::rgb(9, 9, 9));
    let widths = |h: &mut Harness, color: &mut RgbaF32| {
        h.frame_value(|ui| {
            ColorPicker::new(color).alpha(true).id(id).show(ui);
            ["R", "G", "B", "S"].map(|name| {
                ui.response_for(id.with(name).with("value"))
                    .layout_rect
                    .expect("the value box laid out")
                    .size
                    .w
            })
        })
    };
    frame(&mut h, id, &mut color);
    frame(&mut h, id, &mut color);
    let narrow = widths(&mut h, &mut color);
    assert!(narrow[0] > 0.0, "the boxes have a width at all");
    for (name, width) in ["R", "G", "B", "S"].iter().zip(narrow) {
        assert_eq!(width, narrow[0], "{name} is a different width");
    }

    color = RgbaF32::from_srgba8(SrgbaU8::rgb(200, 211, 255));
    frame(&mut h, id, &mut color);
    let wide = widths(&mut h, &mut color);
    assert_eq!(wide, narrow, "the boxes followed their digits");
}

#[derive(Debug)]
struct Measured {
    field: f32,
    swatch: f32,
    gap: f32,
}

/// `.style(..)` reaches the arranged field, swatches and panel gap, and a caller's `.gap(..)` wins.
#[test]
fn the_style_reaches_the_panel_and_a_caller_gap_wins() {
    let stock = Theme::stock(ColorScheme::Dark).color_picker;
    let custom = ColorPickerTheme {
        field_height: stock.field_height + 30.0,
        swatch_size: stock.swatch_size + 7.0,
        gap: stock.gap + 5.0,
        ..stock.clone()
    };
    let measure = |style: Option<&ColorPickerTheme>, caller_gap: Option<f32>| {
        let id = WidgetId::from_hash("picker-style");
        let mut h = harness();
        let mut color = RgbaF32::hex(0x4cd3ff);
        let given = [color];
        h.frame(|ui| {
            let mut picker = ColorPicker::new(&mut color)
                .swatches(SwatchRow::Fixed(&given))
                .style(style)
                .id(id);
            if let Some(g) = caller_gap {
                picker = picker.gap(g);
            }
            picker.show(ui);
        });
        let rect = |id: WidgetId| h.rect(id).expect("arranged");
        let field = rect(id.with("field"));
        Measured {
            field: field.size.h,
            swatch: rect(id.with("swatch").with(0_usize)).size.w,
            gap: rect(id.with("bars")).min.y - field.max().y,
        }
    };

    let plain = measure(None, None);
    let styled = measure(Some(&custom), None);
    assert_eq!(plain.field, stock.field_height);
    assert_eq!(styled.field, custom.field_height);
    assert_eq!(plain.swatch, stock.swatch_size);
    assert_eq!(styled.swatch, custom.swatch_size);
    assert_eq!(plain.gap, stock.gap);
    assert_eq!(styled.gap, custom.gap);
    assert_ne!(styled.field, plain.field);
    assert_ne!(styled.swatch, plain.swatch);
    assert_ne!(styled.gap, plain.gap);

    let caller = measure(Some(&custom), Some(1.0));
    assert_eq!(caller.gap, 1.0, "a caller's gap wins over the style's");
}

/// Readouts show the bound color, not the axes' clamped reading, and a channel edit keeps the others.
#[test]
fn the_readouts_and_channel_edits_start_from_the_bound_color() {
    let id = WidgetId::from_hash("picker-bound-readout");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x0000ff);
    frame(&mut h, id, &mut color);
    frame(&mut h, id, &mut color);
    assert_eq!(
        TextEdit::draft(h.ui(), id.with("hex")),
        Some("#0000FF"),
        "the hex field shows the bound color"
    );

    let r_value = h.center_of(id.with("R").with("value"));
    h.press(id.with("R").with("value"), PointerButton::Left);
    frame(&mut h, id, &mut color);
    h.drag_to(r_value + Vec2::new(30.0, 0.0));
    frame(&mut h, id, &mut color);
    h.release(PointerButton::Left);
    frame(&mut h, id, &mut color);
    let got = color.to_srgba8();
    assert_eq!(
        (got.r, got.g, got.b),
        (30, 0, 255),
        "a step a pixel on R, G and B kept"
    );
}

/// The swatch row is hidden by default and under `SwatchRow::None`, shows the sixteen presets
/// under `History`, and the app's own colors under `Fixed`.
#[test]
fn the_swatch_row_shows_only_when_asked() {
    const OWN: [RgbaF32; 2] = [RgbaF32::WHITE, RgbaF32::BLACK];
    let id = WidgetId::from_hash("picker-history");
    for (label, row, swatches) in [
        ("default", None, None),
        ("none", Some(SwatchRow::None), None),
        ("history", Some(SwatchRow::History), Some(16)),
        ("fixed", Some(SwatchRow::Fixed(&OWN)), Some(2)),
    ] {
        let mut h = harness();
        let mut color = RgbaF32::hex(0x4cd3ff);
        h.frame(|ui| {
            let mut picker = ColorPicker::new(&mut color).id(id);
            if let Some(row) = row {
                picker = picker.swatches(row);
            }
            picker.show(ui);
        });
        let row = h
            .node_of(id.with("swatches"))
            .map(|row| h.ui().tree(row.plane.layer).children(row.node).count());
        assert_eq!(row, swatches, "{label}");
    }
}

/// Keyboard nudges commit but stay out of the history.
#[test]
fn keyboard_nudges_leave_the_history_alone() {
    let id = WidgetId::from_hash("picker-nudges");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    let frame = |h: &mut Harness, color: &mut RgbaF32| {
        h.frame_value(|ui| {
            ColorPicker::new(color)
                .swatches(SwatchRow::History)
                .id(id)
                .show(ui)
                .committed
        })
    };
    frame(&mut h, &mut color);
    frame(&mut h, &mut color);
    h.click(Vec2::new(100.0, 60.0));
    frame(&mut h, &mut color);
    let row = h.state::<PickerState>(id).unwrap().history.peek().to_vec();
    assert_eq!(row[0], color, "the click is a pick");

    let mut committed = 0;
    for _ in 0..16 {
        h.key(Key::ArrowRight);
        committed += usize::from(frame(&mut h, &mut color));
    }
    assert!(committed > 0, "premise: a nudge commits");
    assert_eq!(h.state::<PickerState>(id).unwrap().history.peek(), &*row);

    // The same in a channel's value: each Up on the R chip commits a shade, none a pick.
    let red = id.with("R").with("value");
    h.ui_mut().set_focus(red);
    frame(&mut h, &mut color);
    let before = color;
    let mut committed = 0;
    for _ in 0..16 {
        h.key(Key::ArrowUp);
        committed += usize::from(frame(&mut h, &mut color));
    }
    assert_eq!(committed, 16, "premise: each nudge of the R value commits");
    assert_ne!(color, before, "premise: the nudges moved red");
    assert_eq!(h.state::<PickerState>(id).unwrap().history.peek(), &*row);

    // A value typed into the R editor and committed is a pick.
    h.key(Key::Char('9'));
    frame(&mut h, &mut color);
    h.key(Key::Enter);
    assert!(frame(&mut h, &mut color), "the typed value commits");
    assert_eq!(color.to_srgba8().r, 9);
    let history = h.state::<PickerState>(id).unwrap().history.peek().to_vec();
    assert_eq!(history[0], color, "a typed value is a pick");
    assert_eq!(history[1..], row[..history.len() - 1]);
}

/// The hex field edits a draft of its own: a blur on the shown text, or on a text spelling the
/// shown color, commits nothing; Enter on another color writes it at once; Escape drops the draft
/// and shows the color again.
#[test]
fn the_hex_field_commits_a_typed_color_and_nothing_else() {
    let id = WidgetId::from_hash("picker-hex-draft");
    let hex = id.with("hex");
    let mut h = harness();
    let mut color = RgbaF32::hex(0x4cd3ff);
    frame(&mut h, id, &mut color);
    h.ui_mut().set_focus(hex);
    frame(&mut h, id, &mut color);
    h.ui_mut().clear_focus();
    frame(&mut h, id, &mut color).assert_signals(false, false, "an unchanged blur");

    let retype = |h: &mut Harness, color: &mut RgbaF32, text: &str, end: Key| {
        h.ui_mut().set_focus(hex);
        frame(h, id, color);
        h.key(Key::End);
        for _ in 0..7 {
            h.key(Key::Backspace);
        }
        h.type_text(text);
        frame(h, id, color);
        h.key(end);
        frame(h, id, color)
    };
    retype(&mut h, &mut color, "#4cd3ff", Key::Enter).assert_signals(
        false,
        false,
        "the shown color in lower case",
    );
    assert_eq!(color, RgbaF32::hex(0x4cd3ff));

    // A press on the hex field, then one on the color field: nothing was typed, so the press moves
    // the color, in one commit.
    h.click(hex);
    frame(&mut h, id, &mut color);
    assert_eq!(h.ui().focused(), Some(hex), "premise");
    h.click(id.with("field"));
    let picked = h.frame_passes(|ui| ColorPicker::new(&mut color).alpha(true).id(id).show(ui));
    assert_eq!(picked.count_where(|edit| edit.committed), 1);
    let want = ColorCoords::from_color(RgbaF32::hex(0x4cd3ff), ColorModel::Okhsv, 0.0)
        .with_saturation(0.5)
        .with_value(0.5);
    assert_eq!(color, want.to_color(), "the center of the field");

    assert!(retype(&mut h, &mut color, "#ff8800", Key::Enter).committed);
    assert_eq!(color.to_srgba8(), RgbaF32::hex(0xff8800).to_srgba8());

    // A paste brings the space around it, more than the seven characters a color has.
    retype(&mut h, &mut color, " #0088ff", Key::Enter);
    assert_eq!(color.to_srgba8(), RgbaF32::hex(0x0088ff).to_srgba8());
    assert!(retype(&mut h, &mut color, "#ff8800", Key::Enter).committed);

    retype(&mut h, &mut color, "#0000ff", Key::Escape).assert_signals(false, false, "Escape");
    assert_eq!(color.to_srgba8(), RgbaF32::hex(0xff8800).to_srgba8());
    frame(&mut h, id, &mut color);
    assert_eq!(
        TextEdit::draft(h.ui(), hex),
        Some("#FF8800"),
        "the draft dropped"
    );
}

/// A gesture that leaves the color as it was reports nothing and adds no swatch: a click on the
/// swatch of the current color, the hue bar over black and over a gray, whose bits stay though the
/// conversion gives them back an ulp off, and a channel's editor opened and left.
#[test]
fn a_gesture_that_keeps_the_color_commits_nothing() {
    #[derive(Clone, Copy, Debug)]
    enum Gesture {
        Swatch,
        Hue,
        OpenAndLeave,
    }
    for (start, gesture) in [
        (0x4cd3ff, Gesture::Swatch),
        (0x000000, Gesture::Hue),
        (0x808080, Gesture::Hue),
        (0x4cd3ff, Gesture::OpenAndLeave),
    ] {
        let label = format!("{start:06x} {gesture:?}");
        let id = WidgetId::from_hash("picker-keeps");
        let mut h = harness();
        let mut color = RgbaF32::hex(start);
        let frame = |h: &mut Harness, color: &mut RgbaF32| {
            h.frame_passes(|ui| {
                ColorPicker::new(color)
                    .swatches(SwatchRow::History)
                    .id(id)
                    .show(ui)
            })
        };
        // The color is in the row, yet not at its front, where a pick would move it.
        let mut row = vec![RgbaF32::WHITE, color];
        frame(&mut h, &mut color);
        h.ui_mut().with_state::<PickerState, _>(id, |_, state| {
            for color in row.iter().rev() {
                state.history.push(*color);
            }
            row = state.history.peek().to_vec();
        });
        frame(&mut h, &mut color);
        let mut passes = Vec::new();
        match gesture {
            Gesture::Swatch => {
                h.click(id.with("swatch").with(1_usize));
                passes.push(frame(&mut h, &mut color));
            }
            Gesture::Hue => {
                let bar = h.rect(id.with("hue")).expect("the hue bar");
                h.press(id.with("hue"), PointerButton::Left);
                passes.push(frame(&mut h, &mut color));
                h.drag_to(bar.center() + Vec2::new(40.0, 0.0));
                passes.push(frame(&mut h, &mut color));
                h.release(PointerButton::Left);
                passes.push(frame(&mut h, &mut color));
            }
            Gesture::OpenAndLeave => {
                let red = id.with("R").with("value");
                h.click(red);
                passes.push(frame(&mut h, &mut color));
                passes.push(frame(&mut h, &mut color));
                assert!(DragValue::is_editing(h.ui(), red), "{label}: premise");
                h.ui_mut().clear_focus();
                passes.push(frame(&mut h, &mut color));
            }
        }
        passes.push(frame(&mut h, &mut color));
        for frame in &passes {
            assert_eq!(
                frame.count_where(|e| e.changed || e.committed),
                0,
                "{label}: {frame:?}"
            );
        }
        assert_eq!(color, RgbaF32::hex(start), "{label}: bit for bit");
        assert_eq!(
            h.state::<PickerState>(id).unwrap().history.peek(),
            &*row,
            "{label}"
        );
    }
}

/// Live, and for a caller that adopts a color only on the commit: a drag of the field commits once,
/// on the release, with the color it reached, and black keeps the hue the bar gave it, past a red
/// typed over it and dropped.
#[test]
fn a_field_drag_commits_once_and_black_keeps_a_given_hue() {
    let id = WidgetId::from_hash("picker-drag-once");
    for deferred in [false, true] {
        let mut h = harness();
        let start = RgbaF32::hex(0x4cd3ff);
        let mut color = start;
        let frame = |h: &mut Harness, color: &mut RgbaF32| {
            h.frame_passes(|ui| {
                let mut draft = *color;
                let edges = ColorPicker::new(&mut draft).id(id).show(ui);
                if edges.committed || !deferred {
                    *color = draft;
                }
                edges
            })
        };
        frame(&mut h, &mut color);
        h.press(Vec2::new(100.0, 80.0), PointerButton::Left);
        assert_eq!(frame(&mut h, &mut color).count_where(|e| e.committed), 0);
        h.drag_to(Vec2::new(150.0, 40.0));
        assert_eq!(frame(&mut h, &mut color).count_where(|e| e.committed), 0);
        assert_eq!(color == start, deferred, "a live caller sees each step");
        h.release(PointerButton::Left);
        let released = frame(&mut h, &mut color);
        assert_eq!(released.count_where(|e| e.committed), 1, "{deferred}");
        assert_ne!(color, start, "{deferred}");
        let coords = h.state::<PickerState>(id).unwrap().coords;
        assert_eq!(coords.to_color(), color, "{deferred}: the axes made it");

        let mut h = harness();
        let mut color = RgbaF32::hex(0x000000);
        let hue_of = |h: &Harness| h.state::<PickerState>(id).unwrap().coords.hue();
        frame(&mut h, &mut color);
        h.click(id.with("hue"));
        frame(&mut h, &mut color);
        let hue = hue_of(&h);
        assert!(hue > 0.0, "premise: the bar moved the hue");
        h.ui_mut().set_focus(id.with("R").with("value"));
        h.key(Key::Char('9'));
        frame(&mut h, &mut color);
        assert_ne!(hue_of(&h), hue, "premise: the typed red has its own hue");
        h.key(Key::Escape);
        frame(&mut h, &mut color);
        assert_eq!(color, RgbaF32::hex(0x000000), "{deferred}");
        assert_eq!(hue_of(&h), hue, "{deferred}");
    }
}

/// A drag the panel is disabled under leaves its color uncommitted, and the next gesture starts
/// from there: Escape in an untouched editor keeps that color, and a pick of the color from before the
/// drag is a change that commits.
#[test]
fn a_dropped_drag_settles_where_it_left_the_color() {
    let id = WidgetId::from_hash("picker-dropped-drag");
    let start = RgbaF32::hex(0x4cd3ff);
    let given = [start];
    let mut h = harness();
    let mut color = start;
    let frame = |h: &mut Harness, color: &mut RgbaF32, disabled: bool| {
        h.frame_value(|ui| {
            ColorPicker::new(color)
                .swatches(SwatchRow::Fixed(&given))
                .id(id)
                .disabled(disabled)
                .show(ui)
        })
    };
    frame(&mut h, &mut color, false);
    h.press(Vec2::new(100.0, 80.0), PointerButton::Left);
    assert!(!frame(&mut h, &mut color, false).committed);
    assert!(!frame(&mut h, &mut color, true).committed);
    h.release(PointerButton::Left);
    assert!(!frame(&mut h, &mut color, true).committed);
    frame(&mut h, &mut color, false);
    let left = color;
    assert_ne!(left, start, "premise: the drag moved it");

    DragValue::start_editing(h.ui_mut(), id.with("R").with("value"));
    frame(&mut h, &mut color, false);
    for _ in 0..2 {
        h.key(Key::Escape);
        frame(&mut h, &mut color, false);
    }
    assert_eq!(color, left, "nothing was typed");

    h.click(id.with("swatch").with(0_usize));
    frame(&mut h, &mut color, false).assert_signals(true, true, "the pick");
    assert_eq!(color, start);
}

/// Escape in a channel's editor brings back the color and the axes bit for bit, where the editor
/// itself holds a rounded number: a hue of 223.7° shows 224.
#[test]
fn escape_in_a_channel_restores_the_exact_color() {
    let id = WidgetId::from_hash("picker-channel-escape");
    for (channel, alpha_on) in [
        ("H", true),
        ("S", true),
        ("R", true),
        ("A", true),
        ("V", false),
    ] {
        let mut h = harness();
        let mut color = ColorCoords::new(ColorModel::Okhsv, 0.6214, 0.437, 0.613)
            .to_color()
            .with_alpha(0.333);
        let frame = |h: &mut Harness, color: &mut RgbaF32| {
            h.frame_value(|ui| ColorPicker::new(color).alpha(alpha_on).id(id).show(ui))
        };
        frame(&mut h, &mut color);
        let start = color;
        let coords = h.state::<PickerState>(id).unwrap().coords;
        h.ui_mut().set_focus(id.with(channel).with("value"));
        h.key(Key::Char('9'));
        frame(&mut h, &mut color);
        assert_ne!(color, start, "{channel}: premise: 9 moved it");
        h.key(Key::Escape);
        frame(&mut h, &mut color).assert_signals(true, false, channel);
        assert_eq!(color, start, "{channel}");
        assert_eq!(
            h.state::<PickerState>(id).unwrap().coords,
            coords,
            "{channel}"
        );
    }
}

/// A swatch gives its opacity only to a panel that edits one: an opaque red over a color of
/// opacity 0.5 makes it 1.0 with the alpha bar and leaves 0.5 without.
#[test]
fn a_swatch_gives_its_opacity_only_where_it_shows() {
    let given = [RgbaF32::hex(0xff0000)];
    let id = WidgetId::from_hash("picker-swatch-alpha");
    for (alpha_on, want) in [(true, 1.0), (false, 0.5)] {
        let mut h = harness();
        let mut color = RgbaF32::hex(0x4cd3ff).with_alpha(0.5);
        let mut record = |h: &mut Harness| {
            h.frame_value(|ui| {
                ColorPicker::new(&mut color)
                    .alpha(alpha_on)
                    .swatches(SwatchRow::Fixed(&given))
                    .id(id)
                    .show(ui)
            })
        };
        record(&mut h);
        h.click(id.with("swatch").with(0_usize));
        record(&mut h).assert_signals(true, true, "the pick");
        assert_eq!(color, given[0].with_alpha(want), "alpha {alpha_on}");
    }
}

/// A channel edit writes its own channel alone, exactly: B stepped from 0.25, byte 137, is byte
/// 138's value, and a red past 1 and a green between two bytes stay.
#[test]
fn a_channel_edit_keeps_the_others_exact() {
    let id = WidgetId::from_hash("picker-channel-exact");
    let mut h = harness();
    let mut color = RgbaF32::new(2.0, 0.5, 0.25, 1.0);
    frame(&mut h, id, &mut color);
    h.ui_mut().set_focus(id.with("B").with("value"));
    h.key(Key::ArrowUp);
    frame(&mut h, id, &mut color).assert_signals(true, true, "the step");
    let byte = RgbaF32::from_srgba8(SrgbaU8::rgb(0, 0, 138)).b;
    assert_ne!(byte, 0.25, "premise: it moved");
    assert_eq!(color, RgbaF32::new(2.0, 0.5, byte, 1.0));
}

/// A chip scrubbed out and back gives the color and the axes back bit for bit and commits nothing,
/// though the chip shows a rounded number, and though pure blue lies outside the Okhsv cube.
#[test]
fn a_chip_scrubbed_out_and_back_leaves_the_color() {
    let id = WidgetId::from_hash("picker-out-and-back");
    let between = RgbaF32::new(0.2, 0.3, 0.4, 0.333);
    let past = RgbaF32::new(2.0, 0.5, 0.25, 1.0);
    let blue = RgbaF32::hex(0x0000ff);
    for (start, chip, alpha_on) in [
        (between, "R", true),
        (between, "G", true),
        (between, "B", true),
        (between, "A", true),
        (between, "H", true),
        (between, "S", true),
        (between, "V", false),
        (past, "B", true),
        (blue, "H", true),
    ] {
        let label = format!("{start:?} {chip}");
        let mut h = harness();
        let mut color = start;
        let mut commits = 0;
        let mut frame = |h: &mut Harness| {
            let passes =
                h.frame_passes(|ui| ColorPicker::new(&mut color).alpha(alpha_on).id(id).show(ui));
            commits += passes.count_where(|edges| edges.committed);
            (color, commits)
        };
        assert_eq!(frame(&mut h), (start, 0), "{label}");
        let coords = h.state::<PickerState>(id).unwrap().coords;
        let at = h.center_of(id.with(chip).with("value"));
        h.press(at, PointerButton::Left);
        h.drag_to(at + Vec2::new(-12.0, 0.0));
        assert_ne!(frame(&mut h).0, start, "{label}: premise: out");
        h.hover(at);
        assert_eq!(frame(&mut h), (start, 0), "{label}: back");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h), (start, 0), "{label}: released");
        assert_eq!(
            h.state::<PickerState>(id).unwrap().coords,
            coords,
            "{label}"
        );
    }
}

/// A press on a surface that ends the edit of a value is an edit of its own, after the value's
/// commit: R typed as 12 over (76, 211, 255) and a press on the center of the field commit
/// (12, 211, 255), then that color's hue at half the saturation and value, and an opacity typed
/// before a press on the hue bar stays. The release comes in the press's frame or in a later one.
#[test]
fn a_press_that_ends_a_value_edit_commits_after_it() {
    let id = WidgetId::from_hash("picker-press-ends-edit");
    let start = RgbaF32::hex(0x4cd3ff);
    for one_frame in [true, false] {
        for (chip, surface) in [("R", "field"), ("A", "hue")] {
            let label = format!("{chip} then {surface}, in one frame: {one_frame}");
            let mut h = harness();
            let mut color = start;
            let mut commits = Vec::new();
            let mut frame = |h: &mut Harness| {
                h.frame(|ui| {
                    if ColorPicker::new(&mut color)
                        .alpha(true)
                        .id(id)
                        .show(ui)
                        .committed
                    {
                        commits.push(color);
                    }
                });
            };
            frame(&mut h);
            h.ui_mut().set_focus(id.with(chip).with("value"));
            for digit in ['1', '2'] {
                h.key(Key::Char(digit));
                frame(&mut h);
            }
            h.press(id.with(surface), PointerButton::Left);
            if !one_frame {
                frame(&mut h);
                frame(&mut h);
            }
            h.release(PointerButton::Left);
            frame(&mut h);
            frame(&mut h);

            let typed = if chip == "R" {
                let red = RgbaF32::from_srgba8(SrgbaU8::rgb(12, 0, 0)).r;
                RgbaF32::new(red, start.g, start.b, 1.0)
            } else {
                start.with_alpha(0.12)
            };
            let coords = ColorCoords::from_color(typed, ColorModel::Okhsv, 0.0);
            let pressed = match surface {
                "field" => coords.with_saturation(0.5).with_value(0.5),
                _ => coords.with_hue(0.5),
            };
            let want = [typed, pressed.to_color().with_alpha(typed.a)];
            assert_eq!(commits, want, "{label}");
        }
    }
}

/// What records before a control shows what the control wrote in the same frame: a press on the hue
/// bar leaves the field built at the new hue and the preview in the new color, for a caller that
/// adopts each color and one that adopts on the commit. A drag cut off by the panel's disabling
/// gives the second one its color back, and the next frame asks for no other.
#[test]
fn a_press_shows_in_what_records_before_it() {
    let id = WidgetId::from_hash("picker-shows-press");
    let start = RgbaF32::hex(0x4cd3ff);
    for deferred in [false, true] {
        let mut h = harness();
        let mut color = start;
        let mut last = start;
        let mut frame = |h: &mut Harness, disabled: bool| {
            h.frame(|ui| {
                let mut draft = color;
                let edit = ColorPicker::new(&mut draft)
                    .id(id)
                    .disabled(disabled)
                    .show(ui);
                last = draft;
                if edit.committed || !deferred {
                    color = draft;
                }
            });
            last
        };
        let hue_of = |h: &Harness| {
            h.state::<ColorSurface<(ColorModel, f32)>>(id.with("field"))
                .and_then(ColorSurface::built_key)
                .expect("the field built its texture")
                .1
        };
        let _ = frame(&mut h, false);
        assert_ne!(hue_of(&h), 0.5, "premise");

        h.press(id.with("hue"), PointerButton::Left);
        let pressed = frame(&mut h, false);
        let want = ColorCoords::from_color(start, ColorModel::Okhsv, 0.0).with_hue(0.5);
        assert_eq!(pressed, want.to_color(), "{deferred}");
        assert_eq!(hue_of(&h), 0.5, "{deferred}");
        let preview = color_swatch::test_internals::color_of(&h, id.with("preview"));
        assert_eq!(preview, pressed.to_f16(), "{deferred}");

        let cut = frame(&mut h, true);
        assert_eq!(cut, if deferred { start } else { pressed }, "{deferred}");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, false), cut, "{deferred}");
    }
}
