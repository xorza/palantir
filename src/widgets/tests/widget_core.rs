//! The node setters and ids as each bundled widget hands them to its `Widget`, which
//! `widget_core`'s own tests cannot name.

use crate::gpu::gpu_paint::gpu_paint_ref::test_internals::NoopPaint;
use crate::host::harness::Harness;
use crate::host::harness::harness_builder::HarnessDepth;
use crate::internals::panic_probe;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::primitives::packed::serde::LaneCodec;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::scene::node::Node;
use crate::ui::internals::Ui;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::expander::Expander;
use crate::widgets::gpu_view::GpuView;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu_bar::MenuBar;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::radio_group::RadioGroup;
use crate::widgets::scroll::Scroll;
use crate::widgets::separator::Separator;
use crate::widgets::slider::Slider;
use crate::widgets::spinner::Spinner;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::switch::Switch;
use crate::widgets::tabs::tab_strip::TabStrip;
use crate::widgets::tabs::tabbed_view::TabbedView;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::{block::Block, button::Button, grid::Grid, panel::Panel, text::Text};
use glam::{UVec2, Vec2};
use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;

fn node_of<W: Configure>(widget: &mut W) -> &mut Node {
    let Configurator { widget } = widget.configure();
    &mut widget.node
}

fn id_of<W: Configure>(mut w: W) -> WidgetId {
    // No parent context: `IdRecipe::raw_id(None)` yields the bare id.
    w.configure().widget.ident.recipe().raw_id(None)
}

#[test]
fn widget_specific_node_setters_reach_the_inner_node() {
    let transform = TranslateScale::new(Vec2::new(4.0, 5.0), 2.0);
    let mut panel = Panel::hstack().transform(transform);
    let mut grid = Grid::new().transform(transform);
    assert_eq!(node_of(&mut panel).transform, transform);
    assert_eq!(node_of(&mut grid).transform, transform);

    let mut item = MenuItem::new("Open").disabled(false);
    assert!(!node_of(&mut item).flags.is_disabled());

    let mut scroll = Scroll::both().zoomable();
    assert_eq!(
        node_of(&mut scroll).flags.sense(),
        Sense::SCROLL | Sense::PINCH,
    );
}

/// Every constructor takes its caller's line for its id, so two widgets a caller writes on two
/// lines keep two states: one without `#[track_caller]` names a line of its own file, which makes
/// all its widgets twins. A constructor that derives its id from an argument is no row: `DockView`,
/// `PopupTrigger::on`, `Tooltip::on` and `Menu`'s others.
#[test]
fn every_constructor_takes_its_call_site_for_an_id() {
    fn site<W: Configure>(mut widget: W) -> &'static Location<'static> {
        let IdRecipe::Scoped(ScopedRecipe::Auto(at)) = widget.configure().widget.ident.recipe()
        else {
            panic!(
                "no call site: {:?}",
                widget.configure().widget.ident.recipe()
            );
        };
        at
    }
    let mut color = RgbaF32::WHITE;
    let mut coords = ColorCoords::new(ColorModel::Hsv, 0.0, 0.0, 1.0);
    let (mut on, mut number, mut page) = (false, 0.5_f64, 0_usize);
    let (mut pick, mut text, mut split) = ("a", String::new(), SplitSize::HALF);
    let paint = Rc::new(RefCell::new(NoopPaint));
    let rows = [
        ("Block", site(Block::new())),
        ("Button", site(Button::new())),
        ("Checkbox", site(Checkbox::new(&mut on))),
        (
            "ColorButton",
            site(ColorButton::new(ColorPicker::new(&mut color))),
        ),
        ("ColorField", site(ColorField::new(&mut coords))),
        ("ColorPicker", site(ColorPicker::new(&mut color))),
        ("ColorStrip::hue", site(ColorStrip::hue(&mut coords))),
        ("ColorStrip::alpha", site(ColorStrip::alpha(&mut color))),
        ("ColorSwatch", site(ColorSwatch::new(RgbaF32::WHITE))),
        ("ComboBox::new", site(ComboBox::new(&mut pick, ["a"]))),
        (
            "ComboBox::labeled",
            site(ComboBox::labeled(&mut pick, ["a"], |_| "a")),
        ),
        ("DragValue", site(DragValue::new(&mut number))),
        ("EditableLabel", site(EditableLabel::new("a"))),
        ("Expander", site(Expander::new("a"))),
        ("GpuView", site(GpuView::new(&paint))),
        ("Grid", site(Grid::new())),
        ("Menu::at", site(Menu::at(Vec2::ZERO))),
        ("MenuBar", site(MenuBar::new())),
        ("MenuItem", site(MenuItem::new("a"))),
        ("MenuSeparator", site(MenuSeparator::new())),
        ("Modal", site(Modal::new())),
        ("Panel::hstack", site(Panel::hstack())),
        ("Panel::vstack", site(Panel::vstack())),
        ("Panel::stack", site(Panel::stack(Axis::X))),
        ("Panel::wrap_hstack", site(Panel::wrap_hstack())),
        ("Panel::wrap_vstack", site(Panel::wrap_vstack())),
        ("Panel::wrap_stack", site(Panel::wrap_stack(Axis::X))),
        ("Panel::zstack", site(Panel::zstack())),
        ("Panel::canvas", site(Panel::canvas())),
        ("Popup", site(Popup::new())),
        ("ProgressBar", site(ProgressBar::new(0.5))),
        ("RadioGroup", site(RadioGroup::new(&mut page))),
        ("Scroll::vertical", site(Scroll::vertical())),
        ("Scroll::horizontal", site(Scroll::horizontal())),
        ("Scroll::both", site(Scroll::both())),
        ("Separator::horizontal", site(Separator::horizontal())),
        ("Separator::vertical", site(Separator::vertical())),
        ("Separator::along", site(Separator::along(Axis::X))),
        ("Slider", site(Slider::new(&mut number, 0.0..=1.0))),
        ("Spinner", site(Spinner::new())),
        ("Splitter::row", site(Splitter::row(&mut split))),
        ("Splitter::col", site(Splitter::col(&mut split))),
        (
            "Splitter::along",
            site(Splitter::along(Axis::X, &mut split)),
        ),
        ("Switch", site(Switch::new(&mut on))),
        ("TabStrip", site(TabStrip::new(&[]))),
        ("TabbedView::new", site(TabbedView::new(&mut page, &["a"]))),
        (
            "TabbedView::labeled",
            site(TabbedView::labeled(&mut page, &["a"], |_| "a")),
        ),
        ("Text", site(Text::new("a"))),
        ("TextEdit::new", site(TextEdit::new(&mut text))),
        ("TextEdit::buffered", site(TextEdit::buffered("a"))),
    ];
    for (constructor, at) in rows {
        assert_eq!(at.file(), file!(), "{constructor} takes {at}");
    }
}

