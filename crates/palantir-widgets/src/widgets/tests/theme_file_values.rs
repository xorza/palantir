//! Every number a theme file can carry is rejected on load or safe for the bundled widgets to
//! render.
//!
//! Each numeric literal in the serialized default theme is replaced in turn with hostile values,
//! and a document that still loads is rendered.

use crate::layouts::track::Track;
use std::convert::Infallible;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::time::Duration;

use glam::{UVec2, Vec2};
use ron::ser::{self, PrettyConfig};

use crate::tests_kit::harness_kit::{self, Ui};
use crate::theme::Theme;
use crate::widgets::button::Button;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::dock::dock_operation::{DockDrop, DockOperation};
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_tabs::DockTabs;
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::dock::split_side::SplitSide;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::expander::Expander;
use crate::widgets::grid::Grid;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu_bar::MenuBar;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::radio_group::{RadioGroup, RadioLook};
use crate::widgets::scroll::Scroll;
use crate::widgets::separator::Separator;
use crate::widgets::slider::Slider;
use crate::widgets::spinner::Spinner;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::switch::Switch;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::tooltip::Tooltip;
use palantir_core::widget::Recorder;
use palantir_core::{
    Anchor, ColorScheme, Configure, FontScope, InternedStr, Rect, Response, RgbaF32, Shortcut,
    Size, Sizing, TextShaper, WidgetId,
};
use palantir_host::{Harness, HarnessDepth};

/// The default theme as RON text, the document each number is edited in.
fn default_theme_text() -> String {
    ser::to_string_pretty(&Theme::stock(ColorScheme::Dark), PrettyConfig::default())
        .expect("serialize")
}

/// The values each number is set to in turn. `8192.0` is the largest length a file holds
/// (`domain::MAX_BOUNDED_LENGTH`), and `1e30` one far past it.
const SUSPECTS: [&str; 8] = [
    "NaN", "inf", "-inf", "-1.0", "0.0", "1e-30", "8192.0", "1e30",
];

/// Byte ranges of numeric literals in `ron`, outside strings and identifiers.
fn numbers(ron: &str) -> Vec<Range<usize>> {
    let bytes = ron.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut in_string) = (0, false);
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            match c {
                b'\\' => i += 1,
                b'"' => in_string = false,
                _ => {}
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        let starts_number =
            c.is_ascii_digit() || (c == b'-' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit));
        let after_identifier =
            i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if starts_number && !after_identifier {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            out.push(start..i);
            continue;
        }
        i += 1;
    }
    out
}

static QUALITIES: [&str; 2] = ["Draft", "Final"];

#[derive(Debug)]
struct Forms {
    name: String,
    checked: bool,
    on: bool,
    pick: u8,
    quality: &'static str,
    value: f64,
}

impl Default for Forms {
    fn default() -> Self {
        Self {
            name: String::from("name"),
            checked: true,
            on: true,
            pick: 1,
            quality: QUALITIES[1],
            value: 0.5,
        }
    }
}

/// One of each form widget, a container of each kind, and each kind of text.
fn forms(ui: &mut Ui, f: &Forms) {
    Panel::vstack()
        .id_salt("probe-forms")
        .padding(8.0)
        .gap(8.0)
        .show(ui, |ui| {
            EditableLabel::new("title").id_salt("probe-title").show(ui);
            Text::new("caption").id_salt("probe-caption").show(ui);
            TextEdit::new(f.name.as_str())
                .id_salt("probe-edit")
                .show(ui);
            Checkbox::new(f.checked)
                .id_salt("probe-check")
                .label("check")
                .show(ui);
            Switch::new(f.on)
                .id_salt("probe-switch")
                .label("switch")
                .show(ui);
            RadioGroup::new(&f.pick)
                .id_salt("probe-radio")
                .show(ui, |ui, options| {
                    for pick in 0..2 {
                        options.option(pick).label("radio").show(ui);
                    }
                });
            RadioGroup::new(&f.pick)
                .id_salt("probe-segments")
                .look(RadioLook::Segment(None))
                .show(ui, |ui, options| {
                    for pick in 0..2 {
                        options.option(pick).label("segment").show(ui);
                    }
                });
            MenuBar::new().id_salt("probe-bar").show(ui, |bar| {
                bar.menu("File", |_| {});
            });
            ColorSwatch::new(RgbaF32::WHITE)
                .id_salt("probe-swatch")
                .disabled(true)
                .show(ui);
            ComboBox::new(&f.quality, QUALITIES, |text| *text)
                .id_salt("probe-combo")
                .show(ui);
            Slider::new(f.value, 0.0..=1.0)
                .id_salt("probe-slider")
                .show(ui);
            DragValue::new(f.value).id_salt("probe-drag").show(ui);
            Button::new("go").id_salt("probe-button").show(ui);
            ProgressBar::new(0.5).id_salt("probe-progress").show(ui);
            Separator::horizontal().id_salt("probe-separator").show(ui);
            Expander::new("more")
                .id_salt("probe-expander")
                .start_open(true)
                .show(ui, |ui| {
                    Text::new("body").id_salt("probe-body").show(ui);
                });
            Grid::new()
                .id_salt("probe-grid")
                .cols(&[Track::HUG, Track::FILL])
                .rows(&[Track::HUG])
                .show(ui, |grid| {
                    grid.cell((0, 0), |ui| {
                        Text::new("cell").id_salt("probe-cell").show(ui)
                    });
                });
            Scroll::vertical()
                .id_salt("probe-scroll")
                .size((Sizing::FILL, 40.0))
                .show(ui, |ui| {
                    Panel::vstack()
                        .id_salt("probe-scrolled")
                        .size((Sizing::FILL, 120.0))
                        .show(ui, |_| {});
                });
            Panel::hstack()
                .id_salt("probe-split-row")
                .size((Sizing::FILL, 60.0))
                .show(ui, |ui| {
                    Splitter::row(SplitSize::HALF)
                        .id_salt("probe-split")
                        .min_pane(20.0)
                        .show(ui, |ui, _| {
                            Panel::vstack().auto_id().show(ui, |_| {});
                        });
                });
        });
}

