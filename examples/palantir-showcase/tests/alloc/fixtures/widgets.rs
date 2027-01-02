//! One widget or small composition per fixture, each painting the same tree every frame on a strict-zero budget.

use std::convert::Infallible;
use std::time::Duration;

use palantir::glam::{BVec2, UVec2, Vec2};
use palantir::internals::Ui;
use palantir::widget::{Layout, LenReq, MeasureCtx, Measured, PlaceCtx, Room, Widget};
use palantir::{
    Anchor, AnimationSpec, Axis, Block, Button, Checkbox, Chrome, ColorCoords, ColorField,
    ColorPicker, ColorScheme, Configure, Easing, Expander, ExpanderTheme, InputEvent, Menu,
    MenuItem, Modal, Panel, PipLook, PointerButton, Popup, ProgressBar, RadioGroup, RadioLook,
    Rect, RgbaF32, Scroll, Separator, Shortcut, Size, Sizing, Slider, SlotDefaults, Spinner,
    SwatchRow, Switch, Text, TextEdit, TextShaper, Theme, Tooltip, WidgetId,
};
use palantir::{Harness, Recording};
use palantir::{Stack, ThemeSet, UiCommands};

use crate::harness;
use crate::harness::Audit;

#[test]
fn empty_frame_alloc_free() {
    Audit::new().run(|_ui| {});
}

/// A hue drag rewrites the field's texture every frame into the handle's buffer; the scene never settles, so the warmup is fixed.
#[test]
fn color_field_hue_drag_alloc_free() {
    let mut coords = ColorCoords::default();
    Audit::new().warmup(4).run(|ui| {
        coords = coords.with_hue(coords.hue() + 0.01);
        ColorField::new(coords).auto_id().show(ui);
    });
}

/// The whole panel: field, both strips, swatch row and hex field.
#[test]
fn color_picker_alloc_free() {
    let color = RgbaF32::hex(0x4cd3ff);
    Audit::new().text().run(|ui| {
        ColorPicker::new(color)
            .alpha(true)
            .swatches(SwatchRow::History)
            .auto_id()
            .show(ui);
    });
}

/// Reads of two types, many of one, which each pass drops and takes again.
#[test]
fn tracked_reads_alloc_free() {
    let ids: [WidgetId; 32] = std::array::from_fn(|idx| WidgetId::from_hash(("tracked", idx)));
    Audit::new().run(|ui| {
        for id in ids {
            ui.tracked(id, |&id, window| window.is_shown(id));
            ui.tracked((id, 1.0_f32), |&(id, least), window| {
                window.rect(id).map(|rect| rect.size.w >= least)
            });
            Block::new().id(id).size(4.0).show(ui);
        }
    });
}

/// Maps of one closure in a map, each with a row of its own.
#[test]
fn nested_maps_alloc_free() {
    Audit::new().run(|ui| {
        ui.map(
            |_: u32| unreachable!("no input comes"),
            |ui| {
                for idx in 0..32_u32 {
                    ui.map(
                        move |count: u8| idx + u32::from(count),
                        |ui| {
                            let block = Block::new().id_salt(idx).size(4.0).show(ui);
                            block.on_click(ui, |click| click.count);
                        },
                    );
                }
            },
        );
    });
}

#[test]
fn nested_vstack_64_alloc_free() {
    Audit::new().run(|ui| {
        fn rec(ui: &mut Ui, depth: u32) {
            if depth == 0 {
                return;
            }
            Panel::vstack()
                .id_salt(depth)
                .size(Sizing::FILL)
                .show(ui, |ui| rec(ui, depth - 1));
        }
        rec(ui, 64);
    });
}

/// A settled section, open, closed, and closed with its body kept: a shut section must not keep asking for frames, and a kept body records every frame, which would show a per-frame `Vec`.
#[test]
fn expander_alloc_free() {
    for (open, keep_body) in [(false, false), (true, false), (false, true)] {
        Audit::new().run(move |ui| {
            Expander::new("section")
                .auto_id()
                .start_open(open)
                .keep_body(keep_body)
                .show(ui, |ui| {
                    Text::new("body").auto_id().show(ui);
                });
        });
    }
}