/// `id_salt(...)` overrides `auto_id`: the same key on different lines gives the same id, and
/// another key another.
#[test]
fn id_salt_overrides_auto_id() {
    let first = id_of(Button::new().id_salt("k"));
    let again = id_of(Button::new().id_salt("k"));
    assert_eq!(first, again);
    assert_ne!(first, id_of(Button::new().id_salt("j")));
}

/// [`Configure::auto_id`] takes the id again from its own call site: two buttons of one helper
/// share the helper's line, and `.auto_id()` on two lines of the caller tells them apart.
#[test]
fn auto_id_redirects_to_call_site() {
    fn helper() -> Button<'static> {
        Button::new().auto_id()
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
    let lane = <Spacing as LaneCodec>::LANE_RULE;
    let cases: &[Case] = &[
        (domain::LENGTH_RULE, || {
            Panel::vstack().default_padding(Spacing::all(-1.0))
        }),
        (domain::LENGTH_RULE, || {
            Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, -2.0))
        }),
    ];
    for &(rule, build) in cases {
        panic_probe::assert_panics_with(rule, build);
    }
    let unbuilt: &[fn()] = &[
        || drop(Panel::vstack().default_padding(Spacing::all(f32::NAN))),
        || drop(Panel::vstack().padding(Spacing::new(0.0, 0.0, 0.0, f32::INFINITY))),
        || drop(Panel::vstack().margin(Spacing::new(f32::NEG_INFINITY, 0.0, 0.0, 0.0))),
        || drop(Panel::vstack().default_padding(70000.0)),
        || drop(Panel::vstack().padding(70000.0)),
        || drop(Panel::vstack().default_margin(70000.0)),
        || drop(Panel::vstack().margin(70000.0)),
        || drop(Scroll::vertical().content_margin(70000.0)),
    ];
    for &build in unbuilt {
        panic_probe::assert_panics_with(lane, build);
    }
    // A negative margin is an offset, so it is taken.
    let _ = Panel::vstack().margin(Spacing::all(-4.0));
}

/// A border wider than an f16 lane is a valid length, and the frame draws it: the padding it grows
/// saturates, as do the inner corners and the cover the renderer derives from it.
#[test]
fn a_border_past_an_f16_lane_draws() {
    let mut h = Harness::builder(UVec2::new(64, 48))
        .mono()
        .depth(HarnessDepth::Compose)
        .build();
    h.frame(|ui| {
        Panel::vstack()
            .chrome(
                Chrome::rounded(RgbaF32::WHITE, Corners::all(4.0))
                    .with_border(Border::new(RgbaF32::BLACK, 70000.0)),
            )
            .show(ui, |_| {});
    });
    assert_eq!(h.render_buffer().quads.len(), 1);
}

/// `show` reads the response a widget that acts on input opens with: a sensing node disabled on
/// this frame, before the cascade knows it, reads disabled and takes no click, as a `Button` does.
#[test]
fn show_folds_a_nodes_own_disabled_into_its_response() {
    let id = WidgetId::from_hash("self-disabled");
    let mut h = Harness::mono(UVec2::new(200, 100));
    let record = |ui: &mut Ui, disabled: bool| {
        Panel::vstack()
            .id(id)
            .sense(Sense::CLICK)
            .disabled(disabled)
            .size((Sizing::fixed(100.0), Sizing::fixed(50.0)))
            .show(ui, |ui| {
                Text::new("child").auto_id().show(ui);
            })
            .response
    };
    h.frame(|ui| {
        record(ui, false);
    });
    h.press(Vec2::new(50.0, 25.0), PointerButton::Left);
    h.frame(|ui| {
        record(ui, false);
    });
    h.release(PointerButton::Left);
    let passes = h.frame_passes(|ui| record(ui, true));
    let pass_a = passes.a();
    assert!(
        pass_a.disabled,
        "the node's own flag, on the pass the cascade lags"
    );
    assert!(!pass_a.clicked(), "a disabled node takes no click");
    assert_eq!(passes.count_where(Response::clicked), 0);
}
