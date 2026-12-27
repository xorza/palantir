//! Chip identity, chip content, the close cross, close-over-activate, keyboard travel, page binding.

use std::cell::Cell;
use std::iter;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Moves;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::line_style::LineCap;
use crate::scene::layer::Layer;
use crate::shape::geometry::bezier_geometry::BezierGeometry;
use crate::shape::geometry::box_geometry::BoxGeometry;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::geometry::stroke_geometry::StrokeGeometry;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::paint::lowered_paint::LoweredPaint;
use crate::shape::record::ShapeRecord;
use crate::theme::Theme;
use crate::theme::close_shown::CloseShown;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::palette::Palette;
use crate::ui;
use crate::ui::internals::Ui;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widget_core::inner_response::InnerResponse;
use crate::widgets::block::Block;
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::tabs::reindex;
use crate::widgets::tabs::tab_item::TabItem;
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_move::TabMove;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tabs::tab_strip::test_internals::insertion_slot;
use crate::widgets::tabs::tab_strip::{ChipDrag, TabOverflow, TabStrip};
use crate::widgets::tabs::tabbed_view::TabbedView;

const SURFACE: UVec2 = UVec2::new(600, 200);

fn strip_id() -> WidgetId {
    WidgetId::from_hash("test.strip")
}

/// Three closable chips keyed 10 / 20 / 30 so a key can't be mistaken for a slot.
fn items<A>(ui: &mut ui::Ui<A>) -> Vec<TabItem> {
    [(10u64, "alpha"), (20, "beta"), (30, "gamma")]
        .into_iter()
        .map(|(key, label)| TabItem {
            closable: true,
            ..TabItem::new(TabKey::of(key), ui.intern(label))
        })
        .collect()
}

fn strip_frame(h: &mut Harness, selected: usize) {
    h.frame(|ui| {
        let items = items(ui);
        TabStrip::new(&items)
            .id(strip_id())
            .selected_idx(selected)
            .show(ui, |ui, chip| chip.show_label(ui));
    });
}

type Strips = Harness<TabOperation>;

/// One frame of the strip `build` makes of the items, and what it gave.
fn strip_gives(h: &mut Strips, build: impl Fn(TabStrip<'_>) -> TabStrip<'_>) -> Vec<TabOperation> {
    h.frame(|ui| {
        let items = items(ui);
        build(TabStrip::new(&items).id(strip_id()))
            .show(ui, |ui, chip| chip.show_label(ui))
            .on_event(ui, |operation| operation);
    });
    h.take_actions()
}

/// Chip ids come from the item key, not the slot, across reorders.
#[test]
fn chip_ids_follow_the_key_and_not_the_slot() {
    let mut h = Harness::mono(SURFACE);
    h.prime(2, |ui| {
        let items = items(ui);
        TabStrip::new(&items)
            .id(strip_id())
            .selected_idx(0)
            .show(ui, |ui, chip| chip.show_label(ui));
    });
    let alpha = TabStrip::chip_id(strip_id(), TabKey::of(10_u64));
    let before = h.rect(alpha).expect("alpha arranged");

    // Reversed; alpha keeps its id.
    h.prime(2, |ui| {
        let mut items = items(ui);
        items.reverse();
        TabStrip::new(&items)
            .id(strip_id())
            .selected_idx(0)
            .show(ui, |ui, chip| chip.show_label(ui));
    });
    let after = h
        .rect(alpha)
        .expect("alpha still arranged under its own id");
    assert_eq!(
        before.size.w, after.size.w,
        "the same chip, so the same width"
    );
    assert_ne!(
        before.min.x, after.min.x,
        "the reorder moved it: {before:?} then {after:?}"
    );
    assert_eq!(
        TabStrip::chip_id(strip_id(), TabKey::of(10_u64)),
        alpha,
        "the derivation is a pure function of strip and key"
    );
    assert_ne!(
        TabStrip::chip_id(strip_id(), TabKey::of(20_u64)),
        TabStrip::chip_id(strip_id(), TabKey::of(30_u64))
    );
    assert_eq!(TabKey::of(10_u64), TabKey::of(10_u64));
    assert_ne!(TabKey::of(10_u64), TabKey::of(20_u64));
}

/// The content records between the chip's padding and its close button, handed the chip it
/// stands for in the ink the chip's look wears.
#[test]
fn the_content_records_inside_the_chip_before_its_close_button() {
    let mut h = Harness::mono(SURFACE);
    let alpha = TabStrip::chip_id(strip_id(), TabKey::of(10_u64));
    let dot = alpha.with("dot");
    let mut handed = Vec::new();
    h.prime(2, |ui| {
        handed.clear();
        let items = items(ui);
        TabStrip::new(&items)
            .id(strip_id())
            .selected_idx(0)
            .show(ui, |ui, chip| {
                handed.push((chip.idx, chip.key, chip.selected, chip.id));
                chip.show_label(ui);
                if chip.key == TabKey::of(10_u64) {
                    Block::new()
                        .id(chip.id.with("dot"))
                        .size((Sizing::fixed(6.0), Sizing::fixed(6.0)))
                        .show(ui);
                }
            });
    });
    assert_eq!(
        handed,
        [
            (0, TabKey::of(10_u64), true, alpha),
            (
                1,
                TabKey::of(20_u64),
                false,
                TabStrip::chip_id(strip_id(), TabKey::of(20_u64))
            ),
            (
                2,
                TabKey::of(30_u64),
                false,
                TabStrip::chip_id(strip_id(), TabKey::of(30_u64))
            ),
        ],
    );
    let label = h.rect(alpha.with("label")).expect("the label recorded");
    let dot = h.rect(dot).expect("the content's own widget recorded");
    let close = h
        .rect(TabStrip::close_id(strip_id(), TabKey::of(10_u64)))
        .expect("the close button recorded");
    let chip = h.rect(alpha).expect("arranged");
    let gap = h.ui().theme().tabs.label_gap;
    assert_eq!(
        (dot.min.x - label.max().x, close.min.x - dot.max().x),
        (gap, gap),
        "the content's parts and the close button sit `label_gap` apart: {label:?} {dot:?} {close:?}",
    );
    assert!(
        chip.min.x < label.min.x && close.max().x <= chip.max().x,
        "the content and the button are inside the chip: {chip:?}",
    );
}

/// The close cross is two round-capped lines in the close look's ink, crossing at the button's
/// center, and no text: on the stock 16 px button with an 8 px cross, from (4, 4) to (12, 12) and
/// from (12, 4) to (4, 12).
#[test]
fn the_close_cross_is_two_drawn_lines_in_the_close_ink() {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    let theme = h.ui().theme();
    let t = &theme.tabs;
    assert_eq!((t.close_size, t.close_glyph_span), (16.0, 8.0), "premise");
    let stroke = t.close_glyph_width;
    let ink = t.close.normal.text.apply(&theme.text).color.to_f16();
    let node = h.node_for_widget_id(TabStrip::close_id(strip_id(), TabKey::of(20_u64)));
    let tree = h.ui().tree(Layer::Main);
    let mut lines = Vec::new();
    for shape in tree.shapes_of(node) {
        match shape {
            ShapeRecord::Stroke {
                geometry: StrokeGeometry::Bezier(BezierGeometry { bezier: line, .. }),
                stroke: drawn,
            } => {
                assert_eq!(
                    (drawn.cap, drawn.width, drawn.color),
                    (LineCap::Round, stroke, ink)
                );
                lines.push([line.p0, line.p3]);
            }
            ShapeRecord::Text { .. } => panic!("the cross is drawn, not a glyph"),
            _ => {}
        }
    }
    assert_eq!(
        lines,
        [
            [Vec2::new(4.0, 4.0), Vec2::new(12.0, 12.0)],
            [Vec2::new(12.0, 4.0), Vec2::new(4.0, 12.0)],
        ],
    );
}

/// Under `SelectedOrHovered`, an unselected chip at rest keeps its button's box unsensed, so it is
/// as wide as with the button shown and the pointer there reaches the chip; the pointer on the
/// chip shows the button in that box.
#[test]
fn a_hidden_close_keeps_its_box_until_the_pointer_shows_it() {
    let beta = TabStrip::chip_id(strip_id(), TabKey::of(20_u64));
    let close = TabStrip::close_id(strip_id(), TabKey::of(20_u64));
    let slot = close.with("slot");
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    let always = h.rect(beta).expect("arranged");
    assert!(
        h.rect(close).is_some(),
        "premise: `Always` shows every button"
    );

    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::SelectedOrHovered;
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    let rest = h.rect(beta).expect("arranged");
    assert_eq!(
        h.rect(close),
        None,
        "no button on an unselected chip at rest"
    );
    let close_size = h.ui().theme().tabs.close_size;
    let kept = h.rect(slot).expect("the button's box is kept");
    assert_eq!((kept.size.w, kept.size.h), (close_size, close_size));
    assert_eq!(
        rest.size, always.size,
        "the hidden button keeps the chip's width"
    );
    assert!(
        h.rect(TabStrip::close_id(strip_id(), TabKey::of(10_u64)))
            .is_some(),
        "the selected chip shows its button",
    );

    assert_eq!(
        h.hit_at(h.center_of(slot)),
        Some(beta),
        "the kept box senses nothing, so the pointer there reaches the chip",
    );

    h.hover(h.center_of(beta.with("label")));
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    assert_eq!(
        h.rect(close),
        Some(kept),
        "the pointer on the chip shows its button where the box was kept",
    );
    assert_eq!(h.rect(slot), None);
    assert_eq!(h.rect(beta).expect("arranged").size, always.size);

    // A widget of the content's that senses the pointer is within the chip, so the pointer on it
    // keeps the button.
    let pin = beta.with("pin");
    let pinned = |h: &mut Harness| {
        h.frame(|ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .show(ui, |ui, chip| {
                    chip.show_label(ui);
                    Block::new()
                        .id(chip.id.with("pin"))
                        .size((Sizing::fixed(8.0), Sizing::fixed(8.0)))
                        .sense(Sense::HOVER)
                        .show(ui);
                });
        });
    };
    h.hover(Vec2::ZERO);
    pinned(&mut h);
    pinned(&mut h);
    assert_eq!(h.rect(close), None, "premise: the pointer left the chip");
    h.hover(h.center_of(pin));
    pinned(&mut h);
    pinned(&mut h);
    assert_eq!(
        h.hit_at(h.center_of(pin)),
        Some(pin),
        "premise: the pin takes the pointer"
    );
    assert!(
        h.rect(close).is_some(),
        "the pointer on the content's own widget shows the button",
    );
}