/// Every themed surface one frame can draw: the form widgets, a dock with its tab strips, an open
/// context menu and popup, and a shown tooltip.
fn probe(ui: &mut Ui, scene: &Scene) {
    forms(ui, &scene.forms);
    DockView::new(&scene.dock)
        .id(WidgetId::from_hash("probe-dock"))
        .show(ui, &mut Panes);
    Menu::for_id(MENU_ID).show(ui, |ui| {
        MenuItem::new("Copy").shortcut(Shortcut::ctrl('C')).show(ui);
        MenuSeparator::new().show(ui);
        MenuItem::new("Paste").show(ui);
    });
    let mut hovered = Response::idle(TIP_ID);
    hovered.rect = Some(Rect::new(40.0, 40.0, 40.0, 24.0));
    hovered.pointer_over = true;
    Tooltip::on(&hovered, "tip").delay(Duration::ZERO).show(ui);
    Popup::new()
        .id(POPUP_ID)
        .anchor(Anchor::at_point(Vec2::new(200.0, 200.0)))
        .click_outside(None)
        .show(ui, |ui| {
            Text::new("popup").id_salt("probe-popup-text").show(ui);
        });
    Spinner::new()
        .id(WidgetId::from_hash("probe-spinner"))
        .show(ui);
    ColorPicker::new(scene.color)
        .id(WidgetId::from_hash("probe-picker"))
        .alpha(true)
        .show(ui);
}

/// A modal, in a frame of its own: it cancels a menu open before it.
fn probe_modal(ui: &mut Ui) {
    Modal::new()
        .id(WidgetId::from_hash("probe-modal"))
        .show(ui, |_| {});
}

const MENU_ID: WidgetId = WidgetId::named("probe-menu");
const POPUP_ID: WidgetId = WidgetId::named("probe-popup");
const TIP_ID: WidgetId = WidgetId::named("probe-tip-trigger");

#[derive(Debug)]
struct Scene {
    forms: Forms,
    dock: DockState<u32>,
    color: RgbaF32,
}

/// Two strips over a divider, of two tabs and of one.
fn dock() -> DockState<u32> {
    let mut dock = DockState::new(0);
    let group = dock.primary().id();
    for tab in [1, 2] {
        dock.apply(DockOperation::OpenTab { tab });
    }
    dock.apply(DockOperation::MoveTab {
        tab: 2,
        to: DockDrop::Split {
            group,
            side: SplitSide::Right,
            size: SplitSize::HALF,
        },
    });
    dock
}

#[derive(Debug)]
struct Panes;

impl DockTabs for Panes {
    type Tab = u32;
    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: u32) -> InternedStr {
        ui.intern(["canvas", "layers", "console"][tab as usize])
    }

    fn body(&mut self, ui: &mut Ui, tab: u32, _size: Option<Size>) {
        Text::new("body").id_salt(tab).show(ui);
    }
}

