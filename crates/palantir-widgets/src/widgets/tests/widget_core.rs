//! The node setters and ids as each bundled widget hands them to its `Widget`, which
//! `widget_core`'s own tests cannot name.

use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;

use glam::{UVec2, Vec2};

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::expander::Expander;
use crate::widgets::gpu_view::GpuView;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu_bar::MenuBar;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::radio_group::RadioGroup;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::zoom_config::ZoomConfig;
use crate::widgets::separator::Separator;
use crate::widgets::slider::Slider;
use crate::widgets::spinner::Spinner;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::switch::Switch;
use crate::widgets::tabs::tab_strip::TabStrip;
use crate::widgets::tabs::tabbed_view::TabbedView;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::{
    block::Block, button::Button, canvas::Canvas, grid::Grid, panel::Panel, text::Text,
};
use palantir_core::internals::{IdRecipe, ScopedRecipe, Ui, domain};
use palantir_core::suite_internals::{NoopPaint, id_recipe, panic_probe, spacing};
use palantir_core::widget::ConfigureDefaults;
use palantir_core::{
    Axis, Border, Chrome, ColorCoords, ColorModel, Configure, Layer, RgbaF32, Sense, Size, Sizing,
    Spacing, TextShaper, TranslateScale, WidgetId,
};
use palantir_host::{Harness, HarnessDepth};

fn id_of<W: Configure>(mut w: W) -> WidgetId {
    // No parent context: `IdRecipe::raw_id(None)` yields the bare id.
    id_recipe(w.configure()).raw_id(None)
}

#[test]
fn widget_specific_node_setters_reach_the_inner_node() {
    let transform = TranslateScale::new(Vec2::new(4.0, 5.0), 2.0);
    let mut panel = Panel::hstack().transform(transform);
    let mut grid = Grid::new().transform(transform);
    assert_eq!(panel.configure().authored().transform(), transform);
    assert_eq!(grid.configure().authored().transform(), transform);

    let mut item = MenuItem::new("Open").disabled(false);
    assert!(!item.configure().authored().disabled());

    let mut scroll = Scroll::both().zoom_config(ZoomConfig::default());
    assert_eq!(
        scroll.configure().authored().sense(),
        Sense::SCROLL | Sense::PINCH,
    );
}