/// The selection cap adds no height, and is a band across the chip's top alone: on a chip held at
/// a 160 px width floor, past what "alpha" and its close button take, the band is 160 wide and
/// the cap's thickness tall at the chip's top, and the chip's box wears its own fill, so no cap
/// color shows down a side.
#[test]
fn the_selection_cap_is_a_band_across_the_chip_top() {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().tabs.min_width = 160.0;
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    let chip = TabStrip::chip_id(strip_id(), TabKey::of(10_u64));
    let selected = h.rect(chip).expect("arranged");
    let plain = h
        .rect(TabStrip::chip_id(strip_id(), TabKey::of(20_u64)))
        .expect("arranged");
    assert_eq!(
        selected.size.h, plain.size.h,
        "the cap grew the selected chip: {selected:?} against {plain:?}",
    );

    let t = h.ui().theme().tabs.clone();
    assert_eq!(selected.size.w, 160.0, "premise: the floor holds the chip");
    let fill = |h: &Harness, id: WidgetId| {
        let chrome = h
            .ui()
            .tree(Layer::Main)
            .chrome(h.node_for_widget_id(id))
            .expect("chrome recorded");
        let LoweredBrush::Solid(fill) = chrome.fill else {
            panic!("a solid fill");
        };
        fill
    };
    assert_eq!(
        fill(&h, chip),
        Palette::DARK.window_bg.to_f16(),
        "the chip's whole box paints its fill, so no cap color shows past its label",
    );
    let band = h.rect(chip.with("cap")).expect("the cap arranged");
    assert_eq!(band.min, selected.min);
    assert_eq!((band.size.w, band.size.h), (160.0, t.cap_thickness));
    assert_eq!(fill(&h, chip.with("cap")), t.cap_focused.to_f16());

    // A strip whose view is not focused dims its cap to the unfocused color.
    h.frame(|ui| {
        let items = items(ui);
        TabStrip::new(&items)
            .id(strip_id())
            .selected_idx(0)
            .focused(false)
            .show(ui, |ui, chip| chip.show_label(ui));
    });
    assert_ne!(t.cap_focused, t.cap_unfocused, "premise");
    assert_eq!(fill(&h, chip.with("cap")), t.cap_unfocused.to_f16());
}

/// A pinned chip is as tall as a closable one when the close box is taller than the label, so
/// the strip keeps its height as closable tabs open and close beside it.
#[test]
fn a_pinned_chip_is_as_tall_as_a_closable_one() {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().tabs.close_size = 30.0;
    for _ in 0..2 {
        h.frame(|ui| {
            let mut items = items(ui);
            items[0].closable = false;
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .show(ui, |ui, chip| chip.show_label(ui));
        });
    }
    let pinned = h
        .rect(TabStrip::chip_id(strip_id(), TabKey::of(10_u64)))
        .expect("arranged");
    let closable = h
        .rect(TabStrip::chip_id(strip_id(), TabKey::of(20_u64)))
        .expect("arranged");
    let t = &h.ui().theme().tabs;
    let [_, pad_t, _, pad_b] = t.chip_padding.to_array();
    // The close box sets the height: its 30 px between the chip's top and bottom insets.
    assert_eq!(closable.size.h, 30.0 + pad_t + pad_b);
    assert_eq!(
        pinned.size.h, closable.size.h,
        "pinned {pinned:?} against closable {closable:?}"
    );
}

/// A click gives its chip's slot, and one on the close button the close alone.
#[test]
fn a_click_gives_the_chip_or_its_close() {
    let key = TabKey::of(20_u64);
    for (part, want) in [
        (
            TabStrip::chip_id(strip_id(), key),
            TabOperation::Activate(1),
        ),
        (TabStrip::close_id(strip_id(), key), TabOperation::Close(1)),
    ] {
        let mut h = Harness::acting(SURFACE);
        h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
        let frame = |h: &mut Strips| strip_gives(h, |strip| strip.selected_idx(0));
        assert_eq!(frame(&mut h), []);
        h.click(part);
        assert_eq!(frame(&mut h), [want]);
        assert_eq!(frame(&mut h), [], "once");
    }
}

/// A strip shown disabled takes no key and no click.
#[test]
fn a_disabled_strip_gives_nothing() {
    let both = [TabOperation::Activate(1), TabOperation::Activate(2)];
    for (disabled, want) in [(false, &both[..]), (true, &[])] {
        let mut h = Harness::acting(SURFACE);
        let frame = |h: &mut Strips, disabled: bool| {
            strip_gives(h, |strip| strip.selected_idx(0).disabled(disabled))
        };
        frame(&mut h, false);
        h.command(|commands| commands.focus(strip_id()));
        frame(&mut h, disabled);
        h.key(Key::ArrowRight);
        h.click(TabStrip::chip_id(strip_id(), TabKey::of(30_u64)));
        assert_eq!(frame(&mut h, disabled), want, "disabled: {disabled}");
    }
}