/// Mid-tween, the one path that reads a remembered height and clips the body. Driven frame by
/// frame, not through [`Audit::run`], whose loop holds the clock still; one 60 Hz step per frame (a
/// smaller step carries below the animation substep). The long warmup is the reveal settling: a
/// moving `max_size` invalidates the measure cache each frame until its arenas have grown once.
#[test]
fn expander_mid_reveal_alloc_free() {
    let base = Theme::stock(ColorScheme::Dark).widgets.expander;
    let theme = ExpanderTheme {
        defaults: SlotDefaults {
            transition: AnimationSpec::duration(Duration::from_secs(60), Easing::Linear),
            ..base.defaults
        },
        ..base
    };
    let mut h = harness::new_ui();
    let id = WidgetId::from_hash("section");
    let section = |ui: &mut Ui| {
        Expander::new("section")
            .id(id)
            .start_open(true)
            .style(&theme)
            .show(ui, |ui| {
                Text::new("body").auto_id().show(ui);
            });
    };
    let column = id.with("section");
    let height = |h: &Harness| h.shown().response_for(column).layout_rect.unwrap().size.h;
    for _ in 0..4 {
        h.frame(section);
    }
    let open = height(&h);
    h.command(|commands| Expander::close(commands, id));
    h.frame(section);
    Audit::new().warmup(32).run_frames(|| {
        h.advance(Duration::from_millis(16));
        let before = height(&h);
        h.frame(section);
        let after = height(&h);
        assert!(
            after < before && before <= open,
            "each frame reveals less of the body: {before} px, then {after}",
        );
    });
}

/// The only widget that animates, which comes and goes: its rows go with it, what held them stays, so
/// its return allocates nothing.
#[test]
fn animated_widget_that_returns_alloc_free() {
    let mut frame = 0usize;
    Audit::new().warmup(16).run(move |ui| {
        frame += 1;
        if frame.is_multiple_of(2) {
            Switch::new(true).id_salt("switch").show(ui);
        }
    });
}

#[test]
fn damage_animated_rect_alloc_free() {
    let mut tick: u32 = 0;
    Audit::new().run(move |ui| {
        tick = tick.wrapping_add(1);
        let w = 100.0 + (tick % 200) as f32;
        Panel::vstack().auto_id().show(ui, |ui| {
            Block::new()
                .auto_id()
                .chrome(Chrome::new(RgbaF32::WHITE))
                .size((w, 40.0))
                .show(ui);
        });
    });
}

/// A `TextEdit` with a stable buffer records alloc-free: display text goes through `Ui::intern`, not a fresh `String`.
#[test]
fn text_edit_alloc_free() {
    let buf = String::from("the quick brown fox jumps over the lazy dog");
    Audit::new().run(move |ui| {
        TextEdit::new(&buf)
            .id_salt("edit")
            .size((Sizing::FILL, 28.0))
            .show(ui);
    });
}

#[test]
fn open_context_menu_shortcuts_alloc_free() {
    let trigger_id = WidgetId::from_hash("alloc-context-menu-trigger");
    let open = |commands: &mut UiCommands| {
        Menu::open_at(commands, trigger_id, Vec2::new(40.0, 40.0));
    };
    Audit::new().run_after(open, move |ui| {
        let trigger = Button::new("Actions").id(trigger_id).show(ui);
        Menu::context(&trigger).show(ui, |ui| {
            MenuItem::new("Copy").shortcut(Shortcut::ctrl('C')).show(ui);
            MenuItem::new("Select all")
                .shortcut(Shortcut::ctrl('A'))
                .show(ui);
        });
    });
}

/// Rows of several closure types, one of them over many widgets, are made again in each record.
#[test]
fn rows_alloc_free() {
    fn none(what: &str) -> Infallible {
        panic!("the audit has no input, yet {what} came")
    }
    Audit::new().run(|ui| {
        for idx in 0..32_usize {
            Button::new("row")
                .id_salt(idx)
                .show(ui)
                .on_click(ui, move |_| none(&format!("click {idx}")))
                .on_hover(ui, |on| none(&format!("hover {on}")));
        }
        ui.on_shortcut(Shortcut::ctrl('S'), |_| none("save"));
        ui.on_close_request(|()| none("close"));
    });
}

/// Each move of a drag runs the slider's handler, and its event reaches a row: the events of a run
/// go back to their store for the next to fill.
#[test]
fn slider_drag_alloc_free() {
    let mut h = Harness::builder(UVec2::new(400, 100))
        .actions::<()>()
        .shaper(TextShaper::mono())
        .build();
    let scene = |ui: &mut palantir::Ui<()>| {
        Slider::new(0.0_f32, 0.0..=1.0)
            .id_salt("slider")
            .size((400.0, 20.0))
            .show(ui)
            .on_change(ui, |_| ());
    };
    h.prime(2, scene);
    h.press(Vec2::new(10.0, 10.0), PointerButton::Left);
    h.frame(scene);
    h.take_actions();
    let mut frame = 0usize;
    Audit::new().run_frames(|| {
        frame += 1;
        let x = if frame.is_multiple_of(2) {
            100.0
        } else {
            300.0
        };
        h.on_input(InputEvent::PointerMoved(Vec2::new(x, 10.0)));
        h.frame(scene);
        assert_eq!(h.take_actions().len(), 1, "one edit a move");
    });
}

