//! Per-widget fixtures: the smallest scene exercising one widget's render path.

use palantir::glam::{UVec2, Vec2};
use palantir::{
    AnimationSpec, Axis, Block, Border, Button, Checkbox, Chrome, ColorCoords, ColorField,
    ColorModel, ColorPicker, ColorScheme, ColorStrip, ComboBox, Configure, Corners, DragValue,
    Image, InputEvent, Key, KeyText, Modal, Paint, Panel, ProgressBar, RadioGroup, RadioLook, Rect,
    RgbaF32, Shape, SizeSpec, Sizing, Slider, Spinner, SrgbaU8, SwatchRow, Switch, Text, TextEdit,
    Ui,
};

use crate::fixtures;
use crate::fixtures::DARK_BG;
use crate::golden_name::GoldenName;

use crate::theme;
use crate::visual_rig::VisualRig;

/// A well padded by `p` and filling the surface around `body`.
fn padded(ui: &mut Ui, p: f32, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .id_salt("well")
        .padding(p)
        .size(SizeSpec::FILL)
        .show(ui, body);
}

/// A transparent fill rounded by `corners` under a green border `width` wide.
fn green_rim(width: f32, corners: Corners) -> Chrome {
    Chrome::rounded(RgbaF32::TRANSPARENT, corners).with_border(Border::new(
        RgbaF32::from_srgba8(SrgbaU8::rgb(0, 255, 0)),
        width,
    ))
}

/// `panel` clipping a black child that fills it to its own rounded background.
fn rounded_clip(ui: &mut Ui, panel: Panel) {
    panel.clip_rounded().show(ui, |ui| {
        Block::new()
            .id_salt("inner")
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(RgbaF32::BLACK))
            .show(ui);
    });
}

#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn button_hello_matches_golden() {
    GoldenName::ButtonHello.assert_scene(UVec2::new(256, 96), |ui| {
        Button::new()
            .auto_id()
            .label("hello")
            .size(SizeSpec::FILL)
            .show(ui);
    });
}

/// Rounded-rect SDF AA: solid fill, border, corner radius, in a darker scene.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn frame_filled_with_border_matches_golden() {
    GoldenName::FrameFilledWithBorder.assert_scene(UVec2::new(220, 140), |ui| {
        padded(ui, 20.0, |ui| {
            Block::new()
                .id_salt("card")
                .size(SizeSpec::FILL)
                .chrome(
                    Chrome::rounded(RgbaF32::srgb(0.20, 0.30, 0.55), Corners::all(16.0))
                        .with_border(Border::new(RgbaF32::srgb(0.65, 0.80, 1.00), 2.0)),
                )
                .show(ui);
        });
    });
}

/// A border paints inside its rect. On a pixel-aligned rect SDF coverage is
/// exactly 0 or 1, so the middle row reads: clear, border for its width, fill.
#[test]
fn a_border_paints_inside_the_rect() {
    let image = VisualRig::new(UVec2::new(20, 20))
        .clear(RgbaF32::BLACK)
        .frame(|ui| {
            fixtures::canvas(ui, |ui| {
                ui.add_shape(
                    Shape::rect().at(Rect::new(4.0, 4.0, 12.0, 12.0)),
                    Paint::from(RgbaF32::srgb(1.0, 0.0, 0.0))
                        .with_border(Border::new(RgbaF32::WHITE, 2.0)),
                );
            });
        })
        .image;
    let clear = SrgbaU8::rgb(0, 0, 0);
    let border = SrgbaU8::rgb(255, 255, 255);
    let fill = SrgbaU8::rgb(255, 0, 0);
    let expected: Vec<_> = (0..20)
        .map(|x| match x {
            4..=5 | 14..=15 => border,
            6..=13 => fill,
            _ => clear,
        })
        .collect();
    let row: Vec<_> = (0..20).map(|x| image.texel(UVec2::new(x, 10))).collect();
    assert_eq!(row, expected);
}

/// Rounded clip: pink canvas, a rounded panel (distinct corner radii, 5 px
/// green border), then a black child whose square corners the clip must trim.
/// Distinct radii catch corner-mixing bugs.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn surface_rounded_clips_full_fill_child() {
    GoldenName::SurfaceRoundedClipsFullFillChild.assert_scene(UVec2::new(220, 220), |ui| {
        Panel::vstack()
            .auto_id()
            .size(SizeSpec::FILL)
            .padding(20.0)
            .chrome(Chrome::new(RgbaF32::srgb(1.0, 0.42, 0.72)))
            .show(ui, |ui| {
                let panel = Panel::zstack()
                    .id_salt("rounded")
                    .size(SizeSpec::FILL)
                    .chrome(green_rim(5.0, Corners::new(4.0, 12.0, 20.0, 28.0)));
                rounded_clip(ui, panel);
            });
    });
}