/// Keyboard travel (WAI-ARIA tabs): each key lands on its slot, and one that lands on the tab
/// selected already gives nothing.
#[test]
fn arrows_home_and_end_travel_and_wrap() {
    let mut h = Harness::acting(SURFACE);
    strip_gives(&mut h, |strip| strip);
    h.command(|commands| commands.focus(strip_id()));
    let mut travel = |key: Key, mods: Modifiers, selected: Option<usize>| {
        let frame = |h: &mut Strips| strip_gives(h, |strip| strip.selected_idx(selected));
        assert_eq!(frame(&mut h), [], "the frame before the key");
        h.hold_modifiers(mods);
        h.key(key);
        let given = frame(&mut h);
        h.hold_modifiers(Modifiers::default());
        given
    };
    let (plain, ctrl) = (Modifiers::default(), Modifiers::CTRL);
    for (key, mods, selected, want) in [
        (Key::ArrowRight, plain, Some(0), Some(1)),
        (Key::ArrowLeft, plain, Some(0), Some(2)),
        (Key::ArrowRight, plain, Some(2), Some(0)),
        (Key::End, plain, Some(0), Some(2)),
        (Key::End, plain, Some(2), None),
        (Key::Home, plain, Some(2), Some(0)),
        (Key::Home, plain, Some(0), None),
        (Key::Tab, ctrl, Some(0), Some(1)),
        // Exact modifier match: the shift variant must not hit the plain arm.
        (Key::Tab, ctrl | Modifiers::SHIFT, Some(0), Some(2)),
        // With nothing selected, a step lands on the end it moves from.
        (Key::ArrowRight, plain, None, Some(0)),
        (Key::ArrowLeft, plain, None, Some(2)),
    ] {
        let want: Vec<_> = want.map(TabOperation::Activate).into_iter().collect();
        assert_eq!(
            travel(key, mods, selected),
            want,
            "{mods:?} {key:?} from {selected:?}"
        );
    }
}

/// A keyboard move to an out-of-sight chip pans the band to it with the selection it reports.
#[test]
fn a_keyboard_move_pans_the_band_to_the_chip() {
    let record = |h: &mut Strips, selected: usize| {
        strip_gives(h, |strip| {
            strip
                .selected_idx(selected)
                .size((Sizing::fixed(120.0), Sizing::HUG))
        })
    };
    let mut h = Harness::acting(SURFACE);
    record(&mut h, 0);
    assert!(!in_sight(&h, 30), "premise: the last chip is out of sight");
    h.command(|commands| commands.focus(strip_id()));
    record(&mut h, 0);
    h.key(Key::End);
    assert_eq!(record(&mut h, 0), [TabOperation::Activate(2)]);
    record(&mut h, 2);
    assert!(in_sight(&h, 30), "the band panned to the chip End selected");
}

/// A chip selected by anything at all is panned into sight in the frame that shows it selected,
/// once: from outside, appended with the selection, and selected as another tab closes, where last
/// frame's rects are of a longer strip. A strip that mounts at its first chip records once.
#[test]
fn a_selected_chip_pans_into_sight_whoever_selected_it() {
    const LABELS: [&str; 6] = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"];

    let shown_in = |h: &mut Harness, visibility: Visibility, tabs: &[u64], selected: usize| {
        let mut passes = 0;
        h.frame(|ui| {
            passes += 1;
            let items: Vec<TabItem> = tabs
                .iter()
                .map(|&key| TabItem::new(TabKey::of(key), ui.intern(LABELS[key as usize])))
                .collect();
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(selected)
                .size((Sizing::fixed(120.0), Sizing::HUG))
                .visibility(visibility)
                .show(ui, |ui, chip| chip.show_label(ui));
        });
        passes
    };
    let passes = |h: &mut Harness, tabs: &[u64], selected: usize| {
        shown_in(h, Visibility::Visible, tabs, selected)
    };
    let mut h = Harness::mono(SURFACE);
    assert_eq!(passes(&mut h, &[0, 1, 2], 0), 1, "mounted at slot 0");
    assert_eq!(passes(&mut h, &[0, 1, 2], 0), 1);
    assert!(!in_sight(&h, 2), "premise: gamma is out of sight");

    assert_eq!(passes(&mut h, &[0, 1, 2], 2), 1, "every rect is known");
    assert!(in_sight(&h, 2), "selected from outside");

    h.hover(h.center_of(TabStrip::chip_id(strip_id(), TabKey::of(2_u64))));
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(
        -500.0, 0.0,
    ))));
    passes(&mut h, &[0, 1, 2], 2);
    passes(&mut h, &[0, 1, 2], 2);
    assert!(
        in_sight(&h, 0) && !in_sight(&h, 2),
        "a wheel away from it stays"
    );

    assert_eq!(
        passes(&mut h, &[0, 1, 2, 3], 3),
        2,
        "a new chip has no rect"
    );
    assert!(in_sight(&h, 3), "appended and selected");

    assert_eq!(passes(&mut h, &[0, 1, 2, 3, 4, 5], 1), 2);
    assert!(in_sight(&h, 1), "premise: back near the start");
    assert_eq!(passes(&mut h, &[2, 3, 4, 5], 1), 2, "the strip got shorter");
    assert!(in_sight(&h, 3), "selected as two tabs before it closed");

    let mut h = Harness::mono(SURFACE);
    passes(&mut h, &[0, 1, 2, 3], 1);
    passes(&mut h, &[0, 1, 2, 3], 1);
    assert_eq!(passes(&mut h, &[1, 2, 3, 0], 3), 2, "the order changed");
    assert!(in_sight(&h, 0), "selected as it moved to the end");

    let mut h = Harness::mono(SURFACE);
    assert_eq!(passes(&mut h, &[0, 1, 2], 2), 2, "mounted past slot 0");
    assert!(in_sight(&h, 2));

    // Selected while collapsed, it is panned to once the strip has its size back, with no second
    // pass on any frame.
    let mut h = Harness::mono(SURFACE);
    passes(&mut h, &[0, 1, 2], 0);
    for selected in [0, 0, 2, 2] {
        assert_eq!(
            shown_in(&mut h, Visibility::Collapsed, &[0, 1, 2], selected),
            1
        );
    }
    assert_eq!(passes(&mut h, &[0, 1, 2], 2), 1);
    assert_eq!(passes(&mut h, &[0, 1, 2], 2), 1);
    assert!(in_sight(&h, 2), "selected while collapsed");
}

/// Whether the chip keyed `key` lies whole inside the strip's clip.
fn in_sight<A: 'static>(h: &Harness<A>, key: u64) -> bool {
    use crate::primitives::math::domain::EPS;

    let padding = h.ui().theme().tabs.strip_padding;
    let clip = h
        .rect(strip_id().with("band"))
        .unwrap()
        .deflated_by(padding);
    let chip = TabStrip::chip_id(strip_id(), TabKey::of(key));
    let full = h.transform(chip).apply_rect(h.layout_rect(chip).unwrap());
    full.min.x >= clip.min.x - EPS && full.max().x <= clip.max().x + EPS
}