/// A frame of [`probe_modal`], then one of [`probe`] with the menu opened before it, under `theme`,
/// shaped by `shaper`: real shaping, so a font size reaches the shaper and the ink it measures.
fn render(theme: Theme, shaper: &TextShaper) -> Harness {
    let h = Harness::builder(UVec2::new(640, 480))
        .shaper(shaper.clone())
        .depth(HarnessDepth::Compose)
        .build();
    let mut h = harness_kit::dressed(h, theme);
    h.frame(probe_modal);
    h.command(|commands| Menu::open_at(commands, MENU_ID, Vec2::new(20.0, 20.0)));
    let scene = Scene {
        forms: Forms::default(),
        dock: dock(),
        color: RgbaF32::srgb(0.2, 0.4, 0.6).with_alpha(0.5),
    };
    h.frame(|ui| probe(ui, &scene));
    h
}

fn line_of(ron: &str, at: usize) -> &str {
    let start = ron[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = ron[at..].find('\n').map_or(ron.len(), |i| at + i);
    ron[start..end].trim()
}

/// Every `SHARDS`-th number of the default theme, from the `shard`-th, set to each suspect
/// value, loads and renders, or is refused on load. One shaper serves every render of the shard,
/// as building one per document would dominate the walk's time.
fn walk(shard: usize) {
    let base = default_theme_text();
    let shaper = TextShaper::with_fonts(FontScope::Bundled);
    for span in numbers(&base).into_iter().skip(shard).step_by(SHARDS) {
        for suspect in SUSPECTS {
            let document = format!("{}{suspect}{}", &base[..span.start], &base[span.end..]);
            let Ok(theme) = ron::from_str::<Theme>(&document) else {
                continue;
            };
            let field = line_of(&base, span.start);
            // A panic fails the walk at once, so no later render reads a shaper it left
            // half-written.
            let rendered = panic::catch_unwind(AssertUnwindSafe(|| render(theme, &shaper)));
            assert!(
                rendered.is_ok(),
                "`{field}` set to {suspect} loads, and rendering it panics",
            );
        }
    }
}

/// Every number that loads at 8192 on its own set to 8192 at once: code adds theme lengths before
/// it packs them into f16 lanes, which one number at a time never reaches.
#[test]
fn every_number_at_the_length_bound_at_once_renders() {
    const BOUND: &str = "8192.0";
    let base = default_theme_text();
    let splice = |document: &mut String, span: &Range<usize>| {
        document.replace_range(span.clone(), BOUND);
    };
    let taken: Vec<Range<usize>> = numbers(&base)
        .into_iter()
        .filter(|span| {
            let mut document = base.clone();
            splice(&mut document, span);
            ron::from_str::<Theme>(&document).is_ok()
        })
        .collect();
    assert!(
        taken.len() > 50,
        "only {} numbers take {BOUND}",
        taken.len()
    );
    let mut document = base;
    for span in taken.iter().rev() {
        splice(&mut document, span);
    }
    let theme = ron::from_str::<Theme>(&document).expect("each number loads at the bound");
    let _ = render(theme, &TextShaper::with_fonts(FontScope::Bundled));
}

/// The default theme's probe frame opens the menu and the popup and shows the tooltip, so the walk
/// reaches their theme values.
#[test]
fn the_probe_draws_the_overlays() {
    let h = render(
        Theme::stock(ColorScheme::Dark),
        &TextShaper::with_fonts(FontScope::Bundled),
    );
    for id in [Menu::menu_id(MENU_ID), POPUP_ID, Tooltip::bubble_id(TIP_ID)] {
        assert!(!h.drawn(id).is_empty(), "{id:?} draws nothing");
    }
}

#[test]
fn the_walk_finds_the_theme_numbers() {
    let base = default_theme_text();
    let spans = numbers(&base);
    assert!(spans.len() > 100, "found only {} numbers", spans.len());
    assert!(
        spans
            .iter()
            .all(|span| base[span.clone()].parse::<f64>().is_ok())
    );
}

/// No number of the theme loads as NaN, so each field names its kind by a file reader or holds it by
/// type. `#[derive(ThemeSlots)]` checks a style built in code by the reader's kind, so a number that
/// named none would go unchecked there too.
#[test]
fn every_number_names_its_kind() {
    let base = default_theme_text();
    for span in numbers(&base) {
        let document = format!("{}NaN{}", &base[..span.start], &base[span.end..]);
        let loads = ron::from_str::<Theme>(&document).is_ok();
        assert!(!loads, "`{}` takes NaN", line_of(&base, span.start));
    }
}

/// Fits the per-test budget: the whole walk takes about 1.2 s on one thread in the debug test
/// profile, so a shard about 0.3 s.
const SHARDS: usize = 4;

#[test]
fn file_values_shard_0() {
    walk(0);
}

#[test]
fn file_values_shard_1() {
    walk(1);
}

#[test]
fn file_values_shard_2() {
    walk(2);
}

#[test]
fn file_values_shard_3() {
    walk(3);
}