/// Every constructor takes its caller's line for its id, so two widgets a caller writes on two
/// lines keep two states: one without `#[track_caller]` names a line of its own file, which makes
/// all its widgets twins. A constructor that derives its id from an argument is no row:
/// `PopupTrigger::on`, `Tooltip::on` and `Menu`'s others.
#[test]
fn every_constructor_takes_its_call_site_for_an_id() {
    fn site<W: Configure>(mut widget: W) -> &'static Location<'static> {
        match id_recipe(widget.configure()) {
            IdRecipe::Scoped(ScopedRecipe::Auto(at)) => at,
            other => panic!("no call site: {other:?}"),
        }
    }
    let color = RgbaF32::WHITE;
    let coords = ColorCoords::new(ColorModel::Hsv, 0.0, 0.0, 1.0);
    let number = 0.5_f64;
    let (text, split) = (String::new(), SplitSize::HALF);
    let paint = Rc::new(RefCell::new(NoopPaint));
    let dock = DockState::new(0_u32);
    let rows = [
        ("Block", site(Block::new())),
        ("DockView", site(DockView::new(&dock))),
        ("Button", site(Button::unlabeled())),
        ("Checkbox", site(Checkbox::new(false))),
        (
            "ColorButton",
            site(ColorButton::new(ColorPicker::new(color))),
        ),
        ("ColorField", site(ColorField::new(coords))),
        ("ColorPicker", site(ColorPicker::new(color))),
        ("ColorStrip::hue", site(ColorStrip::hue(coords))),
        ("ColorStrip::alpha", site(ColorStrip::alpha(color))),
        ("ColorSwatch", site(ColorSwatch::new(RgbaF32::WHITE))),
        ("ComboBox::new", site(ComboBox::new(&"a", ["a"], |_| "a"))),
        ("DragValue", site(DragValue::new(number))),
        ("EditableLabel", site(EditableLabel::new("a"))),
        ("Expander", site(Expander::new("a"))),
        ("GpuView", site(GpuView::new(&paint))),
        ("Grid", site(Grid::new())),
        ("MenuBar", site(MenuBar::new())),
        ("MenuItem", site(MenuItem::new("a"))),
        ("MenuSeparator", site(MenuSeparator::new())),
        ("Modal", site(Modal::new())),
        ("Panel::hstack", site(Panel::hstack())),
        ("Panel::vstack", site(Panel::vstack())),
        ("Panel::along", site(Panel::along(Axis::X))),
        ("Panel::wrap_hstack", site(Panel::wrap_hstack())),
        ("Panel::wrap_vstack", site(Panel::wrap_vstack())),
        ("Panel::wrap_along", site(Panel::wrap_along(Axis::X))),
        ("Panel::zstack", site(Panel::zstack())),
        ("Canvas", site(Canvas::new())),
        ("Popup", site(Popup::new())),
        ("ProgressBar", site(ProgressBar::new(0.5))),
        ("RadioGroup", site(RadioGroup::new(&0))),
        ("Scroll::vertical", site(Scroll::vertical())),
        ("Scroll::horizontal", site(Scroll::horizontal())),
        ("Scroll::both", site(Scroll::both())),
        ("Separator::horizontal", site(Separator::horizontal())),
        ("Separator::vertical", site(Separator::vertical())),
        ("Separator::along", site(Separator::along(Axis::X))),
        ("Slider", site(Slider::new(number, 0.0..=1.0))),
        ("Spinner", site(Spinner::new())),
        ("Splitter::row", site(Splitter::row(split))),
        ("Splitter::col", site(Splitter::col(split))),
        ("Splitter::along", site(Splitter::along(Axis::X, split))),
        ("Switch", site(Switch::new(false))),
        ("TabStrip", site(TabStrip::new(&[]))),
        ("TabbedView::new", site(TabbedView::new(0, &["a"], |_| "a"))),
        ("Text", site(Text::new("a"))),
        ("TextEdit::new", site(TextEdit::new(text.as_str()))),
    ];
    for (constructor, at) in rows {
        assert_eq!(at.file(), file!(), "{constructor} takes {at}");
    }
}

/// `id_salt(...)` overrides `auto_id`: the same key on different lines gives the same id, and
/// another key another.
#[test]
fn id_salt_overrides_auto_id() {
    let first = id_of(Button::unlabeled().id_salt("k"));
    let again = id_of(Button::unlabeled().id_salt("k"));
    assert_eq!(first, again);
    assert_ne!(first, id_of(Button::unlabeled().id_salt("j")));
}

/// [`Configure::auto_id`] takes the id again from its own call site: two buttons of one helper
/// share the helper's line, and `.auto_id()` on two lines of the caller tells them apart.
#[test]
fn auto_id_redirects_to_call_site() {
    fn helper() -> Button<'static> {
        Button::unlabeled().auto_id()
    }
    assert_eq!(id_of(helper()), id_of(helper()));
    let a = id_of(helper().auto_id());
    let b = id_of(helper().auto_id());
    assert_ne!(a, b);
}