/// An overflowing strip pans on horizontal wheel (and Shift+wheel), passes
/// vertical wheel to a scrollable page, and otherwise turns it horizontal. A vertical swipe never
/// turns.
#[test]
fn an_overflowing_strip_pans_sideways_and_chains_a_vertical_wheel() {
    let page = WidgetId::from_hash("page");
    let band = strip_id().with("band");
    // One line a notch.
    let line = 19.203125;
    // (case, page content height, page offset and band offset after a 25 px vertical swipe, and
    // after a vertical notch)
    let cases = [
        (
            "the page scrolls, so it takes y",
            600.0,
            [(25.0, 30.0), (25.0 + line, 30.0)],
        ),
        (
            "the page fits, so the strip takes the wheel",
            50.0,
            [(0.0, 30.0), (0.0, 30.0 + line)],
        ),
    ];
    for (label, filler_h, offsets) in cases {
        let build = |ui: &mut Ui| {
            let items = items(ui);
            Scroll::vertical()
                .id(page)
                .size((Sizing::fixed(300.0), Sizing::fixed(150.0)))
                .show(ui, |ui| {
                    TabStrip::new(&items)
                        .id(strip_id())
                        .selected_idx(0)
                        .size((Sizing::fixed(90.0), Sizing::HUG))
                        .show(ui, |ui, chip| chip.show_label(ui));
                    Block::new()
                        .id_salt("filler")
                        .size((Sizing::fixed(280.0), Sizing::fixed(filler_h)))
                        .show(ui);
                });
        };
        let mut h = Harness::mono(SURFACE);
        h.prime(2, build);
        h.hover(Vec2::new(40.0, 10.0));

        h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(20.0, 0.0))));
        h.frame(build);
        assert_eq!(
            h.state::<ScrollState>(band).unwrap().offset().x,
            20.0,
            "{label}: wheel x"
        );
        // What a host makes of Shift+wheel y.
        h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(10.0, 0.0))));
        h.frame(build);
        assert_eq!(
            h.state::<ScrollState>(band).unwrap().offset().x,
            30.0,
            "{label}: Shift+wheel"
        );

        let turns = [
            WheelDelta::pixels(Vec2::new(0.0, 25.0)),
            WheelDelta::notches(Vec2::new(0.0, 1.0)),
        ];
        for (turn, (page_y, band_x)) in turns.into_iter().zip(offsets) {
            h.on_input(InputEvent::Scroll(turn));
            h.frame(build);
            assert_eq!(
                h.state::<ScrollState>(page).unwrap().offset().y,
                page_y,
                "{label}: page, {turn:?}"
            );
            assert_eq!(
                h.state::<ScrollState>(band).unwrap().offset().x,
                band_x,
                "{label}: band, {turn:?}"
            );
        }
    }
}

#[test]
fn travel_needs_focus_inside_the_strip() {
    for (focused, want) in [(false, &[][..]), (true, &[TabOperation::Activate(1)])] {
        let mut h = Harness::acting(SURFACE);
        let frame = |h: &mut Strips| strip_gives(h, |strip| strip.selected_idx(0));
        frame(&mut h);
        if focused {
            h.command(|commands| commands.focus(strip_id()));
            frame(&mut h);
        }
        h.key(Key::ArrowRight);
        assert_eq!(frame(&mut h), want, "focused: {focused}");
    }
}

/// A focused strip takes Ctrl+Tab and lets bare Tab pass to the app root.
#[test]
fn a_focused_strip_cycles_on_ctrl_tab_and_yields_bare_tab() {
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

    #[derive(Debug, PartialEq)]
    enum Heard {
        Root,
        Strip(TabOperation),
    }

    for (mods, probe_mods, want) in [
        (Modifiers::default(), ShortcutMods::NONE, Heard::Root),
        (
            Modifiers::CTRL,
            ShortcutMods::CTRL,
            Heard::Strip(TabOperation::Activate(1)),
        ),
    ] {
        let probe = Shortcut::new(probe_mods, Key::Tab);
        let mut h = Harness::acting(SURFACE);
        let frame = |h: &mut Harness<Heard>| {
            h.frame(|ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("app-root"))
                    .input_scope(KeyFilter::ACCELERATOR | KeyFilter::FOCUS)
                    .show(ui, |ui| {
                        ui.on_shortcut(probe, |_| Heard::Root);
                        let items = items(ui);
                        TabStrip::new(&items)
                            .id(strip_id())
                            .selected_idx(0)
                            .show(ui, |ui, chip| chip.show_label(ui))
                            .on_event(ui, Heard::Strip);
                    });
            });
            h.take_actions()
        };
        frame(&mut h);
        h.command(|commands| commands.focus(strip_id()));
        assert_eq!(frame(&mut h), []);
        h.hold_modifiers(mods);
        h.key(Key::Tab);
        assert_eq!(frame(&mut h), [want], "{mods:?}");
    }
}

/// Insertion is a count of chip centers passed; checked on hand-placed rects.
#[test]
fn the_insertion_slot_counts_the_centers_passed() {
    let chips = [
        Rect::new(0.0, 0.0, 40.0, 20.0),
        Rect::new(50.0, 0.0, 40.0, 20.0),
        Rect::new(100.0, 0.0, 40.0, 20.0),
    ];
    // Centers sit at 20, 70 and 120.
    let slot = |x: f32| insertion_slot(chips.iter().copied(), x);
    assert_eq!(slot(-5.0), 0, "before the first chip");
    assert_eq!(slot(19.0), 0, "the leading half of the first chip");
    assert_eq!(slot(21.0), 1, "past the first center");
    assert_eq!(slot(71.0), 2);
    assert_eq!(slot(500.0), 3, "past every center appends");
    assert_eq!(
        insertion_slot(iter::empty(), 0.0),
        0,
        "an empty strip has one slot"
    );
}

/// A drop reads chips at their uncut extents: with the band panned so `alpha` is cut on the
/// left, a pointer between its true center and its visible one has passed it. The caret sits in
/// the gutter before its slot's chip, and inside the band where that gutter is out of sight.
#[test]
fn a_drop_slot_and_its_caret_read_uncut_chip_extents() {
    let theme = Theme::stock(ColorScheme::Dark).tabs;
    let (width, half_gap) = (theme.drop_mark_width, theme.gap * 0.5);
    let caret = strip_id().with("caret");
    let build = |slot: usize| {
        move |ui: &mut Ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .drag(ChipDrag::Dock {
                    caret: Some(slot),
                    carrying: false,
                })
                .size((Sizing::fixed(120.0), Sizing::HUG))
                .show(ui, |ui, chip| chip.show_label(ui));
        }
    };
    let extent = |h: &Harness, key: u64| {
        let chip = TabStrip::chip_id(strip_id(), TabKey::of(key));
        h.transform(chip).apply_rect(h.layout_rect(chip).unwrap())
    };
    let clip = |h: &Harness| {
        h.rect(strip_id().with("band"))
            .expect("the band arranged")
            .deflated_by(theme.strip_padding)
    };
    let mark = |h: &Harness, x: f32| {
        let clip = clip(h);
        Rect::new(x - width * 0.5, clip.min.y, width, clip.size.h)
    };

    let mut h = Harness::mono(SURFACE);
    h.prime(2, build(1));
    let gutter = extent(&h, 20).min.x - half_gap;
    assert!(
        clip(&h).min.x < gutter && gutter < clip(&h).max().x,
        "premise: in sight"
    );
    assert_eq!(
        h.rect(caret),
        Some(mark(&h, gutter)),
        "the gutter before beta"
    );
    h.prime(2, build(3));
    assert!(
        extent(&h, 30).max().x > clip(&h).max().x,
        "premise: gamma is cut"
    );
    assert_eq!(
        h.rect(caret),
        Some(mark(&h, clip(&h).max().x)),
        "the append, held at the band's right edge"
    );

    h.hover(Vec2::new(40.0, 10.0));
    h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(30.0, 0.0))));
    h.prime(2, build(0));
    let uncut = extent(&h, 10);
    let seen = h
        .rect(TabStrip::chip_id(strip_id(), TabKey::of(10_u64)))
        .expect("alpha shows in part");
    assert!(
        uncut.center().x < seen.center().x,
        "premise: alpha is cut on the left"
    );
    let x = f32::midpoint(uncut.center().x, seen.center().x);
    assert_eq!(
        insertion_slot([seen], x),
        0,
        "the cut rect has not been passed"
    );
    assert_eq!(
        TabStrip::drop_slot(h.ui(), strip_id(), [10_u64, 20, 30].map(TabKey::of), x),
        1
    );
    assert_eq!(
        h.rect(caret),
        Some(mark(&h, clip(&h).min.x)),
        "the gutter before alpha, held at the band's left edge"
    );
}