/// A rounded clip that leaves the surface on every side: panel `(-6, -6) .. (194, 144)` over
/// `120x90`, radius 24, of which only the top left arc, about `(18, 18)`, is visible.
fn rounded_clip_partially_offscreen() -> Image {
    VisualRig::new(UVec2::new(120, 90))
        .frame(|ui| {
            fixtures::canvas(ui, |ui| {
                let panel = Panel::zstack()
                    .id_salt("rounded")
                    .at(Vec2::new(-6.0, -6.0))
                    .size((Sizing::fixed(200.0), Sizing::fixed(150.0)))
                    .chrome(green_rim(4.0, Corners::all(24.0)));
                rounded_clip(ui, panel);
            });
        })
        .image
}

/// The mask measures the panel's true rect, not the viewport-clamped scissor: the top left arc
/// cuts out to `DARK_BG`, and the other corners are solid black, where a clamped mask would notch
/// them.
#[test]
fn rounded_clip_partially_offscreen_does_not_bleed_corners() {
    let image = rounded_clip_partially_offscreen();

    // sRGB(0.08, 0.08, 0.10) ~ (20, 20, 25); near-black means all channels
    // well under that.
    let is_near_black = |p: SrgbaU8| p.r < 8 && p.g < 8 && p.b < 8;
    let is_dark_bg = |p: SrgbaU8| p.r > 12 && p.r < 32 && p.b > 12 && p.b < 40;

    // The TL corner is the genuine cutout.
    let tl = image.texel(UVec2::new(0, 0));
    assert!(
        is_dark_bg(tl),
        "TL viewport corner should be DARK_BG (genuine offscreen-arc cutout), got rgba={tl:?}",
    );

    // The other three corners must be solid black.
    for (x, y, label) in [(119, 0, "TR"), (0, 89, "BL"), (119, 89, "BR")] {
        let px = image.texel(UVec2::new(x, y));
        assert!(
            is_near_black(px),
            "{label} viewport corner ({x},{y}) should be black (panel arc is offscreen), \
             got rgba={px:?} — the mask SDF is using the viewport-clamped scissor \
             instead of the panel's true rect.",
        );
    }

    let center = image.texel(UVec2::new(60, 45));
    assert!(
        is_near_black(center),
        "viewport center should be solid black, got rgba={center:?}",
    );
}

/// Pin: the arc a panel leaving the surface on every side still shows.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn rounded_clip_partially_offscreen_matches_golden() {
    GoldenName::RoundedClipPartiallyOffscreen.assert_matches(&rounded_clip_partially_offscreen());
}

/// Two rounded-clip renders of a square child at different sizes, across the backbuffer rebuild
/// a size change makes, probed where the clip decides the pixel.
#[test]
fn rounded_clip_survives_surface_resize() {
    let mut h = VisualRig::new(UVec2::new(120, 120));
    let scene = |ui: &mut Ui| {
        padded(ui, 10.0, |ui| {
            Panel::zstack()
                .id_salt("rounded")
                .size(SizeSpec::FILL)
                .chrome(Chrome::rounded(
                    RgbaF32::srgb(0.2, 0.2, 0.3),
                    Corners::all(8.0),
                ))
                .clip_rounded()
                .show(ui, |ui| {
                    Block::new()
                        .id_salt("square")
                        .size(SizeSpec::FILL)
                        .chrome(Chrome::new(RgbaF32::BLACK))
                        .show(ui);
                });
        });
    };
    // Each render draws: corner (10, 10) is 7.5*sqrt(2) ~ 10.6 px from the arc center (18, 18),
    // outside the 8 px arc, so the child is cut there and it reads clear; the center reads the
    // child.
    let clear = DARK_BG.to_srgba8();
    let child = RgbaF32::BLACK.to_srgba8();
    for size in [UVec2::new(120, 120), UVec2::new(240, 200)] {
        let image = h.size(size).frame(scene).image;
        fixtures::assert_px(
            image.texel(UVec2::new(10, 10)),
            clear,
            format_args!("{size}: the corner outside the arc"),
        );
        fixtures::assert_px(
            image.texel(UVec2::new(size.x / 2, size.y / 2)),
            child,
            format_args!("{size}: the panel's center"),
        );
    }
}