/// A themed fallback faces the same check as an authored value, in every build: padding edges are
/// lengths, margin edges offsets. A non-finite edge, or one past an f16 lane as 70000 is, never
/// gets that far: `Spacing` refuses it where it is built.
#[test]
fn spacings_validate_their_kinds_authored_or_themed() {
    type Case = (&'static str, fn() -> Panel);
    let lane = spacing::RULE;
    let cases: &[Case] = &[
        (domain::LENGTH_RULE, || {
            Panel::vstack().default_padding(-1.0)
        }),
        (domain::LENGTH_RULE, || {
            Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, -2.0))
        }),
    ];
    for &(rule, build) in cases {
        panic_probe::assert_panics_with(rule, build);
    }
    let unbuilt: &[fn()] = &[
        || drop(Panel::vstack().default_padding(f32::NAN)),
        || drop(Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, f32::INFINITY))),
        || drop(Panel::vstack().margin(Spacing::new(f32::NEG_INFINITY, 0.0, 0.0, 0.0))),
        || drop(Panel::vstack().default_padding(70000.0)),
        || drop(Panel::vstack().padding(70000.0)),
        || drop(Panel::vstack().default_margin(70000.0)),
        || drop(Panel::vstack().margin(70000.0)),
        || drop(Scroll::vertical().content_margin(70000.0)),
        || drop(Scroll::vertical().inset(70000.0)),
    ];
    for &build in unbuilt {
        panic_probe::assert_panics_with(lane, build);
    }
    // A negative margin is an offset, so it is taken.
    let _ = Panel::vstack().margin(-4.0);
}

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

/// A widget reads its own `disabled` and that of what is around it from this frame's record, ahead
/// of the cascade: as it is disabled, and as it is enabled again.
#[test]
fn a_widget_reads_this_frames_disabled() {
    let id = WidgetId::from_hash("self-disabled");
    let mut h = Harness::mono(UVec2::new(200, 100));
    let record = |ui: &mut Ui, disabled: bool| {
        let panel = Panel::vstack()
            .id(id)
            .sense(Sense::CLICK)
            .disabled(disabled);
        let shown = panel.show(ui, |ui| Button::unlabeled().auto_id().show(ui).disabled);
        [shown.disabled, shown.inner]
    };
    for disabled in [false, true, false] {
        assert_eq!(
            *h.frame_passes(|ui| record(ui, disabled)).a(),
            [disabled; 2]
        );
    }
}

/// One axis set leaves the other at the widget's own default, in a 400 × 300 column. A spinner is
/// round, so the side that is set sizes the other.
#[test]
fn an_axis_set_alone_keeps_the_default_of_the_other() {
    let mut h = Harness::mono(UVec2::new(400, 300));
    let theme = h.ui_mut().theme_part_mut::<WidgetsTheme>();
    theme.slider.knob_diameter = 20.0;
    theme.progress_bar.thickness = 6.0;
    theme.separator.thickness = 2.0;
    theme.color_picker.swatch_size = 22.0;
    theme.spinner.diameter = 24.0;
    let red = RgbaF32::srgb(1.0, 0.0, 0.0);
    let nodes = h.frame_value(|ui| {
        let column = Panel::vstack().auto_id().size(Sizing::FILL);
        column
            .show(ui, |ui| {
                [
                    Slider::new(0.5, 0.0..=1.0).width(50.0).show(ui).node(ui),
                    Slider::new(0.5, 0.0..=1.0).height(30.0).show(ui).node(ui),
                    ProgressBar::new(0.5).width(50.0).show(ui).node(ui),
                    ProgressBar::new(0.5).height(9.0).show(ui).node(ui),
                    Separator::horizontal().width(50.0).show(ui).node(ui),
                    Separator::horizontal().height(9.0).show(ui).node(ui),
                    ColorSwatch::new(red).width(50.0).show(ui).node(ui),
                    ColorSwatch::new(red).height(9.0).show(ui).node(ui),
                    Spinner::new().width(50.0).show(ui).node(ui),
                    Spinner::new().height(9.0).show(ui).node(ui),
                    Spinner::new().size((50.0, 9.0)).show(ui).node(ui),
                ]
            })
            .inner
    });
    let sizes = nodes.map(|node| {
        let Size { w, h } = h.ui().arranged_rect(Layer::Main, node).size;
        (w, h)
    });
    assert_eq!(
        sizes,
        [
            (50.0, 20.0),
            (400.0, 30.0),
            (50.0, 6.0),
            (400.0, 9.0),
            (50.0, 2.0),
            (400.0, 9.0),
            (50.0, 22.0),
            (22.0, 9.0),
            (50.0, 50.0),
            (9.0, 9.0),
            (50.0, 9.0),
        ]
    );
}