const PAGES: [&str; 3] = ["Color", "Geometry", "Metadata"];

/// What an app keeps of a view: its pages and the one that shows.
#[derive(Debug)]
struct Pages {
    shown: usize,
    names: Vec<&'static str>,
}

impl Pages {
    fn showing(shown: usize) -> Self {
        Self {
            shown,
            names: PAGES.to_vec(),
        }
    }
}

impl Moves<Pages> for TabOperation {
    fn apply(&self, pages: &mut Pages) {
        Self::apply(*self, &mut pages.shown, &mut pages.names);
    }
}

/// One frame of the view `show` records over `pages`, whose app carries out what it gives: what it
/// gave, and the slot the body drew.
fn view_gives(
    h: &mut Strips,
    pages: &mut Pages,
    show: impl Fn(&mut ui::Ui<TabOperation>, &Pages) -> InnerResponse<Option<usize>, TabOperation>,
) -> (Vec<TabOperation>, Option<usize>) {
    let mut drawn = None;
    let given = h.frame_over(pages, |ui, pages| {
        let shown = show(ui, pages);
        drawn = shown.inner;
        shown.response.on_event(ui, |operation| operation);
    });
    (given, drawn)
}

/// A click of a chip shows its page in the frame that brings the click.
#[test]
fn a_tabbed_view_shows_the_page_a_click_picks_in_its_frame() {
    let view = WidgetId::from_hash("test.view");
    let strip = TabbedView::strip_id(view);
    let mut h = Harness::acting(SURFACE);
    let mut pages = Pages::showing(0);
    let mut frame = |h: &mut Strips| {
        view_gives(h, &mut pages, |ui, pages| {
            TabbedView::new(pages.shown, &pages.names, |name| name)
                .id(view)
                .show(ui, |_, idx| idx)
        })
    };
    assert_eq!(frame(&mut h), (vec![], Some(0)));
    h.click(TabStrip::chip_id(strip, TabKey::of(2_usize)));
    assert_eq!(frame(&mut h), (vec![TabOperation::Activate(2)], Some(2)),);
    assert_eq!(
        h.rect(TabStrip::close_id(strip, TabKey::of(2_usize))),
        None,
        "no close button unless asked for",
    );
}

/// A row for activations alone takes no close and no move.
#[test]
fn an_activation_row_takes_nothing_else() {
    let mut h = Harness::acting(SURFACE);
    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
    let frame = |h: &mut Harness<usize>| {
        h.frame(|ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .show(ui, |ui, chip| chip.show_label(ui))
                .on_activate(ui, |slot| slot);
        });
        h.take_actions()
    };
    frame(&mut h);
    let key = TabKey::of(20_u64);
    h.click(TabStrip::close_id(strip_id(), key));
    assert_eq!(frame(&mut h), [0_usize; 0]);
    h.click(TabStrip::chip_id(strip_id(), key));
    assert_eq!(frame(&mut h), [1]);
}

/// Each page's body has the widget state of its own page, though both record the same widgets: the
/// first's scroll at 100 is no place of the second's, which starts at 0.
#[test]
fn two_pages_share_no_widget_state() {
    let offsets = Cell::new((0, 0.0));
    let mut h = Harness::mono(SURFACE);
    let mut frames = |page: usize, set: Option<f32>| {
        h.prime(2, |ui| {
            TabbedView::new(page, &PAGES, |name| name)
                .id(WidgetId::from_hash("test.state"))
                .show(ui, |ui, idx| {
                    let scroll = Scroll::vertical().id_salt("list").size(SizeSpec::FILL);
                    let shown = scroll.show(ui, |ui| {
                        Block::new().id_salt("tall").size((20.0, 2000.0)).show(ui);
                    });
                    let id = shown.response.id;
                    if let Some(offset) = set {
                        ui.with_state::<ScrollState, _>(id, |_, state| {
                            state.set_offset(Vec2::new(0.0, offset));
                        });
                    }
                    offsets.set((idx, Scroll::offset(ui, id).y));
                });
        });
        offsets.get()
    };
    assert_eq!(frames(0, Some(100.0)), (0, 100.0));
    assert_eq!(frames(0, None), (0, 100.0), "premise: it stays there");
    assert_eq!(frames(1, None), (1, 0.0));
}

/// An out-of-range page index shows the last page; an empty list records a strip with no page. What
/// the body returns is the response's `inner`.
#[test]
fn a_stale_page_shows_the_last_one_and_no_pages_show_none() {
    let mut h = Harness::mono(SURFACE);
    let view = WidgetId::from_hash("test.stale");
    for (pages, shows) in [(&PAGES[..], Some(2)), (&[], None)] {
        let drawn = h.frame_value(|ui| {
            TabbedView::new(7, pages, |name| name)
                .id(view)
                .show(ui, |_, idx| idx)
                .inner
        });
        assert_eq!(drawn, shows);
        assert!(
            h.rect(TabbedView::strip_id(view)).is_some(),
            "the strip still records"
        );
    }
}

/// A strip's selection is coerced the same way.
#[test]
fn a_stale_strip_selection_caps_the_last_chip() {
    let mut h = Harness::mono(SURFACE);
    strip_frame(&mut h, 9);
    let capped = |key: u64| {
        let node = h
            .node_of(TabStrip::chip_id(strip_id(), TabKey::of(key)))
            .expect("chip")
            .node;
        h.ui().tree(Layer::Main).chrome(node).is_some()
    };
    assert_eq!([10, 20, 30].map(capped), [false, false, true]);
}

/// A drag let go over another slot gives the move, and the app's pages move ahead of the record;
/// the gaps beside the chip are no move, off the strip is no drop, and a view that is not draggable
/// carries nothing.
#[test]
fn a_draggable_view_gives_the_slot_a_drag_lets_go_over() {
    let view = WidgetId::from_hash("test.reorder");
    let strip = TabbedView::strip_id(view);
    let moved = [TabOperation::Move(TabMove { from: 0, to: 3 })];
    let moved_names = ["Geometry", "Metadata", "Color"];
    for (label, draggable, onto, off, want, shown, names) in [
        (
            "not draggable",
            false,
            2,
            Vec2::new(4.0, 0.0),
            &[][..],
            0,
            PAGES,
        ),
        (
            "past the last center: the append",
            true,
            2,
            Vec2::new(4.0, 0.0),
            &moved,
            2,
            moved_names,
        ),
        (
            "just past its own center: the gap beside it",
            true,
            0,
            Vec2::new(4.0, 0.0),
            &[],
            0,
            PAGES,
        ),
        (
            "deep in the page: off the strip",
            true,
            2,
            Vec2::new(4.0, 120.0),
            &[],
            0,
            PAGES,
        ),
    ] {
        let mut h = Harness::acting(SURFACE);
        let mut pages = Pages::showing(0);
        let mut frame = |h: &mut Strips| {
            view_gives(h, &mut pages, |ui, pages| {
                TabbedView::new(pages.shown, &pages.names, |name| name)
                    .id(view)
                    .draggable(draggable)
                    .show(ui, |_, idx| idx)
            })
        };
        frame(&mut h);
        let chip = |slot: usize| TabStrip::chip_id(strip, TabKey::of(slot));
        h.press(chip(0), PointerButton::Left);
        h.drag_to(h.center_of(chip(onto)) + off);
        assert_eq!(frame(&mut h), (vec![], Some(0)), "{label}");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h), (want.to_vec(), Some(shown)), "{label}");
        assert_eq!(pages.names, names, "{label}");
    }
}