/// ProgressBar at 50%: half-width accent fill over the pill track.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn progress_bar_half_matches_golden() {
    GoldenName::ProgressBarHalf.assert_scene(UVec2::new(220, 60), |ui| {
        padded(ui, 20.0, |ui| {
            ProgressBar::new(0.5).id_salt("pb").show(ui);
        });
    });
}

/// Switch on and off, animation disabled: knob rest positions and the
/// `Canvas` track with its knob placed by `.at`.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn toggle_switch_states_matches_golden() {
    let mut style = theme::fixture(ColorScheme::Dark).switch;
    // At the rest position, with no first-frame transient.
    style.toggle.defaults.transition = AnimationSpec::SNAP;
    GoldenName::ToggleSwitchStates.assert_scene(UVec2::new(220, 110), |ui| {
        Panel::vstack()
            .auto_id()
            .padding(20.0)
            .gap(16.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                for (salt, mut on) in [("on", true), ("off", false)] {
                    Switch::new(&mut on)
                        .id_salt(salt)
                        .label(salt)
                        .style(&style)
                        .show(ui);
                }
            });
    });
}

/// The light theme's still states: buttons, toggles on and off, a field with its placeholder,
/// a slider and a progress bar, at rest, as the light theme holds no motion.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn light_theme_widgets_match_golden() {
    let image = VisualRig::new(UVec2::new(320, 260))
        .color_scheme(ColorScheme::Light)
        .clear(theme::fixture(ColorScheme::Light).window_bg)
        .frame(|ui| {
            Panel::vstack()
                .auto_id()
                .padding(16.0)
                .gap(12.0)
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Panel::hstack().auto_id().gap(8.0).show(ui, |ui| {
                        Button::new().id_salt("apply").label("Apply").show(ui);
                        Button::new()
                            .id_salt("off")
                            .label("Disabled")
                            .disabled(true)
                            .show(ui);
                    });
                    Panel::hstack().auto_id().gap(12.0).show(ui, |ui| {
                        for (salt, mut on) in [("check on", true), ("check off", false)] {
                            Checkbox::new(&mut on).id_salt(salt).label(salt).show(ui);
                        }
                        let mut pick = 0;
                        RadioGroup::new(&mut pick)
                            .id_salt("radio")
                            .show(ui, |ui, options| {
                                options.option(0).label("radio").show(ui);
                            });
                    });
                    let mut segment = 1;
                    RadioGroup::new(&mut segment)
                        .axis(Axis::X)
                        .look(RadioLook::Segment(None))
                        .id_salt("segments")
                        .size((Sizing::fixed(240.0), Sizing::HUG))
                        .show(ui, |ui, options| {
                            for (value, label) in ["Auto", "Light", "Dark"].into_iter().enumerate()
                            {
                                options.option(value).label(label).show(ui);
                            }
                        });
                    Panel::hstack().auto_id().gap(12.0).show(ui, |ui| {
                        for (salt, mut on) in [("on", true), ("off", false)] {
                            Switch::new(&mut on).id_salt(salt).label(salt).show(ui);
                        }
                    });
                    TextEdit::new(&mut String::new())
                        .id_salt("field")
                        .placeholder("Search")
                        .size((Sizing::fixed(200.0), Sizing::HUG))
                        .show(ui);
                    Slider::new(&mut 0.3, 0.0..=1.0).id_salt("slider").show(ui);
                    ProgressBar::new(0.5).id_salt("progress").show(ui);
                });
        })
        .image;
    GoldenName::LightThemeWidgets.assert_matches(&image);
}

/// Spinner at phase 0: a round-capped arc fading from transparent tail to head.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn spinner_matches_golden() {
    GoldenName::Spinner.assert_scene(UVec2::new(80, 80), |ui| {
        padded(ui, 16.0, |ui| {
            Spinner::new().size(48.0).id_salt("sp").show(ui);
        });
    });
}

/// Slider at 30%: two-tone track split at the knob via `Fill` weights.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn slider_thirty_percent_matches_golden() {
    GoldenName::SliderThirtyPercent.assert_scene(UVec2::new(240, 60), |ui| {
        padded(ui, 20.0, |ui| {
            Slider::new(&mut 0.3, 0.0..=1.0).id_salt("sl").show(ui);
        });
    });
}

#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn drag_value_matches_golden() {
    GoldenName::DragValue.assert_scene(UVec2::new(140, 64), |ui| {
        padded(ui, 16.0, |ui| {
            DragValue::new(&mut 42.5)
                .decimals(1)
                .suffix(" px")
                .size((Sizing::fixed(100.0), Sizing::HUG))
                .id_salt("dv")
                .show(ui);
        });
    });
}