#[test]
fn long_multiline_selection_alloc_free() {
    let editor_id = WidgetId::from_hash("alloc-long-selection");
    let document = "selected line\n".repeat(32);
    Audit::new().text().run(move |ui| {
        TextEdit::new(&document)
            .id(editor_id)
            .multiline(true)
            .autofocus(true)
            .select_all_on_focus(true)
            .size((360.0, 500.0))
            .show(ui);
    });
}

/// A settled lend takes the stored row back and builds no default: `Heaped`'s `Default`
/// allocates, so a default built per lend would fail the audit.
#[test]
fn state_map_counter_alloc_free() {
    #[derive(Debug)]
    struct Heaped(Vec<u32>);
    impl Default for Heaped {
        fn default() -> Self {
            Self(Vec::with_capacity(4))
        }
    }

    let id = WidgetId::from_hash("counter");
    let heaped = WidgetId::from_hash("heaped");
    Audit::new().run(move |ui| {
        Block::new().id_salt("counter").show(ui);
        ui.with_state::<u32, _>(id, |_, n| *n = n.wrapping_add(1));
        ui.with_state::<Heaped, _>(heaped, |_, h| h.0.clear());
    });
}

/// A scroll whose content overflows the viewport, and one whose content fits it.
#[test]
fn scroll_alloc_free() {
    for height in [800.0, 40.0] {
        Audit::new().run(move |ui| {
            Scroll::vertical()
                .id_salt("scroll")
                .size(Sizing::FILL)
                .show(ui, |ui| {
                    Block::new()
                        .id_salt("content")
                        .size((180.0, height))
                        .show(ui);
                });
        });
    }
}

/// As large as the children one under another, each put at the share of the size there is that its
/// list holds, all worked out in a list of them, the content width too. It keeps how high each
/// measured to.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::NoUninit)]
struct Halves {
    /// Another in each frame, so every method runs in each.
    frame: f32,
}

impl Layout for Halves {
    type List = [f32];
    type Kept = Vec<f32>;
    type Work = Vec<Rect>;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            kept: heights,
            work: rows,
            children,
            ..
        } = ctx;
        rows.clear();
        let width = children.offer(Axis::X);
        for idx in 0..children.count() {
            let y = rows.last().map_or(0.0, |above: &Rect| above.max().y);
            let size = children.measure(idx, width, Room::ALL).size;
            rows.push(Rect::new(0.0, y, size.w, size.h));
            heights.push(size.h);
        }
        Size::new(widest(rows), rows.last().map_or(0.0, |last| last.max().y)).into()
    }

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        let MeasureCtx {
            work: rows,
            children,
            ..
        } = ctx;
        if axis == Axis::Y {
            return None;
        }
        rows.clear();
        for idx in 0..children.count() {
            let width = match req {
                LenReq::MinContent => children.min_content(idx, axis),
                LenReq::MaxContent => children.max_content(idx, axis),
            };
            rows.push(Rect::new(0.0, 0.0, width, 0.0));
        }
        Some(widest(rows))
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            content,
            list: share,
            kept: heights,
            work: halves,
            children,
            ..
        } = ctx;
        assert_eq!(heights.len(), children.count());
        let content = content.unwrap_or(size);
        let half = Rect::new(0.0, 0.0, size.w * share[0], content.h * share[0]);
        halves.clear();
        halves.resize(children.count(), half);
        for (idx, &half) in halves.iter().enumerate() {
            children.place(idx, half);
        }
    }
}

fn widest(rows: &[Rect]) -> f32 {
    rows.iter().map(|row| row.size.w).fold(0.0, f32::max)
}

/// Panels of an app's own, one by the content of a viewport and in it another, in a row that asks
/// for its content width.
#[test]
fn placed_alloc_free() {
    let view = WidgetId::from_hash("view");
    let mut frame = 0.0;
    Audit::new().run(move |ui| {
        frame += 1.0;
        Widget::new()
            .pans(BVec2::new(false, true))
            .id(view)
            .record(ui, None, Stack::col(), |ui| {
                Block::new().id_salt("content").size(80.0).show(ui);
            });
        let outer = Widget::new().id_salt("outer").size(100.0);
        let halves = Halves { frame }.with_list([0.5]);
        outer.record(ui, None, halves.beside(view), |ui| {
            Panel::hstack().id_salt("row").show(ui, |ui| {
                let inner = Widget::new().id_salt("inner");
                inner.record(ui, None, halves, |ui| {
                    for idx in 0..8 {
                        Block::new().id_salt(idx).size(4.0).show(ui);
                    }
                });
            });
        });
    });
}