/// What a frame of a strip shows of a carry: the slot of the tab carried, by the keys `tabs`, and
/// whether its caret stands.
fn carried<A: 'static>(h: &Harness<A>, strip: WidgetId, tabs: &[TabKey]) -> (Option<usize>, bool) {
    let carried = TabStrip::dragging(h.ui(), strip);
    let slot = carried.map(|key| tabs.iter().position(|&tab| tab == key).expect("its tab"));
    (slot, h.rect(strip.with("caret")).is_some())
}

/// A carried tab that leaves the strip mid-drag ends the carry: its caret goes at once, and the
/// tab coming back under the held button does not resume it.
#[test]
fn a_carried_tab_that_leaves_the_strip_ends_its_carry() {
    let view = WidgetId::from_hash("test.gone");
    let strip = TabbedView::strip_id(view);
    let keys = [0_usize, 1, 2].map(TabKey::of);
    let mut h = Harness::acting(SURFACE);
    let frame = |h: &mut Strips, pages: &[&str]| {
        h.frame(|ui| {
            TabbedView::new(0, pages, |name| name)
                .id(view)
                .draggable(true)
                .show(ui, |_, _| {})
                .response
                .on_event(ui, |operation| operation);
        });
        (h.take_actions(), carried(h, strip, &keys))
    };
    frame(&mut h, &PAGES);
    h.press(TabStrip::chip_id(strip, keys[2]), PointerButton::Left);
    h.drag_to(h.center_of(TabStrip::chip_id(strip, keys[0])) - Vec2::new(4.0, 0.0));
    assert_eq!(frame(&mut h, &PAGES), (vec![], (Some(2), true)));
    assert_eq!(frame(&mut h, &PAGES), (vec![], (Some(2), true)));
    assert_eq!(frame(&mut h, &PAGES[..2]), (vec![], (None, false)));
    assert_eq!(frame(&mut h, &PAGES), (vec![], (None, false)), "it is back");
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, &PAGES), (vec![], (None, false)));
}

/// A strip disabled mid-drag shows no carry, and a release meanwhile moves nothing: enabled again,
/// the next drag carries its own tab.
#[test]
fn a_release_over_a_disabled_strip_moves_nothing() {
    let keys = [10_u64, 20, 30].map(TabKey::of);
    let mut h = Harness::acting(SURFACE);
    let frame = |h: &mut Strips, disabled: bool| {
        h.frame(|ui| {
            let mut items = items(ui);
            for item in &mut items {
                item.draggable = true;
            }
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .disabled(disabled)
                .show(ui, |ui, chip| chip.show_label(ui))
                .on_event(ui, |operation| operation);
        });
        (h.take_actions(), carried(h, strip_id(), &keys))
    };
    frame(&mut h, false);
    let chip = |slot: usize| TabStrip::chip_id(strip_id(), keys[slot]);
    let onto = h.center_of(chip(0)) - Vec2::new(4.0, 0.0);
    h.press(chip(2), PointerButton::Left);
    h.drag_to(onto);
    assert_eq!(frame(&mut h, false), (vec![], (Some(2), true)));

    assert_eq!(frame(&mut h, true), (vec![], (None, false)));
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, true), (vec![], (None, false)));
    assert_eq!(frame(&mut h, false), (vec![], (None, false)), "enabled");

    h.press(chip(1), PointerButton::Left);
    h.drag_to(onto);
    assert_eq!(frame(&mut h, false), (vec![], (Some(1), true)), "its own");
    h.release(PointerButton::Left);
    let moved = TabOperation::Move(TabMove { from: 1, to: 0 });
    assert_eq!(frame(&mut h, false), (vec![moved], (None, false)));
}

/// Escape ends a drag, whether the focus is in the strip or the app moved it out meanwhile: the
/// caret goes, and the release moves nothing.
#[test]
fn an_escape_ends_a_drag_wherever_the_focus_is() {
    let other = WidgetId::from_hash("other");
    let keys = [10_u64, 20, 30].map(TabKey::of);
    for moved_out in [false, true] {
        let mut h = Harness::acting(SURFACE);
        let frame = |h: &mut Strips| {
            h.frame(|ui| {
                let mut items = items(ui);
                items[0].draggable = true;
                TabStrip::new(&items)
                    .id(strip_id())
                    .show(ui, |ui, chip| chip.show_label(ui))
                    .on_event(ui, |operation| operation);
                Block::new()
                    .id(other)
                    .size((10.0, 10.0))
                    .sense(Sense::CLICK)
                    .focusable(true)
                    .show(ui);
            });
            (h.take_actions(), carried(h, strip_id(), &keys))
        };
        frame(&mut h);
        h.press(TabStrip::chip_id(strip_id(), keys[0]), PointerButton::Left);
        h.drag_to(h.center_of(TabStrip::chip_id(strip_id(), keys[2])) + Vec2::new(4.0, 0.0));
        assert_eq!(frame(&mut h), (vec![], (Some(0), true)));
        if moved_out {
            h.command(|commands| commands.focus(other));
            assert_eq!(frame(&mut h), (vec![], (Some(0), true)));
        }
        assert_eq!(
            h.ui().focused(),
            Some(if moved_out { other } else { strip_id() })
        );
        h.key(Key::Escape);
        assert_eq!(frame(&mut h), (vec![], (None, false)), "{moved_out}");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h), (vec![], (None, false)), "{moved_out}");
    }
}

/// Escape while a chip is carried is the strip's, not the dialog's around it, from the frame after
/// the drag started: it ends the drag, and the next one closes the dialog.
#[test]
fn an_escape_that_ends_a_drag_leaves_the_dialog_open() {
    let view = WidgetId::from_hash("test.dialog-view");
    let strip = TabbedView::strip_id(view);
    let mut h = Harness::acting(SURFACE);
    let frame = |h: &mut Harness<OverlayClose>| {
        h.frame(|ui| {
            Modal::new()
                .id(WidgetId::from_hash("dialog"))
                .show(ui, |ui| {
                    TabbedView::new(0, &PAGES, |name| name)
                        .id(view)
                        .size((300.0, 200.0))
                        .draggable(true)
                        .show(ui, |_, _| {});
                })
                .response
                .on_close(ui, |how| how);
        });
        let dragging = TabStrip::dragging(h.ui(), strip).is_some();
        (dragging, h.take_actions())
    };
    frame(&mut h);
    let at = h.center_of(TabStrip::chip_id(strip, TabKey::of(0_usize)));
    h.press(at, PointerButton::Left);
    frame(&mut h);
    h.drag_to(at + Vec2::new(60.0, 0.0));
    assert_eq!(frame(&mut h), (true, vec![]), "premise");
    h.key(Key::Escape);
    assert_eq!(frame(&mut h), (false, vec![]), "the drag ends");
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h), (false, vec![]));
    h.key(Key::Escape);
    assert_eq!(frame(&mut h), (false, vec![OverlayClose::Dismissed]));
}

/// A click of a close button shows the pages left in its own frame, and none of them gives a second
/// close under the button still held.
#[test]
fn a_close_shows_the_pages_left_in_its_frame() {
    let view = WidgetId::from_hash("test.close");
    let strip = TabbedView::strip_id(view);
    let mut h = Harness::acting(SURFACE);
    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
    let mut pages = Pages::showing(2);
    let mut frame = |h: &mut Strips| {
        view_gives(h, &mut pages, |ui, pages| {
            TabbedView::new(pages.shown, &pages.names, |name| name)
                .id(view)
                .closable(true)
                .show(ui, |_, idx| idx)
        })
    };
    frame(&mut h);
    h.click(TabStrip::close_id(strip, TabKey::of(0_usize)));
    assert_eq!(frame(&mut h), (vec![TabOperation::Close(0)], Some(1)));
    assert_eq!(frame(&mut h), (vec![], Some(1)));
    assert_eq!(pages.names, PAGES[1..]);
}