/// ComboBox (closed): trigger with the choice and a polyline chevron
/// (font-independent), right via `SpaceBetween`.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn combo_box_closed_matches_golden() {
    let options = ["Apple", "Banana", "Cherry"];
    let mut selected = options[1];
    GoldenName::ComboBoxClosed.assert_scene(UVec2::new(220, 70), |ui| {
        padded(ui, 16.0, |ui| {
            ComboBox::new(&mut selected, options)
                .size((Sizing::fixed(160.0), Sizing::HUG))
                .id_salt("cb")
                .show(ui);
        });
    });
}

/// Modal: a centered card over the dim backdrop in `Layer::Modal`.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn modal_dialog_matches_golden() {
    GoldenName::ModalDialog.assert_scene(UVec2::new(300, 200), |ui| {
        Panel::vstack()
            .auto_id()
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(RgbaF32::srgb(0.35, 0.45, 0.65)))
            .show(ui, |_| {});
        Modal::new().id_salt("m").show(ui, |ui| {
            Text::new("Confirm?").id_salt("mt").show(ui);
        });
    });
}

/// The color field and both bars at one hue, in each model. The only
/// end-to-end check that the CPU texture reaches the screen.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn color_field_and_bars_match_golden() {
    GoldenName::ColorFieldAndBars.assert_scene(UVec2::new(480, 220), |ui| {
        Panel::hstack()
            .auto_id()
            .padding(12.0)
            .gap(16.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                for model in ColorModel::ALL {
                    let mut coords = ColorCoords::from_color(RgbaF32::hex(0x2b7fd4), model, 0.0);
                    Panel::vstack()
                        .id_salt(model)
                        .gap(8.0)
                        .size(SizeSpec::HUG)
                        .show(ui, |ui| {
                            ColorField::new(&mut coords).id_salt("field").show(ui);
                            ColorStrip::hue(&mut coords).id_salt("hue").show(ui);
                            let mut translucent = coords.to_color().with_alpha(0.6);
                            ColorStrip::alpha(&mut translucent)
                                .id_salt("alpha")
                                .show(ui);
                        });
                }
            });
    });
}

/// The whole panel: field, bars, preview chip, channel values, model switch,
/// preset row.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn color_picker_panel_matches_golden() {
    GoldenName::ColorPickerPanel.assert_scene(UVec2::new(280, 500), |ui| {
        let mut color = RgbaF32::hex(0x4cd3ff).with_alpha(0.75);
        padded(ui, 12.0, |ui| {
            ColorPicker::new(&mut color)
                .alpha(true)
                .swatches(SwatchRow::History)
                .id_salt("picker")
                .show(ui);
        });
    });
}

/// The focus ring after a Tab press: on the first card's rounded edge and
/// border, on no other. The second card has no chrome, so its edge is where the
/// ring would paint.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn focus_ring_matches_golden() {
    let mut h = VisualRig::new(UVec2::new(220, 100));
    let scene = |ui: &mut Ui| {
        Panel::hstack()
            .auto_id()
            .padding(16.0)
            .gap(16.0)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Block::new()
                    .id_salt("ringed")
                    .size(SizeSpec::FILL)
                    .focusable(true)
                    .chrome(
                        Chrome::rounded(RgbaF32::srgb(0.20, 0.30, 0.55), Corners::all(10.0))
                            .with_border(Border::new(RgbaF32::srgb(0.65, 0.80, 1.00), 1.0)),
                    )
                    .show(ui);
                Block::new()
                    .id_salt("plain")
                    .size(SizeSpec::FILL)
                    .focusable(true)
                    .show(ui);
            });
    };
    h.frame(scene);
    h.host.on_input(InputEvent::KeyDown {
        key: Key::Tab,
        repeat: false,
        physical: Key::Tab,
        text: KeyText::EMPTY,
    });
    let image = h.frame(scene).image;
    GoldenName::FocusRing.assert_matches(&image);
}

/// The focus ring over a control its content fills: a checked checkbox with no label, whose box
/// is the ring's own accent, wears both bands over the box.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn focus_ring_over_content_matches_golden() {
    let mut h = VisualRig::new(UVec2::new(48, 48));
    let scene = |ui: &mut Ui| {
        let mut checked = true;
        Panel::zstack().auto_id().padding(16.0).show(ui, |ui| {
            Checkbox::new(&mut checked).id_salt("bare").show(ui);
        });
    };
    h.frame(scene);
    h.host.on_input(InputEvent::KeyDown {
        key: Key::Tab,
        repeat: false,
        physical: Key::Tab,
        text: KeyText::EMPTY,
    });
    let image = h.frame(scene).image;
    GoldenName::FocusRingOverContent.assert_matches(&image);
}