/// The value and toggle widgets, each alone. The spinner
/// repaints paint-only, so the scene requests a repaint to keep frames recorded.
#[test]
fn value_and_toggle_widgets_alloc_free() {
    Audit::new().text().run(|ui| {
        ui.request_repaint();
        Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            Spinner::new().id_salt("spin").show(ui);
            Separator::horizontal().id_salt("sep").show(ui);
            ProgressBar::new(0.42).id_salt("bar").show(ui);
            Slider::new(0.5, 0.0..=1.0).id_salt("slide").show(ui);
            Switch::new(true).id_salt("switch").show(ui);
            Checkbox::new(true).id_salt("check").show(ui);
            for (name, look) in [
                ("radio", RadioLook::Pip(PipLook::default())),
                ("segments", RadioLook::Segment(None)),
            ] {
                RadioGroup::new(&1u8)
                    .id_salt(name)
                    .look(look)
                    .show(ui, |ui, options| {
                        options.option(1u8).show(ui);
                        options.option(2u8).show(ui);
                    });
            }
        });
    });
}

/// A tooltip held over its trigger; it records only while up, which each frame asserts.
#[test]
fn tooltip_bubble_alloc_free() {
    let host = WidgetId::from_hash("tip-host");
    let scene = |ui: &mut Ui| {
        let trigger = Button::new("hover").id(host).show(ui);
        Tooltip::on(&trigger, "a tooltip body")
            .delay(Duration::ZERO)
            .show(ui);
        Tooltip::is_open(ui, host)
    };
    let mut h = harness::new_ui();
    let _ = h.frame(|ui| {
        scene(ui);
    });
    h.hover(host);
    Audit::new().run_frames(|| {
        let mut visible = false;
        let _ = h.frame(|ui| visible = scene(ui));
        assert!(visible, "the bubble is up");
    });
}

/// A theme transition blends into buffers it keeps, so past the window's first runs nothing
/// allocates, also when the app holds every theme it sets. Each 64-frame cycle sets a theme four
/// times against the 300 ms default's 19 frames of 16 ms: at 0 the light one, at 4 back to the dark
/// one it left, a turn, at 8 a third one while that turn runs, which starts a run from the blend
/// shown and lands about frame 27, and at 40 the dark one from rest, which lands before the cycle
/// ends.
#[test]
fn theme_transition_alloc_free() {
    let mut third = Theme::stock(ColorScheme::Light);
    third.base.focus_ring.width += 1.0;
    let themes = [
        ThemeSet::from(Theme::stock(ColorScheme::Dark)),
        ThemeSet::from(Theme::stock(ColorScheme::Light)),
        ThemeSet::from(third),
    ];
    let mut h = harness::new_ui();
    let mut assets = h.assets();
    let loaded = themes
        .each_ref()
        .map(|theme| assets.load_theme(theme.clone()).unwrap());
    h.edit_settings(|settings| settings.dark = loaded[0].clone());
    let mut scene = |ui: &mut Ui| {
        Button::new("Apply").id_salt("apply").show(ui);
        Checkbox::new(true).label("Check").id_salt("check").show(ui);
        Text::new("label").id_salt("label").show(ui);
    };
    h.prime(2, &mut scene);
    let mut frame = 0usize;
    let (mut blends, mut rests) = (0usize, 0usize);
    Audit::new().warmup(64).frames(128).run_frames(|| {
        let set = match frame % 64 {
            0 => Some(1),
            4 | 40 => Some(0),
            8 => Some(2),
            _ => None,
        };
        if let Some(set) = set {
            h.edit_settings(|settings| settings.dark = loaded[set].clone());
        }
        frame += 1;
        h.advance(Duration::from_millis(16));
        h.frame(&mut scene);
        let at_rest = themes.iter().any(|theme| theme == h.window().shown_theme());
        if at_rest {
            rests += 1;
        } else {
            blends += 1;
        }
    });
    assert!(blends > 0 && rests > 0, "{blends} blends, {rests} rests");
}

/// A spinner left alone only repaints, so this measures the paint-only frame.
#[test]
fn spinner_paint_only_alloc_free() {
    Audit::new().paint_only().run(|ui| {
        Spinner::new().id_salt("spin").show(ui);
    });
}

/// The two side-layer overlays, held open; warmed and measured in whole ring revolutions.
#[test]
fn overlays_alloc_free() {
    Audit::new().text().run(|ui| {
        Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            Popup::new()
                .anchor(Anchor::at_point(Vec2::new(40.0, 40.0)))
                .id_salt("pop")
                .show(ui, |ui| {
                    Text::new("popup body").id_salt("pop-text").show(ui);
                });
            Modal::new().id_salt("modal").show(ui, |ui| {
                Text::new("modal body").id_salt("modal-text").show(ui);
            });
        });
    });
}