/// A keyed view names chips by page, not slot, for ids and drags.
#[test]
fn a_keyed_view_keeps_each_chip_with_its_page() {
    let view = WidgetId::from_hash("test.keyed");
    let strip = TabbedView::strip_id(view);
    let chip = |name: &str| TabStrip::chip_id(strip, TabKey::of(name));
    let mut pages = Pages::showing(0);
    let frame = |h: &mut Strips, pages: &mut Pages| {
        view_gives(h, pages, |ui, pages| {
            TabbedView::new(pages.shown, &pages.names, |name| name)
                .id(view)
                .draggable(true)
                .keyed(|name: &&str| *name)
                .show(ui, |_, idx| idx)
        })
    };

    let mut h = Harness::acting(SURFACE);
    frame(&mut h, &mut pages);
    let geometry_before = h.rect(chip("Geometry")).expect("Geometry's chip");
    let color = h.rect(chip("Color")).expect("Color's chip");
    assert!(
        h.rect(TabStrip::chip_id(strip, TabKey::of(1_usize)))
            .is_none(),
        "no index keys"
    );
    pages.names.remove(0);
    frame(&mut h, &mut pages);
    let geometry_after = h.rect(chip("Geometry")).expect("Geometry's chip survives");
    assert_eq!(
        geometry_after.min.x, color.min.x,
        "it moved to the left edge"
    );
    assert!(geometry_after.min.x < geometry_before.min.x);

    pages = Pages::showing(0);
    frame(&mut h, &mut pages);
    h.press(chip("Color"), PointerButton::Left);
    h.drag_to(h.center_of(chip("Metadata")) + Vec2::new(4.0, 0.0));
    frame(&mut h, &mut pages);
    h.release(PointerButton::Left);
    let moved = TabOperation::Move(TabMove { from: 0, to: 3 });
    assert_eq!(frame(&mut h, &mut pages), (vec![moved], Some(2)));
    assert!(
        h.rect(chip("Color")).unwrap().min.x > h.rect(chip("Metadata")).unwrap().min.x,
        "Color stands last"
    );
}

/// Where an index lands when `from` moves into gap `to`, for pages [A, B, C, D]; and where
/// the visible index goes when one page closes.
#[test]
fn a_move_and_a_close_carry_every_index_with_its_page() {
    for (from, to, after) in [
        (0, 4, [3, 0, 1, 2]),
        (3, 0, [1, 2, 3, 0]),
        (1, 3, [0, 2, 1, 3]),
        (1, 1, [0, 1, 2, 3]),
        (1, 2, [0, 1, 2, 3]),
    ] {
        for (idx, want) in after.into_iter().enumerate() {
            assert_eq!(
                reindex::after_move(idx, from, to),
                want,
                "{from} into {to}: {idx}"
            );
        }
        assert_eq!(reindex::landing(from, to), after[from], "{from} into {to}");
    }

    // [A, B, C, D] showing `idx`, closing `removed`: an earlier close slides the
    // index down, a later one leaves it, closing the shown page shows the one
    // that took its slot, or the one before where it was last.
    for (idx, removed, want) in [(2, 0, 1), (2, 3, 2), (2, 2, 2), (3, 3, 2), (0, 0, 0)] {
        assert_eq!(
            reindex::after_removal(idx, removed, 4),
            want,
            "showing {idx}, closing {removed}"
        );
    }
    assert_eq!(reindex::after_removal(0, 0, 1), 0, "an emptied strip");
}

/// The chevron appears while a chip is *partly* out of sight. Self-calibrating:
/// measure the chips, then cut the band halfway through the last one.
#[test]
fn a_partly_clipped_chip_raises_the_overflow_chevron() {
    let build = |width: f32| {
        move |ui: &mut Ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .overflow(TabOverflow::Menu)
                .size((Sizing::fixed(width), Sizing::HUG))
                .show(ui, |ui, chip| chip.show_label(ui));
        }
    };
    let chevron = strip_id().with("overflow");
    let last = TabStrip::chip_id(strip_id(), TabKey::of(30_u64));

    // Wide enough for all three: no chip is cut, and no chevron.
    let mut h = Harness::mono(SURFACE);
    h.prime(2, build(SURFACE.x as f32));
    let whole = h.layout_rect(last);
    let strip_left = h.layout_rect(strip_id()).unwrap().min.x;
    assert!(
        h.rect(chevron).is_none(),
        "premise: nothing is hidden, so nothing offers a menu",
    );

    // Half of the last chip, measured from the strip's own left edge.
    let half_way = whole.unwrap().min.x + whole.unwrap().size.w * 0.5 - strip_left;
    let mut h = Harness::mono(SURFACE);
    h.prime(2, build(half_way));
    assert!(
        h.rect(chevron).is_some(),
        "a chip cut in half is a chip the strip cannot show whole",
    );
    // Three dots in the cross's proportions: the stock 8 px cross at a 1.5 px stroke spaces them
    // 8 · 7 / 12 ≈ 4.67 apart about the 16 px button's center, each 2 · 1.5 = 3 across.
    let node = h.node_for_widget_id(chevron);
    let dots: Vec<Rect> = h
        .ui()
        .tree(Layer::Main)
        .shapes_of(node)
        .filter_map(|shape| match shape {
            ShapeRecord::Closed {
                geometry:
                    ClosedGeometry::Box(BoxGeometry {
                        local_rect: Some(rect),
                        ..
                    }),
                paint: ClosedPaint::Fill(LoweredPaint { .. }),
            } => Some(*rect),
            _ => None,
        })
        .collect();
    let pitch = 8.0 * 7.0 / 12.0;
    assert_eq!(
        dots,
        [-pitch, 0.0, pitch].map(|dx| Rect::new(8.0 + dx - 1.5, 6.5, 3.0, 3.0)),
    );

    // The chevron opens the menu, whose row activates its tab.
    let mut h = Harness::acting(SURFACE);
    let picks = |h: &mut Strips| {
        strip_gives(h, |strip| {
            strip
                .selected_idx(0)
                .overflow(TabOverflow::Menu)
                .size((Sizing::fixed(half_way), Sizing::HUG))
        })
    };
    picks(&mut h);
    h.click(chevron);
    assert_eq!(picks(&mut h), []);
    h.click(chevron.with(TabKey::of(30_u64)));
    assert_eq!(picks(&mut h), [TabOperation::Activate(2)]);

    let mut h = Harness::mono(SURFACE);
    h.prime(2, build(half_way));
    // Menu state is the chevron's: it comes back closed.
    h.click(chevron);
    h.frame(build(half_way));
    assert!(Menu::is_open(h.ui(), chevron), "premise: the menu is open");
    h.frame(|_| {});
    h.frame(build(half_way));
    assert!(
        !Menu::is_open(h.ui(), chevron),
        "the strip came back with its menu closed"
    );
}

/// Whether the chevron shows depends on the strip's width alone, not on whether it showed: a strip
/// as wide as its chips shows none, come to from half that width, where it shows one, and from
/// twice it; a pixel less shows one from either. It shows in the frame that gives the strip its
/// width, the first and the one it comes back from collapsed among them.
#[test]
fn the_overflow_chevron_goes_where_the_chips_fit_without_it() {
    let recorded = |h: &mut Harness, frames: u32, width: f32, visibility: Visibility| {
        h.prime(frames, |ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(0)
                .overflow(TabOverflow::Menu)
                .size((Sizing::fixed(width), Sizing::HUG))
                .visibility(visibility)
                .show(ui, |ui, chip| chip.show_label(ui));
        });
        h.rect(strip_id().with("overflow")).is_some()
    };
    let frame = |h: &mut Harness, width: f32| recorded(h, 1, width, Visibility::Visible);
    let chip = |h: &Harness, key: u64| {
        h.layout_rect(TabStrip::chip_id(strip_id(), TabKey::of(key)))
            .unwrap()
    };
    let mut h = Harness::mono(SURFACE);
    assert!(!frame(&mut h, 600.0), "premise: 600 holds every chip");
    let padding = h.ui().theme().tabs.strip_padding.sums().w;
    let exact = chip(&h, 30).max().x - chip(&h, 10).min.x + padding;
    for from in [exact * 0.5, exact * 2.0] {
        assert_eq!(frame(&mut h, from), from < exact, "from {from}");
        assert!(!frame(&mut h, exact), "an exact fit, from {from}");
        frame(&mut h, from);
        assert!(frame(&mut h, exact - 1.0), "a pixel short, from {from}");
    }
    for (width, shows) in [(exact, false), (exact - 1.0, true)] {
        recorded(&mut h, 3, width, Visibility::Collapsed);
        assert_eq!(frame(&mut h, width), shows, "{width}, back from collapsed");
        let mut fresh = Harness::mono(SURFACE);
        assert_eq!(frame(&mut fresh, width), shows, "{width}, the first frame");
    }
}

/// The tab that first overflows a strip opens whole, beside the chevron it brings: a strip as wide
/// as its three chips gets a fourth, selected, and shows all of it from the second frame on.
#[test]
fn the_chip_that_brings_the_chevron_is_shown_whole() {
    let frame = |h: &mut Harness, width: f32, count: usize| {
        h.step(|ui| {
            let mut items = items(ui);
            items.push(TabItem::new(TabKey::of(40_u64), ui.intern("delta delta")));
            items.truncate(count);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(count - 1)
                .overflow(TabOverflow::Menu)
                .size((Sizing::fixed(width), Sizing::HUG))
                .show(ui, |ui, chip| chip.show_label(ui));
        });
    };
    let chip = |key: u64| TabStrip::chip_id(strip_id(), TabKey::of(key));
    let mut h = Harness::mono(SURFACE);
    for _ in 0..3 {
        frame(&mut h, SURFACE.x as f32, 3);
    }
    let padding = h.ui().theme().tabs.strip_padding.sums().w;
    let edge = |h: &Harness, key: u64| h.layout_rect(chip(key)).unwrap();
    let exact = edge(&h, 30).max().x - edge(&h, 10).min.x + padding;
    for _ in 0..3 {
        frame(&mut h, exact, 3);
    }
    let chevron = strip_id().with("overflow");
    assert!(h.rect(chevron).is_none(), "premise: three chips fit");
    for frames in 1..=4 {
        frame(&mut h, exact, 4);
        if frames >= 2 {
            assert!(h.rect(chevron).is_some(), "after {frames}");
            let whole = h.layout_rect(chip(40)).unwrap().size.w;
            assert_eq!(h.rect(chip(40)).unwrap().size.w, whole, "after {frames}");
        }
    }
}

/// The builders set no size the caller did not: `show` lays the fill under the caller's.
#[test]
fn a_new_strip_and_view_have_no_authored_size() {
    use crate::widgets::tabs::tab_strip::TabStrip;
    use crate::widgets::tabs::tabbed_view::TabbedView;
    let mut strip = TabStrip::new(&[]);
    assert_eq!(strip.configure().authored().size(), None);
    let mut view = TabbedView::new(0, &["a"], |s: &&str| s);
    assert_eq!(view.configure().authored().size(), None);
}

/// The overflow menu marks the selected chip and a keyboard open lands on its row; `menu_style`
/// restyles it, a padding 9 px wider on each edge making it 2 × 9 taller, and its rows, 5 px more
/// on each edge making each of the three 2 × 5 taller.
#[test]
fn the_overflow_menu_opens_on_the_selected_chip_in_its_menu_style() {
    let chevron = strip_id().with("overflow");
    let open = |styled: bool| {
        let mut menu = Theme::stock(ColorScheme::Dark).menu;
        menu.padding = menu.padding + Spacing::all(9.0);
        menu.item.defaults.padding = menu.item.defaults.padding + Spacing::all(5.0);
        let mut build = |ui: &mut Ui| {
            let items = items(ui);
            TabStrip::new(&items)
                .id(strip_id())
                .selected_idx(1)
                .overflow(TabOverflow::Menu)
                .menu_style(styled.then_some(&menu))
                .size((Sizing::fixed(60.0), Sizing::HUG))
                .show(ui, |ui, chip| chip.show_label(ui));
        };
        let mut h = Harness::mono(SURFACE);
        h.prime(2, &mut build);
        h.key(Key::Tab);
        h.frame(&mut build);
        h.command(|commands| Menu::open(commands, chevron));
        h.frame(&mut build);
        h.frame(&mut build);
        let height = h
            .rect(Menu::menu_id(chevron))
            .expect("the menu is open")
            .size
            .h;
        (h.ui().focused(), height)
    };
    let (focus, plain) = open(false);
    assert_eq!(
        focus,
        Some(chevron.with(TabKey::of(20_u64))),
        "the selected chip's row"
    );
    let (_, styled) = open(true);
    assert_eq!(styled - plain, 2.0 * 9.0 + 3.0 * 2.0 * 5.0);
}

/// A tabbed view hands its `menu_style` to its strip's overflow menu: a padding 9 px wider on
/// each edge makes the menu 2 × 9 taller.
#[test]
fn a_tabbed_view_restyles_its_overflow_menu() {
    const PAGES: [&str; 3] = ["alpha", "beta", "gamma"];
    let view = WidgetId::from_hash("view");
    let chevron = view.with("strip").with("overflow");
    let height = |styled: bool| {
        let mut menu = Theme::stock(ColorScheme::Dark).menu;
        menu.padding = menu.padding + Spacing::all(9.0);
        let mut build = |ui: &mut Ui| {
            TabbedView::new(0, &PAGES, |name| name)
                .id(view)
                .overflow(TabOverflow::Menu)
                .menu_style(styled.then_some(&menu))
                .size((Sizing::fixed(60.0), Sizing::fixed(80.0)))
                .show(ui, |_, _| {});
        };
        let mut h = Harness::mono(SURFACE);
        h.prime(2, &mut build);
        h.command(|commands| Menu::open(commands, chevron));
        h.frame(&mut build);
        h.rect(Menu::menu_id(chevron))
            .expect("the menu is open")
            .size
            .h
    };
    assert_eq!(height(true) - height(false), 2.0 * 9.0);
}

/// A chip wears the corners of the look it picks, as a theme file gives them: rounded on all four
/// corners here, where the stock theme rounds the top two, on the selected and an unselected
/// chip alike, the resting unselected look given a fill so it paints.
#[test]
fn a_chip_wears_its_looks_corners() {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::geometry::corners::Corners;

    let mut h = Harness::mono(SURFACE);
    let corners = Corners::all(5.0);
    let tabs = &mut h.ui_mut().theme_mut().tabs;
    for look in tabs
        .selected
        .each_mut()
        .into_iter()
        .chain(tabs.unselected.each_mut())
    {
        look.chrome.corners = corners;
    }
    tabs.unselected.normal.chrome.paint.fill = RgbaF32::WHITE.into();
    strip_frame(&mut h, 0);
    strip_frame(&mut h, 0);
    for key in [10_u64, 20] {
        let chip = TabStrip::chip_id(strip_id(), TabKey::of(key));
        let node = h.node_for_widget_id(chip);
        let worn = h
            .ui()
            .tree(Layer::Main)
            .chrome(node)
            .expect("the chip paints its chrome")
            .corners;
        assert_eq!(worn, corners, "chip {key}");
    }
}
